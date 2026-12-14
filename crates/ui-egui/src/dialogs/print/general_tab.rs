//! The Print dialog's General tab, as CorelDRAW lays it out: Destination (the printer, its settings,
//! the orientation, print to a file), Print Range (the whole document, the active artboard, or
//! pages typed in), Copies (how many, how they are collated, in reverse) and the Print style (the
//! print preset, and Save As… to name the settings as one). The preset editor has no Destination,
//! and its preset's name where the Print style goes.
//!
//! The range is the `artboards` setting seen as three choices: Current Document is `all`, Current
//! Page is `range` with the active artboard's number, and Pages is `range` with the text typed. The
//! choice between the last two is the dialog's own (`__pages`), as a typed range may be the active
//! artboard's number. While Ignore Artboards (Layout) is on the range doesn't apply and says so;
//! the choice it replaced (`__artboards`) comes back when it is turned off. Current Page is never a
//! fixed page: the dialog remembers the choice per document and opens on the artboard you are on
//! ([`super::open`]), and a preset keeps it as Current Document ([`as_preset`]).
//!
//! Print as Bitmap is here as well as on Composite: the same setting (`advanced.printAsBitmap`).

use serde_json::{Value, json};
use vectorcraft_pdf::{Choice, Orientation, OutputMode, PrintArtboards};

use super::super::form;
use super::super::save_pdf::{choice, choice_label, flag, get, heading, note, row_with, set};
use super::{DEFAULT_PRINTER, PDF_FILE, PRESET_KIND, destination, preset_rows_sized};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};

/// The width of the labels of Destination's rows.
const LABEL: f32 = 92.0;
/// The field holding the artboards choice before Ignore Artboards replaced it.
const BEFORE: &str = "__artboards";
/// The field holding the range typed for Pages while Current Page replaces it.
const TYPED: &str = "__pagesText";

/// Keep the `artboards` choice that isn't Ignore, to bring it back when Ignore Artboards is turned
/// off. Drawn every frame, whichever tab shows.
pub(super) fn remember(d: &mut Dialog) {
    if let Some(a) = choice::<PrintArtboards>(d, "artboards").filter(|a| *a != PrintArtboards::Ignore) {
        d.fields.insert(BEFORE.into(), json!(a.id()));
    }
}

/// The `artboards` choice Ignore Artboards turned off gives back: the one it replaced, else All.
pub(super) fn restored(d: &Dialog) -> PrintArtboards {
    choice::<PrintArtboards>(d, BEFORE).filter(|a| *a != PrintArtboards::Ignore).unwrap_or(PrintArtboards::All)
}

/// The active artboard's number (1-based): the page Current Page prints.
pub(super) fn active_page(app: &VectorcraftApp) -> usize {
    let boards = app.session.active().map_or(0, |s| s.doc.artboards.len());
    crate::panels::artboards::selected(app, boards) + 1
}

/// Whether the range chosen is Current Page (artboard `active`), Ignore Artboards off.
pub(super) fn current_page(d: &Dialog, active: usize) -> bool {
    choice::<PrintArtboards>(d, "artboards") == Some(PrintArtboards::Range) && range_of(d, active) == Range::Page
}

/// `settings` (the dialog's) as a print preset keeps them: Current Page is no page number, so a
/// preset keeps it as Current Document (every artboard).
pub(super) fn as_preset(d: &Dialog, active: usize, mut settings: Value) -> Value {
    if current_page(d, active) {
        settings["artboards"] = json!(PrintArtboards::All.id());
        settings["range"] = super::DEFAULTS["range"].clone();
    }
    settings
}

/// The field that, set while the preset editor opens, gives the keyboard to the preset's name (not
/// to the first field, the copies).
pub(super) fn name_focus() -> egui::Id {
    egui::Id::unique("print-preset-name-focus")
}

/// The three choices of the range.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Range {
    Document,
    Page,
    Pages,
}

/// The range chosen (with Ignore on, the one that comes back when it is off) given the active
/// artboard's number.
fn range_of(d: &Dialog, active: usize) -> Range {
    let artboards = choice::<PrintArtboards>(d, "artboards").filter(|a| *a != PrintArtboards::Ignore).unwrap_or_else(|| restored(d));
    match artboards {
        PrintArtboards::Range if !d.bool("__pages") && get(d, "range").as_str().unwrap_or_default().trim() == active.to_string() => Range::Page,
        PrintArtboards::Range => Range::Pages,
        _ => Range::Document,
    }
}

/// A titled box.
pub(super) fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(4)).inner_margin(egui::Margin::same(8)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            heading(ui, title);
            add(ui);
        },
    );
}

/// General: Destination (a print only), Print Range, Copies and the Print style (a print; the
/// preset editor has the preset's name there).
pub(super) fn show(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    let printing = d.kind == super::KIND;
    if printing {
        group(ui, tl!("Destination"), |ui| destination_rows(app, ui, d, pv));
        ui.add_space(8.0);
    }
    let active = active_page(app);
    ui.columns(2, |cols| {
        group(&mut cols[0], tl!("Print Range"), |ui| range_rows(ui, d, active));
        group(&mut cols[1], tl!("Copies"), |ui| copies_rows(ui, d));
    });
    ui.add_space(4.0);
    // Composite's Print as Bitmap: the same setting, off for separations there and here.
    let separations = choice::<OutputMode>(d, "output.mode") == Some(OutputMode::Separations);
    flag(ui, d, "advanced.printAsBitmap", tl!("Print as Bitmap"), !separations);
    ui.add_space(4.0);
    if printing {
        preset_rows_sized(app, ui, d, 100.0, 236.0, 84.0);
    } else if d.kind == PRESET_KIND {
        row_with(ui, tl!("Preset name:"), 100.0, |ui| {
            // Just opened: the name takes the keyboard, so typing names the preset.
            if ui.data_mut(|m| m.remove_temp::<bool>(name_focus())).is_some() {
                ui.data_mut(|m| m.insert_temp(widgets::dialog_focus_flag(), true));
            }
            form::text_edit(ui, d, "name", 236.0);
        });
    }
}

/// What the Printer list offers.
enum Entry {
    Printer(String),
    /// The system's default printer (the web: the browser's print dialog).
    Default,
    File,
}

/// Destination: the Printer list (the system's printers or its default one, PDF File), the gear
/// that opens the printer's settings, the Orientation and Print to File.
fn destination_rows(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    let printers = d.fields.get("__printers");
    let names: Vec<String> = printers
        .and_then(|p| p["printers"].as_array())
        .map(|a| a.iter().filter_map(|p| p["name"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let service = printers.and_then(|p| p["service"].as_bool()).unwrap_or(false);
    let setup = printers.and_then(|p| p["setup"].as_bool()).unwrap_or(false);
    let mut entries: Vec<Entry> = names.iter().cloned().map(Entry::Printer).collect();
    if service && names.is_empty() {
        entries.push(Entry::Default);
    }
    entries.push(Entry::File);
    // The system's printers by their names; the default printer and PDF File are ours.
    let options: Vec<&str> = entries
        .iter()
        .map(|e| match e {
            Entry::Printer(name) => name.as_str(),
            Entry::Default => tl!(DEFAULT_PRINTER),
            Entry::File => tl!(PDF_FILE),
        })
        .collect();
    let current = destination(d);
    row_with(ui, tl!("Printer:"), LABEL, |ui| {
        match widgets::dropdown_names(ui, "print-printer", &current, &options, 236.0).and_then(|i| entries.get(i)) {
            Some(Entry::Printer(name)) => {
                d.fields.insert("printer".into(), json!(name));
                d.fields.insert("toFile".into(), json!(false));
            }
            Some(Entry::Default) => {
                d.fields.insert("printer".into(), json!(""));
                d.fields.insert("toFile".into(), json!(false));
            }
            Some(Entry::File) => {
                d.fields.insert("toFile".into(), json!(true));
            }
            None => {}
        }
        if setup {
            let to_file = d.bool("toFile");
            let gear = ui.add_enabled_ui(!to_file, gear_button).inner.on_hover_text(tl!("The system's settings of this printer"));
            if gear.clicked()
                && let Err(e) = app.run("print.printerSetup", json!({ "printer": d.str("printer") }))
            {
                app.status(e);
            }
        }
    });
    row_with(ui, tl!("Orientation:"), LABEL, |ui| orientation_pick(ui, d, pv));
    // Without a print service the job is a file whatever the field says: the box says so too.
    if service {
        flag(ui, d, "toFile", tl!("Print to File"), true);
    } else {
        widgets::check(ui, tl!("Print to File"), true, false);
    }
}

/// The printer settings button: a gear drawn here.
fn gear_button(ui: &mut egui::Ui) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let enabled = ui.is_enabled();
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    let color = if enabled { t.icon } else { t.text_disabled };
    let c = rect.center();
    // Eight teeth around a hub.
    let at = |degrees: f32, radius: f32| {
        let a = degrees.to_radians();
        c + egui::vec2(a.cos(), a.sin()) * radius
    };
    let outline: Vec<egui::Pos2> = (0..8)
        .flat_map(|k| [-13.0, -8.0, 8.0, 13.0].map(|a| (k as f32 * 45.0 + a, if a.abs() < 10.0 { 8.5 } else { 6.0 })))
        .map(|(a, r)| at(a, r))
        .collect();
    let stroke = egui::Stroke::new(1.4, color);
    ui.painter().add(egui::Shape::closed_line(outline, stroke));
    ui.painter().circle_stroke(c, 2.6, stroke);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Inside);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tl!("Printer settings")));
    resp
}

/// The Orientation list: the printer's default (Auto-Rotate: the paper turns to each artboard, so
/// the page's own way is named), then the orientations.
fn orientation_pick(ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    let lang = crate::i18n::current();
    // The first page's way, when the settings lay one out.
    let first = pv.as_ref().ok().and_then(|v| v["sheets"].get(0));
    let way = first
        .and_then(|s| Some(s["width"].as_f64()? > s["height"].as_f64()?))
        .map(|landscape| if landscape { tl!("Landscape") } else { tl!("Portrait") });
    let default = match way {
        Some(way) => crate::i18n::fmt(tl!("Printer default ({orientation})"), &[("orientation", way)]),
        None => tl!("Printer default").to_string(),
    };
    let labels: Vec<&str> = Orientation::LABELS.iter().map(|l| choice_label(lang, "orientation", l)).collect();
    let options: Vec<&str> = std::iter::once(default.as_str()).chain(labels.iter().copied()).collect();
    let auto = get(d, "autoRotate").as_bool() == Some(true);
    let at = choice::<Orientation>(d, "orientation").and_then(|o| Orientation::ALL.iter().position(|a| *a == o)).unwrap_or(0);
    let current = if auto { default.as_str() } else { labels.get(at).copied().unwrap_or_default() };
    match widgets::dropdown_names(ui, "print-orientation", current, &options, 236.0) {
        Some(0) => set(d, "autoRotate", json!(true)),
        Some(i) => {
            set(d, "autoRotate", json!(false));
            if let Some(o) = Orientation::IDS.get(i - 1) {
                set(d, "orientation", json!(o));
            }
        }
        None => {}
    }
}

/// Print Range: Current Document, Current Page, Pages and its text. With Ignore Artboards on, none
/// applies.
fn range_rows(ui: &mut egui::Ui, d: &mut Dialog, active: usize) {
    let ignored = choice::<PrintArtboards>(d, "artboards") == Some(PrintArtboards::Ignore);
    let now = range_of(d, active);
    let mut pick = None;
    for (r, label) in [(Range::Document, tl!("Current Document")), (Range::Page, tl!("Current Page")), (Range::Pages, tl!("Pages:"))] {
        ui.horizontal(|ui| {
            if widgets::radio(ui, label, now == r, !ignored) {
                pick = Some(r);
            }
            if r == Range::Pages {
                let mut range = get(d, "range").as_str().unwrap_or_default().to_string();
                let edit = egui::TextEdit::singleline(&mut range).align(egui::Align2::LEFT_CENTER).desired_width(90.0).hint_text("1-3, 5");
                // Named for screen readers: the placeholder is an example, not a name.
                if ui.add_enabled(now == Range::Pages && !ignored, edit).accessible_name(tl!("Pages")).changed() {
                    set(d, "range", json!(range));
                }
            }
        });
    }
    if ignored {
        note(ui, tl!("Ignore Artboards is on (Layout tab)"));
    }
    match pick {
        Some(Range::Document) => {
            set(d, "artboards", json!(PrintArtboards::All.id()));
            d.fields.insert("__pages".into(), json!(false));
        }
        Some(Range::Page) => {
            // The text typed for Pages waits for it.
            let range = get(d, "range").as_str().unwrap_or_default().to_string();
            if now == Range::Pages && !range.trim().is_empty() {
                d.fields.insert(TYPED.into(), json!(range));
            }
            set(d, "artboards", json!(PrintArtboards::Range.id()));
            set(d, "range", json!(active.to_string()));
            d.fields.insert("__pages".into(), json!(false));
        }
        Some(Range::Pages) => {
            set(d, "artboards", json!(PrintArtboards::Range.id()));
            d.fields.insert("__pages".into(), json!(true));
            if now == Range::Page
                && let Some(typed) = d.fields.get(TYPED).cloned()
            {
                set(d, "range", typed);
            }
        }
        None => {}
    }
}

/// Copies: the number, the collated sheets drawn (changing with Collate), Collate and Reverse
/// Order.
fn copies_rows(ui: &mut egui::Ui, d: &mut Dialog) {
    row_with(ui, tl!("Number of Copies:"), 104.0, |ui| {
        let v = get(d, "copies").as_f64().unwrap_or(1.0);
        if let Some(x) = widgets::range_field(ui, "copies", v, 1.0..=f64::from(vectorcraft_pdf::MAX_COPIES), "", 0, 56.0) {
            set(d, "copies", json!(x as u64));
        }
    });
    let copies = get(d, "copies").as_u64().unwrap_or(1);
    let collate = get(d, "collate").as_bool().unwrap_or(true);
    ui.horizontal(|ui| {
        collated_sheets(ui, collate);
        flag(ui, d, "collate", tl!("Collate"), copies > 1);
    });
    flag(ui, d, "reverse", tl!("Reverse Order"), true);
}

/// Small sheets numbered in the order the copies print: 1 2 3, 1 2 3 collated, else 1 1, 2 2, 3 3.
fn collated_sheets(ui: &mut egui::Ui, collate: bool) {
    const SHEET: egui::Vec2 = egui::vec2(11.0, 15.0);
    let t = Tokens::get(ui.ctx());
    // The numbers of the six sheets, and which of them start a new stack.
    let numbers: [u8; 6] = if collate { [1, 2, 3, 1, 2, 3] } else { [1, 1, 2, 2, 3, 3] };
    let stack = if collate { 3 } else { 2 };
    let gaps = if collate { 4.0 + 8.0 } else { 3.0 + 16.0 };
    let width = 6.0 * SHEET.x + gaps;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width + 2.0, SHEET.y + 2.0), egui::Sense::hover());
    let mut x = rect.left() + 1.0;
    for (i, n) in numbers.iter().enumerate() {
        if i > 0 {
            x += if i % stack == 0 { 8.0 } else { 1.0 };
        }
        let sheet = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 1.0), SHEET);
        ui.painter().rect(sheet, 1.0, t.input, egui::Stroke::new(1.0, t.input_border), egui::StrokeKind::Inside);
        ui.painter().text(sheet.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(9.0), t.text_strong);
        x += SHEET.x;
    }
    let order = if collate { tl!("Copies print as 1 2 3, 1 2 3") } else { tl!("Copies print as 1 1, 2 2, 3 3") };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, order));
}
