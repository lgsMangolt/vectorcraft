//! Print Preview (Visualizar impressão): a large window over the app, 24 points in from its edges,
//! showing each sheet as it prints. On top the print preset (and Save As…), Options… (back to
//! the Print dialog), Print, Zoom and Close; on the left the tools (Selection S, Imposition I, Cut
//! Marks C, Zoom Z); in the middle the sheet ([`sheet`]); below it the summary line beside Print
//! ([`super::print_summary`]) and the footer: the sheet tabs (Page Up, Page Down), the paper and the
//! printer. Everything shown comes from `print.preview`: the window lays nothing out itself.
//!
//! It opens from the Print dialog's Print Preview… button ([`open_from_print`]) and from File ›
//! Print Preview… (`ui.printPreview`, [`open_from_menu`]). Its fields are the Print dialog's (the
//! print settings, `printer`, `toFile`, `preset`…), so `ui.dialog.set` fills it as it fills that
//! dialog, sections' settings included (`imposition.columns`), plus its own: `__from` (`print` or
//! `menu`), `__tool` (`select`, `impose`, `marks` or `zoom`; at first `impose` with imposition on,
//! else `select`), `__zoom` (`page`, `width` or a percentage from 10 to 800), `__sheet` (the sheet
//! shown, 0-based), `__selected` (0-based slots), `__anchor` (the slot a Shift-click measures from),
//! `__notice` (what the keyboard refused, announced), `__undo` (earlier `imposition` values, at
//! most 100) and `__lock` (the art's proportion lock). Choosing a print preset (the list, or
//! `ui.dialog.set` of `preset`) loads its settings whole: an imposition the preset lacks goes, and
//! the one it replaces is kept for Undo.
//!
//! With the Imposition tool the sheet has the Imposition bar above it ([`impose_bar`]: the grid, the
//! gaps, Most That Fits, the fill and Undo), and when the grid doesn't fit the paper a red band
//! (Use C × R, Undo) and a Print button that is off ("Doesn't fit the sheet"); a slot asking for a
//! page that doesn't exist makes it "Print anyway (1 problem)". With the fill Choose per slot the
//! slots are picked and given their pages ([`slots`]) by mouse or keys. Every change to the
//! `imposition` field, the bar's and the slots', goes through [`push_undo`], which keeps the one it
//! replaces on `__undo`; Ctrl+Z ([`undo`]) takes them back one at a time and never reaches the
//! document, whose shortcuts sleep while the window is open. Ctrl+P prints, Page Up and Page Down
//! change sheet, Escape closes.
//!
//! With the Selection tool and no imposition the art itself can be moved and resized ([`place_bar`]:
//! its handles on the sheet and the bar of X, Y, Width, Height, the proportion lock `__lock`, Scale
//! and Position), writing the Print dialog's own placement and scaling fields.
//!
//! Close and Escape (`ui.dialog.cancel`, [`close`]) go back to the Print dialog with the fields as
//! they are when it was opened from there; opened from the menu they keep the settings with the
//! document when they changed (`print.setup`, as the Print dialog's Done does: only looking leaves
//! the document as it was) and close; settings that can't print keep the window open, and
//! `ui.dialog.cancel` fails with the reason. Print (`ui.dialog.confirm`) keeps them and prints, as
//! the Print dialog's Print does. Of the printer's marks the sheet draws the trim marks and the
//! grid's cut marks (`print.preview`'s `marks`); registration marks, colour bars and page
//! information are named in a note beside the summary line: they print, undrawn.

pub(super) mod impose_bar;
mod place_bar;
mod sheet;
mod slots;

use serde_json::{Value, json};
use vectorcraft_pdf::{Choice, Media, Orientation, PrintSettings};

use super::print;
use super::{DialogSpec, print_summary};
use crate::state::Dialog;
use crate::theme::{self, Tokens};
use crate::{VectorcraftApp, icons, widgets};

pub(super) const KIND: &str = "printPreview";

pub(super) const SPEC: DialogSpec =
    DialogSpec { window: Some(show), heading: |_| tl!("Print Preview").into(), confirm, ok: Some("Print"), ..DialogSpec::FORM };

/// Where the window was opened from: `print` (the Print dialog) or `menu`.
const FROM: &str = "__from";
const TOOL: &str = "__tool";
const ZOOM: &str = "__zoom";
const SHEET: &str = "__sheet";
const SELECTED: &str = "__selected";
const ANCHOR: &str = "__anchor";
const NOTICE: &str = "__notice";
const UNDO: &str = "__undo";
/// Whether the Width and Height keep their proportion (on unless turned off).
const LOCK: &str = "__lock";
/// The most earlier `imposition` values `__undo` keeps.
const UNDO_LIMIT: usize = 100;
/// The fields only the window has, which the Print dialog leaves out.
const OWN: [&str; 8] = [FROM, TOOL, ZOOM, SELECTED, ANCHOR, NOTICE, UNDO, LOCK];

/// The tools: field value, name, key and icon (an SVG name in `icon_data`, as `icons::paint` takes it).
const TOOLS: [(&str, &str, egui::Key, &str); 4] = [
    ("select", "Selection", egui::Key::S, "dc-selection"),
    ("impose", "Imposition", egui::Key::I, "dc-rect-grid"),
    ("marks", "Cut Marks", egui::Key::C, "scissors"),
    ("zoom", "Zoom", egui::Key::Z, "zoom-in"),
];

/// The zooms the list, the wheel and the Zoom tool step through: field value and name. `__zoom` also
/// takes any other percentage from [`MIN_ZOOM`] to [`MAX_ZOOM`] (`"75"`), which they step from.
const ZOOMS: [(&str, &str); 9] = [
    ("page", "Full Page"),
    ("width", "Page Width"),
    ("10", "10%"),
    ("25", "25%"),
    ("50", "50%"),
    ("100", "100%"),
    ("200", "200%"),
    ("400", "400%"),
    ("800", "800%"),
];
/// The smallest and largest zoom (percent).
const MIN_ZOOM: f32 = 10.0;
const MAX_ZOOM: f32 = 800.0;

/// The room between the window and the app's edges (points).
const EDGE: f32 = 24.0;
/// The window's inner margin (points).
const MARGIN: i8 = 12;
/// The height of the summary line and the footer below the sheet (points).
const BOTTOM: f32 = 66.0;

/// File › Print Preview…: open the window on the document's print settings and the printer used
/// last, as the Print dialog opens; Close keeps the settings with the document.
pub fn open_from_menu(app: &mut VectorcraftApp) -> Result<Value, String> {
    print::open(app)?;
    if let Some(d) = app.ui.dialog.as_mut() {
        open_from(d, "menu");
    }
    Ok(Value::Null)
}

/// The Print dialog's Print Preview… button: the dialog `d` becomes the window, with its fields as
/// they are; Close goes back to it.
pub(super) fn open_from_print(d: &mut Dialog) {
    open_from(d, "print");
}

/// The Print dialog's Edit in Print Preview…: as [`open_from_print`], with the Imposition tool.
pub(super) fn open_imposition_from_print(d: &mut Dialog) {
    open_from(d, "print");
    d.fields.insert(TOOL.into(), json!("impose"));
}

/// The Print dialog's Go to slot N (its Issues tab): as [`open_imposition_from_print`], with slot
/// `slot` (1-based) picked (`__selected`, 0-based).
pub(super) fn open_slot_from_print(d: &mut Dialog, slot: usize) {
    open_imposition_from_print(d);
    d.fields.insert(SELECTED.into(), json!([slot.saturating_sub(1)]));
}

/// The sheet as Print Preview draws it, for the Print dialog's thumbnail ([`sheet::paint`]).
pub(super) use sheet::paint as paint_sheet;

fn open_from(d: &mut Dialog, from: &str) {
    d.kind = KIND.into();
    let imposed = serde_json::from_value::<PrintSettings>(print::settings(d)).ok().is_some_and(|s| s.imposed().is_some());
    d.fields.insert(FROM.into(), json!(from));
    d.fields.insert(TOOL.into(), json!(if imposed { "impose" } else { "select" }));
    d.fields.insert(ZOOM.into(), json!(ZOOMS[0].0));
    d.fields.entry(SHEET).or_insert(json!(0));
    d.fields.insert(SELECTED.into(), json!([]));
    d.fields.remove(ANCHOR);
    d.fields.remove(NOTICE);
    d.fields.insert(UNDO.into(), json!([]));
}

/// Keep the `imposition` as it is now (`null` when off) on the Undo stack (`__undo`), before a change
/// to it; the oldest goes past [`UNDO_LIMIT`]. Every change to the imposition, the Imposition bar's
/// and the slots' pages, calls this first (through `impose_bar::edit`).
pub(super) fn push_undo(d: &mut Dialog) {
    let now = d.fields.get("imposition").cloned().unwrap_or(Value::Null);
    let stack = d.fields.entry(UNDO).or_insert_with(|| json!([]));
    if !stack.is_array() {
        *stack = json!([]);
    }
    if let Some(stack) = stack.as_array_mut() {
        stack.push(now);
        let extra = stack.len().saturating_sub(UNDO_LIMIT);
        stack.drain(..extra);
    }
}

/// Undo: the `imposition` before the last change comes back (off when it was off). Returns false
/// when there is nothing to undo.
pub(super) fn undo(d: &mut Dialog) -> bool {
    let Some(before) = d.fields.get_mut(UNDO).and_then(Value::as_array_mut).and_then(Vec::pop) else { return false };
    if before.is_null() {
        d.fields.remove("imposition");
    } else {
        d.fields.insert("imposition".into(), before);
    }
    true
}

/// Close (and Escape, `ui.dialog.cancel`): back to the Print dialog with the fields as they are when
/// opened from it; else keep the settings with the document (settings that can't print keep the
/// window open) and close.
pub fn close(app: &mut VectorcraftApp) -> Result<Value, String> {
    let Some(mut d) = app.ui.dialog.clone().filter(|d| d.kind == KIND) else { return Err("Print Preview is not open".into()) };
    if d.str(FROM) == "print" {
        back_to_print(app, d);
        return Ok(Value::Null);
    }
    print::stop_saving_preset(&mut d);
    d.fields.insert("discard".into(), json!(true));
    print::confirm(app, &d)
}

/// Options… (and Close when opened from it): the Print dialog with these fields.
fn back_to_print(app: &mut VectorcraftApp, mut d: Dialog) {
    d.kind = print::KIND.into();
    for k in OWN {
        d.fields.remove(k);
    }
    app.ui.dialog = Some(d);
}

/// Print: keep the settings with the document and print them, as the Print dialog's Print does (a
/// preset name being typed is dropped).
fn confirm(app: &mut VectorcraftApp, d: &Dialog) -> Result<Value, String> {
    let mut d = d.clone();
    print::stop_saving_preset(&mut d);
    d.fields.remove("discard");
    d.fields.remove(print::APPLY);
    print::confirm(app, &d)
}

/// Step the zoom `steps` levels (positive: in) by the scale each level shows the sheet at
/// (`scale_of`: Full Page and Page Width depend on the room), so a step in always shows the sheet
/// larger and a step out smaller; levels as large as the current one are skipped.
fn step_zoom(d: &mut Dialog, steps: i32, scale_of: impl Fn(&str) -> f32) {
    let now = scale_of(&d.str(ZOOM));
    if steps == 0 || !(now.is_finite() && now > 0.0) {
        return;
    }
    let mut levels: Vec<(&str, f32)> = ZOOMS.iter().map(|(z, _)| (*z, scale_of(z))).filter(|(_, s)| s.is_finite() && *s > 0.0).collect();
    levels.sort_by(|a, b| a.1.total_cmp(&b.1));
    let pick = if steps > 0 {
        let larger: Vec<_> = levels.iter().filter(|(_, s)| *s > now * 1.001).collect();
        larger.get(steps as usize - 1).or(larger.last()).copied()
    } else {
        let smaller: Vec<_> = levels.iter().rev().filter(|(_, s)| *s < now / 1.001).collect();
        smaller.get(steps.unsigned_abs() as usize - 1).or(smaller.last()).copied()
    };
    if let Some((z, _)) = pick {
        d.fields.insert(ZOOM.into(), json!(z));
    }
}

/// What the window does once drawn.
enum Act {
    Print,
    Options,
    Close,
}

fn show(app: &mut VectorcraftApp, ctx: &egui::Context) {
    let Some(mut d) = app.ui.dialog.clone() else { return };
    let t = Tokens::get(ctx);
    // A preset named by `ui.dialog.set` loads as one picked from the list does.
    if let Err(e) = print::sync_preset(app, &mut d) {
        app.status(e);
    }
    let shown = print::preview_of(app, ctx, &print::settings(&d));
    let pv: &Result<Value, String> = &shown;
    let sheets = pv.as_ref().ok().and_then(|v| v["sheets"].as_array()).map(Vec::as_slice).unwrap_or_default();
    slots::prune(&mut d);
    let mut act = keys(ctx, app, &mut d, sheets.len()).then_some(Act::Print);
    let index = (d.f64(SHEET, 0.0).max(0.0) as usize).min(sheets.len().saturating_sub(1));
    let state = impose_bar::print_state(pv);
    let outer = ctx.content_rect().shrink(EDGE);
    let inner = (outer.size() - egui::Vec2::splat(2.0 * f32::from(MARGIN) + 2.0)).max(egui::vec2(200.0, 200.0));
    let dim = super::modal::backdrop();
    egui::Area::new(dim.id).order(dim.order).fixed_pos(egui::Pos2::ZERO).show(ctx, |ui| {
        // Not focusable: Tab goes through the window's controls.
        ui.allocate_rect(ctx.content_rect(), egui::Sense::CLICK);
    });
    let title = tl!("Print Preview");
    egui::Window::new(title)
        .id(egui::Id::unique("dialog-print-preview"))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .fixed_pos(outer.min)
        .fixed_size(inner)
        .frame(egui::Frame::window(&ctx.global_style()).fill(t.panel).inner_margin(egui::Margin::same(MARGIN)))
        .show(ctx, |ui| {
            ui.set_min_size(inner);
            let name = app.session.active().map(|st| st.title()).unwrap_or_default();
            let heading = if name.is_empty() { title.to_string() } else { format!("{title} — {name}") };
            ui.label(egui::RichText::new(heading).font(theme::semibold(15.0)).color(t.text_strong));
            top_bar(app, ui, &mut d, state, &mut act);
            ui.separator();
            let middle = egui::vec2(ui.available_width(), (ui.available_height() - BOTTOM).max(80.0));
            ui.allocate_ui_with_layout(middle, egui::Layout::left_to_right(egui::Align::Min), |ui| {
                tools(ui, &mut d);
                ui.add_space(6.0);
                ui.allocate_ui_with_layout(ui.available_size(), egui::Layout::top_down(egui::Align::Min), |ui| {
                    // The Imposition bar, and the band when the grid doesn't fit, above the sheet.
                    impose_bar::show(app, ui, &mut d);
                    // With the Selection tool and no imposition, the art's position and size.
                    place_bar::show(app, ui, &mut d);
                    ui.allocate_ui(ui.available_size(), |ui| match sheets.get(index) {
                        Some(sheet) => sheet::show(app, ui, &mut d, sheet),
                        None => nothing(app, ui, pv),
                    });
                });
            });
            ui.separator();
            summary(ui, &d, pv);
            footer(ui, &mut d, sheets, index, state, &mut act);
        });
    app.ui.dialog = Some(d.clone());
    let r = match act {
        // A grid that doesn't fit is never sent: the engine would refuse it, and the button is off.
        Some(Act::Print) if state == impose_bar::PrintState::Blocked => Ok(()),
        Some(Act::Print) => super::confirm(app).map(|_| ()),
        Some(Act::Options) => {
            back_to_print(app, d);
            Ok(())
        }
        Some(Act::Close) => close(app).map(|_| ()),
        None => Ok(()),
    };
    if let Err(e) = r {
        app.status(e);
    }
}

/// The keys of the window, unless a text field or an open list takes them: Page Up and Page Down
/// step through the sheets; S, I, C and Z pick the tools; Ctrl+Z undoes the last change to the
/// imposition (`__undo`, never the document); the slots' keys ([`slots::keys`]); Ctrl+P → whether
/// to print. The Print dialog's and the document's shortcuts don't run while the window is open.
fn keys(ctx: &egui::Context, app: &mut VectorcraftApp, d: &mut Dialog, sheets: usize) -> bool {
    if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
        return false;
    }
    let pressed = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
    if pressed {
        d.fields.remove(NOTICE);
    }
    let at = d.f64(SHEET, 0.0).max(0.0) as usize;
    let (up, down) =
        ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp), i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown)));
    if up {
        d.fields.insert(SHEET.into(), json!(at.min(sheets.saturating_sub(1)).saturating_sub(1)));
    }
    if down {
        d.fields.insert(SHEET.into(), json!((at + 1).min(sheets.saturating_sub(1))));
    }
    for (tool, _, key, _) in TOOLS {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
            d.fields.insert(TOOL.into(), json!(tool));
        }
    }
    // Ctrl+Shift+Z is Redo, which there is none of: it must not undo.
    if plain(ctx, egui::Modifiers::COMMAND, egui::Key::Z) {
        undo(d);
    }
    slots::keys(ctx, app, d);
    plain(ctx, egui::Modifiers::COMMAND, egui::Key::P)
}

/// Whether `mods` + `key` was pressed without Shift. egui matches a chord whatever Shift says, so
/// the chord with Shift is taken first and ignored (Ctrl+Shift+Z is Redo, not Undo).
pub(super) fn plain(ctx: &egui::Context, mods: egui::Modifiers, key: egui::Key) -> bool {
    ctx.input_mut(|i| {
        i.consume_key(mods | egui::Modifiers::SHIFT, key);
        i.consume_key(mods, key)
    })
}

/// The ring a control the keyboard is on gets.
fn ring(ui: &egui::Ui, resp: &egui::Response) {
    if resp.has_focus() {
        let t = Tokens::get(ui.ctx());
        ui.painter().rect_stroke(resp.rect.expand(1.5), 5.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Outside);
    }
}

/// The bar on top: the print preset and Save As…, Options…, Print, Zoom and Close.
fn top_bar(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, state: impose_bar::PrintState, act: &mut Option<Act>) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| print::preset_rows(app, ui, d));
        ui.add_space(12.0);
        let r = widgets::flat_button_fit(ui, tl!("Options…"), 72.0).on_hover_text(tl!("Back to the Print dialog"));
        ring(ui, &r);
        if r.clicked() {
            *act = Some(Act::Options);
        }
        let r = impose_bar::print_button(ui, state);
        ring(ui, &r);
        if r.clicked() {
            *act = Some(Act::Print);
        }
        ui.add_space(12.0);
        ui.label(tl!("Zoom:"));
        let names: Vec<&str> = ZOOMS.iter().map(|(_, n)| tl!(n)).collect();
        let now = d.str(ZOOM);
        let shown = ZOOMS.iter().position(|(z, _)| *z == now).map_or_else(|| format!("{now}%"), |i| names[i].to_string());
        if let Some(i) = widgets::dropdown_names_named(ui, "print-preview-zoom", Some(tl!("Zoom")), &shown, &names, 120.0) {
            d.fields.insert(ZOOM.into(), json!(ZOOMS[i].0));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            let r = widgets::secondary_button(ui, tl!("Close")).on_hover_text(tl!("Close (Esc)"));
            ring(ui, &r);
            if r.clicked() {
                *act = Some(Act::Close);
            }
        });
    });
}

/// The tools column: each tool's icon with its key in the corner.
fn tools(ui: &mut egui::Ui, d: &mut Dialog) {
    let t = Tokens::get(ui.ctx());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (tool, name, key, icon) in TOOLS {
            let selected = d.str(TOOL) == tool;
            let label = format!("{} ({})", tl!(name), key.name());
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::click());
            let bg = if selected {
                t.tool_active
            } else if resp.hovered() {
                t.hover
            } else {
                egui::Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 5.0, bg);
            icons::paint(ui, icon, rect.shrink(9.0).translate(egui::vec2(-2.0, -2.0)), if selected { t.text_strong } else { t.icon });
            ui.painter().text(rect.right_bottom() - egui::vec2(3.0, 2.0), egui::Align2::RIGHT_BOTTOM, key.name(), theme::semibold(10.0), t.text_dim);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label));
            ring(ui, &resp);
            if resp.on_hover_text(label.as_str()).clicked() {
                d.fields.insert(TOOL.into(), json!(tool));
            }
        }
    });
}

/// What the middle shows without a sheet: no document, nothing to print, or settings that can't
/// print.
fn nothing(app: &VectorcraftApp, ui: &mut egui::Ui, pv: &Result<Value, String>) {
    let t = Tokens::get(ui.ctx());
    let view = ui.available_rect_before_wrap();
    ui.painter().rect_filled(view, 0.0, t.pasteboard);
    let text = match pv {
        _ if app.session.active().is_none() => tl!("Open a document to preview its pages"),
        Ok(_) => tl!("Nothing to print"),
        Err(_) => tl!("Can't print these settings: see the summary"),
    };
    ui.painter().text(view.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), t.text_dim);
    ui.allocate_rect(view, egui::Sense::hover());
}

/// The printer the job goes to, as the window names it.
fn printer_name(d: &Dialog) -> String {
    print::destination(d).to_string()
}

/// The summary line, right-aligned above Print.
fn summary(ui: &mut egui::Ui, d: &Dialog, pv: &Result<Value, String>) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_height(24.0);
        let (text, problem) = match pv {
            Ok(v) => {
                print_summary::line(v, &printer_name(d), super::save_pdf::get(d, "copies").as_u64().unwrap_or(1).min(u64::from(u32::MAX)) as u32)
            }
            Err(e) => (crate::i18n::msg(e), true),
        };
        print_summary::show(ui, &text, problem);
        if let Some(note) = undrawn_marks(d) {
            ui.add_space(16.0);
            ui.add(egui::Label::new(egui::RichText::new(note).size(12.0).color(Tokens::get(ui.ctx()).text_dim)).truncate());
        }
    });
}

/// The printer's marks that are on but the sheet doesn't draw (registration marks, colour bars,
/// page information: only the trim and cut marks are drawn), as a note that they print anyway.
fn undrawn_marks(d: &Dialog) -> Option<String> {
    const UNDRAWN: [(&str, &str); 3] =
        [("marks.registration", "Registration marks"), ("marks.colorBars", "Color bars"), ("marks.pageInfo", "Page information")];
    let on: Vec<&str> = UNDRAWN.iter().filter(|(p, _)| super::save_pdf::get(d, p).as_bool() == Some(true)).map(|(_, n)| tl!(n)).collect();
    (!on.is_empty()).then(|| crate::i18n::fmt(tl!("Printed, not drawn here: {marks}"), &[("marks", &on.join(", "))]))
}

/// The footer: the sheet tabs, the paper and its orientation, the printer and Print.
fn footer(ui: &mut egui::Ui, d: &mut Dialog, sheets: &[Value], index: usize, state: impose_bar::PrintState, act: &mut Option<Act>) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        let r = widgets::icon_button_enabled(ui, "chevron-left", tl!("Previous sheet (Page Up)"), false, index > 0, 22.0);
        ring(ui, &r);
        if r.clicked() {
            d.fields.insert(SHEET.into(), json!(index - 1));
        }
        let shown_key = egui::Id::unique("print-preview-tab-shown");
        let moved = ui.ctx().data(|m| m.get_temp::<usize>(shown_key)) != Some(index);
        ui.ctx().data_mut(|m| m.insert_temp(shown_key, index));
        let width = (ui.available_width() * 0.45).max(120.0);
        egui::ScrollArea::horizontal().id_salt("print-preview-tabs").max_width(width).show(ui, |ui| {
            ui.horizontal(|ui| {
                for i in 0..sheets.len() {
                    let r = sheet_tab(ui, i, i == index);
                    if i == index && moved {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        d.fields.insert(SHEET.into(), json!(i));
                    }
                }
            });
        });
        let r = widgets::icon_button_enabled(ui, "chevron-right", tl!("Next sheet (Page Down)"), false, index + 1 < sheets.len(), 22.0);
        ring(ui, &r);
        if r.clicked() {
            d.fields.insert(SHEET.into(), json!(index + 1));
        }
        ui.add_space(12.0);
        if let Some(sheet) = sheets.get(index) {
            let paper = serde_json::from_value::<Media>(super::save_pdf::get(d, "media").clone()).map(|m| tl!(m.label())).unwrap_or_default();
            let orientation = serde_json::from_value::<Orientation>(sheet["orientation"].clone()).ok();
            let turn = orientation
                .and_then(|o| Orientation::ALL.iter().position(|x| *x == o))
                .and_then(|i| Orientation::LABELS.get(i))
                .map_or("", |l| tl!(l));
            ui.label(egui::RichText::new(format!("{paper} {turn}")).color(t.text));
        }
        ui.add_space(12.0);
        let printer = crate::i18n::fmt(tl!("Printer: {name}"), &[("name", &printer_name(d))]);
        ui.label(egui::RichText::new(printer).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = impose_bar::print_button(ui, state);
            ring(ui, &r);
            if r.clicked() {
                *act = Some(Act::Print);
            }
        });
    });
}

/// The tab of sheet `i` (0-based): "Sheet 1"…
fn sheet_tab(ui: &mut egui::Ui, i: usize, selected: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let text = crate::i18n::fmt(tl!("Sheet {n}"), &[("n", &(i + 1).to_string())]);
    let font = if selected { theme::semibold(12.5) } else { egui::FontId::proportional(12.5) };
    let galley = ui.painter().layout_no_wrap(text.clone(), font, t.text);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 16.0, 24.0), egui::Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 4.0, t.tool_active);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    let color = if selected { t.text_strong } else { t.text };
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, &text));
    ring(ui, &resp);
    resp
}

#[cfg(test)]
pub(super) use sheet::{ART as ART_TEXTURE, NEW_PER_FRAME, PAGE as PAGE_RECT, slot_label};

#[cfg(test)]
mod tool_icon_tests {
    use super::{TOOLS, icons};

    /// Each tool in the column draws its own picture (arrow, grid, scissors, magnifier), never the
    /// dashed square that stands in for a missing icon, and no two tools share one.
    #[test]
    fn each_tool_draws_its_own_icon() {
        let drawn: Vec<&str> = TOOLS.iter().map(|(_, _, _, icon)| *icon).collect();
        assert!(drawn.iter().all(|i| icons::exists(i)), "{drawn:?}");
        let mut unique = drawn.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), TOOLS.len(), "{drawn:?}");
    }
}
