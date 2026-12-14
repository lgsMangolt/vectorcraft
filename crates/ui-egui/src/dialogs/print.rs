//! File → Print: the Print dialog. CorelDRAW's tabs ([`TABS`], drawn by [`tab_bar`]): General
//! ([`general_tab`]: the destination, the range, the copies and the print style), Color (colour
//! management), Composite (output, the inks of separations, graphics, printing as a bitmap,
//! overprints and the flattener), Layout ([`layout_tab`]: paper, orientation, the layers,
//! placement, scaling, tiling and the Imposition grid), Prepress (marks, bleed and the unprintable
//! margin) and Issues ([`issues_tab`]: each problem as an Error or a Warning with its fix, the
//! pages and the options changed). Beside the tab's content the sheet as it prints ([`thumbnail`],
//! which ↗ shows and hides); under them the summary line and the buttons ([`buttons`]).
//!
//! The fields are the print settings (`print.setup`'s; sections are objects such as `marks`) plus
//! `printer` (a name from `print.printers`, "" the system's default), `toFile` (save the job as a
//! PDF instead) and UI-only `__` keys, so agents fill the dialog with `ui.dialog.set`: `__section`
//! names the tab shown, and the sections of the dialog before the tabs still name the tab their
//! options went to ([`tab_of`]); `__sheet` is the sheet the thumbnail shows (0-based) and
//! `__thumbnail` false hides it; `__artboards` (the range choice Ignore Artboards replaced),
//! `__pagesText` (the pages typed while Current Page is chosen) and `__pages` (Pages, not Current
//! Page, is the choice) keep the General tab's range choices. Print (OK, `ui.dialog.confirm`) keeps
//! the settings with the document (`print.setup`) and prints them (`file.print`); Apply (`apply:
//! true`, then confirm) only keeps them and the dialog stays open; Done (`discard: true`, then
//! confirm: automation only, the dialog has no Done button any more) keeps them and closes; Cancel
//! keeps nothing more. Keeping settings the document already has changes nothing (no Undo step).
//! Enter in a field takes the field's value only; Enter on no control, or on a tab, is Print. The thumbnail, the
//! inks and the Issues tab come from `print.preview`: the dialog lays nothing out itself.
//!
//! `preset` names the print preset (the General tab's Print style) whose settings were loaded last:
//! setting it (the list, or `ui.dialog.set`) loads that preset's settings. Save As… names the
//! settings as a preset (`print.presets.save`); Current Page goes into it as Current Document, as a
//! preset has no page of its own. The same dialog edits a preset (kind
//! `printPreset`, from Edit → Print Presets): the same tabs, without the Destination, with the
//! preset's `name` where the Print style goes, and its own Save Preset and Cancel.

use std::sync::{Arc, LazyLock};

use serde_json::{Value, json};
use vectorcraft_color::cms::Intent;
use vectorcraft_geom::Rect as DRect;
use vectorcraft_pdf::{
    Choice, Emulsion, FontDownload, Media, Orientation, Origin, OutputMode, PrintArtboards, PrintImage, PrintLayers, PrintOverprints, PrintScaling,
    PrintSettings,
};

use super::save_pdf::{TOP_LABEL_WIDTH, choice, flag, get, heading, length, note, number, pick, row, row_with, set};
use super::{DialogSpec, form};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};
use vectorcraft_engine::cmd::printpresets::DEFAULT_PRESET;

mod buttons;
mod general_tab;
mod issues_tab;
mod layout_tab;
mod tab_bar;
mod thumbnail;

#[cfg(test)]
pub(super) use buttons::summary_line;
#[cfg(test)]
pub(super) use issues_tab::imposition_note;

pub(super) const KIND: &str = "print";

/// Its buttons are its own ([`buttons`]); `discard` (Done) and [`APPLY`] stay fields automation
/// confirms with.
pub(super) const SPEC: DialogSpec = DialogSpec {
    heading: |_| tl!("Print").into(),
    body,
    body_with_actions: Some(body_with_buttons),
    confirm,
    ok: Some("Print"),
    discard: Some("Done"),
    inputs: |_| &[APPLY],
    ..DialogSpec::FORM
};

/// The field Apply sets before confirming: keep the settings, stay open.
pub(super) const APPLY: &str = "apply";
/// The field that hides the sheet beside the tabs when false.
const THUMBNAIL: &str = "__thumbnail";

/// The dialog kind of the preset editor (New / Edit in Edit → Print Presets).
pub(super) const PRESET_KIND: &str = "printPreset";

pub(super) const PRESET_SPEC: DialogSpec = DialogSpec {
    heading: |d| if d.str(EDITING).is_empty() { tl!("New Print Preset") } else { tl!("Edit Print Preset") }.into(),
    body,
    confirm: confirm_preset,
    ok: Some("Save Preset"),
    ..DialogSpec::FORM
};

/// The preset editor's field holding the name of the saved preset it edits (empty: a new one).
const EDITING: &str = "__editing";
/// The field holding the name typed for Save As… (present while that row shows).
const SAVE_AS: &str = "__savePresetAs";
/// The preset whose settings were loaded last (`preset` loads its settings when it differs).
const LOADED: &str = "__loaded";

/// The tabs, in CorelDRAW's order.
pub(super) const TABS: [&str; 6] = ["General", "Color", "Composite", "Layout", "Prepress", "Issues"];

/// The tab `section` (`__section`) names: a tab, or a section of the dialog before the tabs, which
/// names the tab its options went to (`Marks and Bleed` → Prepress, `Advanced` → Composite,
/// `Summary` → Issues). Anything else is General.
pub(super) fn tab_of(section: &str) -> &'static str {
    match section {
        "Color Management" => "Color",
        "Output" | "Graphics" | "Advanced" => "Composite",
        "Marks and Bleed" => "Prepress",
        "Summary" => "Issues",
        s => TABS.iter().copied().find(|t| *t == s).unwrap_or(TABS[0]),
    }
}

/// The tab the dialog shows.
pub(super) fn current_tab(d: &Dialog) -> &'static str {
    tab_of(&d.str("__section"))
}

/// The default print settings as JSON: what a field an agent left out reads as.
static DEFAULTS: LazyLock<Value> = LazyLock::new(|| serde_json::to_value(PrintSettings::default()).unwrap_or_default());

/// The defaults of the settings a dialog of `kind` edits, when it is a Print dialog (or Print
/// Preview).
pub(super) fn defaults(kind: &str) -> Option<&'static Value> {
    is_print(kind).then(|| &*DEFAULTS)
}

/// Whether a dialog of `kind` edits print settings: the Print dialog, the preset editor or Print
/// Preview.
fn is_print(kind: &str) -> bool {
    kind == KIND || kind == PRESET_KIND || kind == super::print_preview::KIND
}

/// The defaults of the imposition settings (off unless set, so not in [`DEFAULTS`]).
static IMPOSITION: LazyLock<Value> = LazyLock::new(|| serde_json::to_value(vectorcraft_pdf::Imposition::default()).unwrap_or_default());

/// Whether `ui.dialog.set` takes `path` on a dialog of `kind` as a print setting the dialog may not
/// hold yet: one inside a section (`marks.trim`, `imposition.columns`), which it sets in place, or
/// the whole `imposition` (off unless set).
pub(super) fn takes_path(kind: &str, path: &str) -> bool {
    let at = |v: &Value, path: &str| path.split('.').try_fold(v, |v, k| v.get(k)).is_some();
    let inside = path.contains('.') && (at(&DEFAULTS, path) || path.strip_prefix("imposition.").is_some_and(|p| at(&IMPOSITION, p)));
    is_print(kind) && (path == "imposition" || inside)
}

/// Set when the Print Tiling tool placed the pages (`tileOrigin`): the placement is ignored.
pub(super) const PLACED: &str = "tileOrigin.placed";

/// The fields that aren't print settings.
const NOT_SETTINGS: [&str; 6] = ["printer", "toFile", "discard", APPLY, "preset", "name"];

/// The Printer list's entries besides the system's printers.
const DEFAULT_PRINTER: &str = "Default Printer";
const PDF_FILE: &str = "PDF File";

/// Open the Print dialog on the document's print settings and the printer used last (the system's
/// default when none was, or it is gone). The range chosen when they were kept comes back (the
/// app's `print_range_choice`, not the settings): Current Page is the artboard you are on now, not
/// the page it printed then.
pub fn open(app: &mut VectorcraftApp) -> Result<Value, String> {
    let st = app.session.active().ok_or("no document")?;
    let uid = st.uid;
    // The settings saved with the document, every field filled in (defaults if never set up).
    let saved: PrintSettings = st.doc.print_setup.clone().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    let mut fields = fields_of(&saved)?;
    let active = general_tab::active_page(app);
    if let Some((_, page, range)) = app.ui.print_range_choice.iter().find(|(u, ..)| *u == uid)
        && saved.artboards == PrintArtboards::Range
        && fields.get("range").and_then(Value::as_str) == Some(range.as_str())
    {
        if *page {
            fields.insert("range".into(), json!(active.to_string()));
        }
        fields.insert("__pages".into(), json!(!page));
    }
    let printers = crate::print::printers(app);
    let list = printers["printers"].as_array().map(Vec::as_slice).unwrap_or_default();
    let default = list.iter().find(|p| p["default"] == true).or(list.first()).and_then(|p| p["name"].as_str()).unwrap_or_default();
    // The printer used last, while the system still has it; else the default.
    let last = app.session.prefs.last_printer.as_str();
    let printer = if list.iter().any(|p| p["name"].as_str() == Some(last)) { last } else { default };
    fields.insert("printer".into(), json!(printer));
    fields.insert("toFile".into(), json!(!printers["service"].as_bool().unwrap_or(false)));
    fields.insert("__printers".into(), printers);
    fields.insert("__section".into(), json!(TABS[0]));
    fields.insert("__sheet".into(), json!(0));
    // The saved preset these settings are, if any (else [Default], shown as [Custom] if they differ):
    // a preset keeps Current Page as Current Document, and its own range is pages typed.
    let mut d = Dialog { kind: KIND.into(), fields };
    let mine = serde_json::from_value::<PrintSettings>(general_tab::as_preset(&d, active, settings(&d))).unwrap_or_else(|_| saved.clone());
    let presets = &app.session.prefs.print_presets;
    let preset = match presets.iter().find(|p| p.settings == mine) {
        Some(p) => p.name.as_str(),
        None => match presets.iter().find(|p| p.settings == saved) {
            Some(p) => {
                d.fields.insert("__pages".into(), json!(true));
                p.name.as_str()
            }
            None => DEFAULT_PRESET,
        },
    };
    d.fields.insert("preset".into(), json!(preset));
    d.fields.insert(LOADED.into(), json!(preset));
    app.ui.dialog = Some(d);
    Ok(Value::Null)
}

/// Remember the range chosen in `d` for the active document ([`open`] brings it back): Current
/// Page or Pages with the `range` kept; nothing for Current Document or Ignore Artboards.
fn remember_range(app: &mut VectorcraftApp, d: &Dialog) {
    let Some(uid) = app.session.active().map(|s| s.uid) else { return };
    let page = general_tab::current_page(d, general_tab::active_page(app));
    let list = &mut app.ui.print_range_choice;
    list.retain(|(u, ..)| *u != uid);
    if choice::<PrintArtboards>(d, "artboards") == Some(PrintArtboards::Range) {
        list.push((uid, page, get(d, "range").as_str().unwrap_or_default().to_string()));
    }
}

/// The settings of `d` as a print preset keeps them ([`general_tab::as_preset`]).
fn preset_settings(app: &VectorcraftApp, d: &Dialog) -> Value {
    general_tab::as_preset(d, general_tab::active_page(app), settings(d))
}

/// The settings as dialog fields.
fn fields_of(set: &PrintSettings) -> Result<serde_json::Map<String, Value>, String> {
    match serde_json::to_value(set).map_err(|e| e.to_string())? {
        Value::Object(fields) => Ok(fields),
        _ => Err("print settings are not an object".into()),
    }
}

/// Drop the name Save As… asks for (its row closes).
pub(super) fn stop_saving_preset(d: &mut Dialog) {
    d.fields.remove(SAVE_AS);
}

/// Load the settings of the preset `preset` names once it changed (the list, or `ui.dialog.set`):
/// they replace the dialog's settings whole, so a setting the preset leaves out (an imposition,
/// which is off unless set) is gone, not kept from before. In Print Preview a load that changes
/// the imposition keeps the one it replaces for Undo ([`super::print_preview::push_undo`]).
pub(super) fn sync_preset(app: &VectorcraftApp, d: &mut Dialog) -> Result<(), String> {
    let name = d.str("preset");
    if (d.kind != KIND && d.kind != super::print_preview::KIND) || name == d.str(LOADED) {
        return Ok(());
    }
    d.fields.insert(LOADED.into(), json!(name));
    let set = app.session.print_preset_settings(&name).ok_or_else(|| format!("no print preset named `{name}`"))?;
    let fields = fields_of(&set)?;
    if d.kind == super::print_preview::KIND {
        let imposition =
            |v: Option<&Value>| v.and_then(|v| serde_json::from_value::<vectorcraft_pdf::Imposition>(v.clone()).ok()).unwrap_or_default();
        let (was, now) = (imposition(d.fields.get("imposition")), imposition(fields.get("imposition")));
        if was != now && (was.active() || now.active()) {
            super::print_preview::push_undo(d);
        }
    }
    // The settings the preset doesn't hold go; the window's own fields (`__`) and those that
    // aren't settings stay.
    d.fields.retain(|k, _| k.starts_with("__") || NOT_SETTINGS.contains(&k.as_str()) || fields.contains_key(k));
    d.fields.extend(fields);
    // A preset's range is pages typed: a preset has no Current Page ([`general_tab::as_preset`]).
    if set.artboards == PrintArtboards::Range {
        d.fields.insert("__pages".into(), json!(true));
    }
    Ok(())
}

/// Save As…: save the settings under the typed name and pick that preset.
fn save_preset(app: &mut VectorcraftApp, d: &mut Dialog) -> Result<Value, String> {
    let settings = preset_settings(app, d);
    let r = app.run("print.presets.save", json!({ "name": d.str(SAVE_AS), "preset": DEFAULT_PRESET, "settings": settings }))?;
    d.fields.remove(SAVE_AS);
    d.fields.insert("preset".into(), r["name"].clone());
    d.fields.insert(LOADED.into(), r["name"].clone());
    Ok(r)
}

/// Open the preset editor on the saved preset `name`, or on a new preset starting from `preset`
/// (default: [Default]).
pub fn open_preset(app: &mut VectorcraftApp, params: &Value) -> Result<Value, String> {
    let s = |k: &str| params.get(k).and_then(Value::as_str);
    let (base, name, editing) = match s("name") {
        Some(name) => {
            let p = app.session.prefs.print_presets.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim()));
            let p = p.ok_or_else(|| format!("no saved print preset named `{name}` ({DEFAULT_PRESET} is protected: start a new one from it)"))?;
            (p.name.clone(), p.name.clone(), p.name.clone())
        }
        None => (s("preset").unwrap_or(DEFAULT_PRESET).to_string(), app.session.new_print_preset_name(), String::new()),
    };
    let set = app.session.print_preset_settings(&base).ok_or_else(|| format!("no print preset named `{base}`"))?;
    let mut fields = fields_of(&set)?;
    fields.insert("name".into(), json!(name));
    fields.insert(EDITING.into(), json!(editing));
    fields.insert("__section".into(), json!(TABS[0]));
    fields.insert("__sheet".into(), json!(0));
    app.ui.dialog = Some(Dialog { kind: PRESET_KIND.into(), fields });
    Ok(Value::Null)
}

/// Save Preset (the preset editor's OK): `print.presets.save`, then back to Edit → Print Presets on
/// it. A new preset may not take the name of another one.
fn confirm_preset(app: &mut VectorcraftApp, d: &Dialog) -> Result<Value, String> {
    let (name, editing) = (d.str("name"), d.str(EDITING));
    let p = if editing.is_empty() {
        if app.session.print_preset_settings(&name).is_some() {
            return Err(format!("a preset named `{}` exists", name.trim()));
        }
        json!({ "name": name, "preset": DEFAULT_PRESET, "settings": preset_settings(app, d) })
    } else {
        json!({ "name": editing, "newName": name, "settings": preset_settings(app, d) })
    };
    let r = app.run("print.presets.save", p)?;
    super::print_presets::open(app, r["name"].as_str());
    Ok(r)
}

/// The print settings the dialog stands for (`print.setup`'s `settings`).
pub(super) fn settings(d: &Dialog) -> Value {
    let mut p = form::params(d);
    if let Some(o) = p.as_object_mut() {
        for k in NOT_SETTINGS {
            o.remove(k);
        }
    }
    p
}

/// Print, Apply ([`APPLY`]) or Done (`discard`): keep the settings with the document (one undo
/// step when they changed; none, and the document untouched, when they didn't), then Print prints
/// them and closes, Done closes and Apply stays open. Settings that can't print keep the dialog
/// open, unchanged. While Save As… asks for a name, it saves the preset instead. Print
/// Preview's Print and Close confirm through here too.
pub(super) fn confirm(app: &mut VectorcraftApp, d: &Dialog) -> Result<Value, String> {
    let mut d = d.clone();
    // Done's and Apply's flags hold for this press only: the dialog may stay open.
    let done = d.fields.remove("discard").is_some_and(|v| v == true);
    let apply = d.fields.remove(APPLY).is_some_and(|v| v == true);
    let synced = sync_preset(app, &mut d);
    app.ui.dialog = Some(d.clone());
    synced?;
    // While Save As… asks for a name, OK (and Enter) saves the preset instead.
    if d.fields.contains_key(SAVE_AS) {
        let r = save_preset(app, &mut d);
        app.ui.dialog = Some(d);
        return r;
    }
    let settings = settings(&d);
    // Done or Apply with the settings the document has (its defaults when never set up): nothing
    // to keep, so the document gets no Undo step and isn't changed by only looking.
    let keep = !((done || apply) && unchanged(app, &settings));
    if keep {
        let p = json!({ "settings": settings });
        // Laid out first, so a bad range or overlap is refused before anything is kept.
        app.session.execute("print.preview", &p).map_err(|e| e.to_string())?;
        app.run("print.setup", p)?;
    }
    remember_range(app, &d);
    if done || apply {
        if done {
            app.ui.dialog = None;
        }
        return Ok(json!({ "settings": settings }));
    }
    let r = crate::print::run(app, &json!({ "settings": settings, "printer": d.str("printer"), "toFile": d.bool("toFile") }))?;
    // A job sent to a printer makes it the one the dialog opens on next time (PDF File doesn't).
    let printer = d.str("printer");
    // The job is sent: a preference that can't be kept must not keep the dialog open, where
    // printing again would send it twice.
    if r["printed"] == true && !printer.is_empty() && printer != app.session.prefs.last_printer {
        let _ = app.run("prefs.set", json!({ "key": "lastPrinter", "value": printer }));
    }
    app.ui.dialog = None;
    Ok(r)
}

/// Whether `settings` (the dialog's) are the ones the active document has: those saved with it,
/// else the defaults it opens the dialogs on.
fn unchanged(app: &VectorcraftApp, settings: &Value) -> bool {
    let Some(st) = app.session.active() else { return false };
    let saved: PrintSettings = st.doc.print_setup.clone().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    serde_json::from_value::<PrintSettings>(settings.clone()).is_ok_and(|s| s == saved)
}

// ---------- the dialog ----------

/// The preset editor: the tabs and the sheet; the frame draws Save Preset and Cancel. Just opened,
/// the keyboard goes to the preset's name, not to the first field drawn (the copies).
fn body(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) -> bool {
    if ui.data_mut(|m| m.remove_temp::<bool>(widgets::dialog_focus_flag())).is_some() {
        ui.data_mut(|m| m.insert_temp(general_tab::name_focus(), true));
    }
    draw(app, ui, d);
    ui.data_mut(|m| m.remove_temp::<bool>(general_tab::name_focus()));
    false
}

/// The Print dialog: the tabs, the sheet, the summary and its own buttons.
fn body_with_buttons(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) -> super::DialogAction {
    // Enter acts on the control that has the keyboard (a field takes its value, a button presses
    // itself), so it doesn't also print; with none, or on a tab (a click on a tab focuses it),
    // Enter is Print. While Save As… asks for a name, Enter saves the preset, as Print does then.
    let focus = ui.memory(|m| m.focused());
    let enter_on_control =
        ui.input(|i| i.key_pressed(egui::Key::Enter)) && focus.is_some_and(|id| !tab_bar::is_tab(id)) && !d.fields.contains_key(SAVE_AS);
    // Just opened, no field takes the keyboard (dialogs give it to the first one): Ctrl+P, then
    // Enter prints.
    if d.kind == KIND {
        ui.data_mut(|m| m.remove_temp::<bool>(widgets::dialog_focus_flag()));
    }
    let act = draw(app, ui, d);
    if enter_on_control || d.kind != KIND {
        widgets::reject_dialog_commit(ui.ctx());
    }
    match act {
        Some(buttons::Act::Print | buttons::Act::Apply) => super::DialogAction::Confirm,
        Some(buttons::Act::Cancel) => super::DialogAction::Cancel,
        None => super::DialogAction::None,
    }
}

/// The tabs, the chosen tab's content with the sheet beside it, and in the Print dialog the
/// summary and the buttons → what a button asked for. The sheet is drawn last, so Tab goes from
/// the tabs into the content, then to the buttons, and only then to the sheet.
fn draw(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) -> Option<buttons::Act> {
    if let Err(e) = sync_preset(app, d) {
        app.status(e);
    }
    general_tab::remember(d);
    let preview = preview_of(app, ui.ctx(), &settings(d));
    let has_doc = app.session.active().is_some();
    let shown = current_tab(d);
    tab_bar::show(ui, d, shown, issues(&preview, has_doc));
    ui.add_space(10.0);
    let tab = current_tab(d);
    let kind = d.kind.clone();
    let mut panel = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(500.0);
            egui::ScrollArea::vertical().id_salt(("print", tab)).max_height(380.0).auto_shrink([false, false]).show(ui, |ui| match tab {
                "Color" => color(ui, d),
                "Composite" => composite(app, ui, d, &preview),
                "Layout" => layout_tab::show(app, ui, d),
                "Prepress" => prepress(app, ui, d),
                "Issues" => issues_tab::show(app, ui, d, &preview, has_doc),
                _ => general_tab::show(app, ui, d, &preview),
            });
        });
        if thumbnail::shown(d) {
            ui.add_space(14.0);
            panel = Some(ui.allocate_exact_size(thumbnail::ROOM, egui::Sense::hover()).0);
        }
    });
    // A fix of the Issues tab opened Print Preview: the dialog is that window now.
    if d.kind != kind {
        return None;
    }
    let act = if d.kind == KIND { buttons::show(ui, d, &preview, has_doc) } else { None };
    if let Some(rect) = panel
        && d.kind == kind
    {
        let mut room = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        thumbnail::show(app, &mut room, d, &preview);
    }
    act
}

/// The Print style row ([Default], the saved presets; Custom (not saved) once the settings differ
/// from the preset's) with Save As…, and while Save As… asks for a name, the row taking it. Print
/// Preview's top bar has it too.
pub(super) fn preset_rows(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    preset_rows_sized(app, ui, d, TOP_LABEL_WIDTH, 300.0, 96.0);
}

/// [`preset_rows`] with the width of the label, of the list and of Save As….
pub(super) fn preset_rows_sized(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, label: f32, list: f32, button: f32) {
    let name = d.str("preset");
    let current = serde_json::from_value::<PrintSettings>(preset_settings(app, d)).ok();
    let same = current.is_some() && current == app.session.print_preset_settings(&name);
    let names: Vec<&str> = std::iter::once(DEFAULT_PRESET).chain(app.session.prefs.print_presets.iter().map(|p| p.name.as_str())).collect();
    let mut picked = None;
    let asking = d.fields.contains_key(SAVE_AS);
    let mut ask = false;
    row_with(ui, tl!("Print style:"), label, |ui| {
        // [Default] is ours (translated); the saved presets are names.
        let current = if same { name.as_str() } else { tl!("Custom (not saved)") };
        picked = super::mixed_dropdown(ui, "print-preset", current, &names, list, |k| k == 0).and_then(|i| names.get(i)).map(|n| n.to_string());
        let save = ui.add_enabled_ui(!asking, |ui| widgets::flat_button(ui, tl!("Save As…"), button)).inner;
        ask = save.on_hover_text(tl!("Save these settings as a print preset")).clicked();
    });
    if let Some(n) = picked {
        // Picking the preset shown again brings its settings back.
        d.fields.insert(LOADED.into(), json!(""));
        d.fields.insert("preset".into(), json!(n));
        if let Err(e) = sync_preset(app, d) {
            app.status(e);
        }
    }
    if ask {
        d.fields.insert(SAVE_AS.into(), json!(app.session.new_print_preset_name()));
    }
    if d.fields.contains_key(SAVE_AS) {
        row_with(ui, tl!("Save as preset:"), label, |ui| {
            form::text_edit(ui, d, SAVE_AS, 200.0);
            if widgets::flat_button(ui, tl!("Save"), 52.0).clicked()
                && let Err(e) = save_preset(app, d)
            {
                app.status(e);
            }
            if widgets::flat_button(ui, tl!("Cancel"), 60.0).clicked() {
                d.fields.remove(SAVE_AS);
            }
        });
    }
}

/// Where the job goes, as the Printer list shows it: PDF File (also whatever `toFile` says when
/// there is no print service), the default printer or a printer's name.
pub(super) fn destination(d: &Dialog) -> String {
    let printer = d.str("printer");
    let no_service = d.fields.get("__printers").and_then(|p| p["service"].as_bool()) == Some(false);
    if d.bool("toFile") || no_service {
        tl!(PDF_FILE).to_string()
    } else if printer.is_empty() {
        tl!(DEFAULT_PRINTER).to_string()
    } else {
        printer
    }
}

/// `print.preview` of `settings` (an error when they can't print), cached until they or the
/// document change.
pub(super) fn preview_of(app: &mut VectorcraftApp, ctx: &egui::Context, settings: &Value) -> Arc<Result<Value, String>> {
    let doc = app.session.active().map_or((0, 0), |s| (s.uid, s.revision));
    let stamp = egui::Id::unique((settings.to_string(), doc));
    let key = egui::Id::unique("print-preview");
    if let Some((s, v)) = ctx.data(|m| m.get_temp::<(egui::Id, Arc<Result<Value, String>>)>(key))
        && s == stamp
    {
        return v;
    }
    let v = Arc::new(app.session.execute("print.preview", &json!({ "settings": settings })).map_err(|e| e.to_string()));
    ctx.data_mut(|m| m.insert_temp(key, (stamp, v.clone())));
    v
}

/// A `[x0, y0, x1, y1]` array as a rectangle.
pub(super) fn rect_of(v: &Value) -> Option<DRect> {
    let n = |i: usize| v.get(i).and_then(Value::as_f64);
    Some(DRect::new(n(0)?, n(1)?, n(2)?, n(3)?))
}

/// The page `__sheet` shows (clamped to the pages there are) and how many there are.
fn current_sheet<'a>(d: &Dialog, pv: &'a Value) -> Option<(usize, usize, &'a Value)> {
    let sheets = pv["sheets"].as_array()?;
    let i = (d.f64("__sheet", 0.0).max(0.0) as usize).min(sheets.len().checked_sub(1)?);
    Some((i, sheets.len(), sheets.get(i)?))
}

/// A sheet with imposition: dragging can't move its art (imposition ignores the placement).
fn imposed(sheet: &Value) -> bool {
    sheet["cells"].as_array().is_some_and(|c| !c.is_empty())
}

/// Can dragging the preview of `sheet` move the placement? Not on an imposed sheet.
pub(super) fn draggable(sheet: &Value) -> bool {
    !imposed(sheet)
}

/// Move the placement so the art of `sheet` moves `(dx, dy)` points on the page: the move turned
/// back onto the paper (the page may be turned or mirrored), at the art's scale.
pub(super) fn move_placement(d: &mut Dialog, sheet: &Value, (dx, dy): (f64, f64)) {
    if !(dx.is_finite() && dy.is_finite()) {
        return;
    }
    let n = |k: &str, i: usize| sheet[k].get(i).and_then(Value::as_f64);
    let (Some(a), Some(b), Some(c), Some(e)) = (n("transform", 0), n("transform", 1), n("transform", 2), n("transform", 3)) else { return };
    let (Some(sx), Some(sy)) = (n("scale", 0), n("scale", 1)) else { return };
    let (sx, sy) = (sx / 100.0, sy / 100.0);
    if !(sx > 0.0 && sy > 0.0) {
        return;
    }
    // The transform's linear part is the page's turn times the scale, and the turn's inverse is
    // its transpose: the columns over the scale.
    let (px, py) = ((a * dx + b * dy) / sx, (c * dx + e * dy) / sy);
    if get(d, PLACED).as_bool() == Some(true) {
        // Pages the Print Tiling tool placed: their corner moves the other way over the art.
        let x = get(d, "tileOrigin.x").as_f64().unwrap_or(0.0) - px / sx;
        let y = get(d, "tileOrigin.y").as_f64().unwrap_or(0.0) - py / sy;
        set(d, "tileOrigin.x", json!(within_limit(x)));
        set(d, "tileOrigin.y", json!(within_limit(y)));
        return;
    }
    let x = get(d, "placement.x").as_f64().unwrap_or(0.0) + px;
    let y = get(d, "placement.y").as_f64().unwrap_or(0.0) + py;
    set(d, "placement.x", json!(within_limit(x)));
    set(d, "placement.y", json!(within_limit(y)));
}

/// A placement or tile origin as the engine takes it: two decimals, at most 14400 pt either way
/// (a drag far past the paper stops there instead of making the settings invalid).
fn within_limit(v: f64) -> f64 {
    round2(v).clamp(-14_400.0, 14_400.0)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

// ---------- the tabs ----------

/// How many problems the Issues tab counts ([`issues_tab::list`]): the preview's warnings, or the
/// reason the settings can't print (none for a preset edited without a document, which has no
/// pages to lay out).
pub(super) fn issues(pv: &Result<Value, String>, has_doc: bool) -> usize {
    issues_tab::list(pv, has_doc).len()
}

/// Composite: how the job is output (mode, emulsion, image, printing as a bitmap), the inks of
/// separations, graphics, and overprints and the flattener.
fn composite(app: &VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    heading(ui, tl!("Output"));
    output(ui, d);
    inks(ui, d, pv);
    graphics(ui, d);
    overprints(app, ui, d);
}

/// Prepress: the printer's marks, the bleed, and the paper's edge the printer can't reach.
fn prepress(app: &VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    super::save_pdf::marks_and_bleeds(app, ui, d);
    heading(ui, tl!("Printer"));
    row(ui, tl!("Unprintable margin:"), |ui| length(ui, d, "margin", app.session.general_unit(), true));
    note(ui, tl!("The edge of the paper the printer can't reach: the art goes inside it, and the preview shows it dashed."));
}

/// The output's mode, emulsion and image, and printing each page as one image.
fn output(ui: &mut egui::Ui, d: &mut Dialog) {
    row(ui, tl!("Mode:"), |ui| {
        pick::<OutputMode>(ui, d, "output.mode", 160.0, |_| true);
    });
    row(ui, tl!("Emulsion:"), |ui| {
        pick::<Emulsion>(ui, d, "output.emulsion", 160.0, |_| true);
    });
    row(ui, tl!("Image:"), |ui| {
        pick::<PrintImage>(ui, d, "output.image", 160.0, |_| true);
    });
    let separations = choice::<OutputMode>(d, "output.mode") == Some(OutputMode::Separations);
    flag(ui, d, "output.spotsToProcess", tl!("Convert All Spot Colors to Process"), separations);
    flag(ui, d, "advanced.printAsBitmap", tl!("Print as Bitmap"), !separations);
    note(ui, tl!("Each page prints as one image, at the document's raster effects resolution."));
}

/// The document's inks, which separations print one page each of.
fn inks(ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    let separations = choice::<OutputMode>(d, "output.mode") == Some(OutputMode::Separations);
    heading(ui, tl!("Document Ink Options"));
    let inks = pv.as_ref().ok().and_then(|v| v["inks"].as_array()).map(Vec::as_slice).unwrap_or_default();
    if !separations || inks.is_empty() {
        note(ui, tl!("Separations list the document's inks here: one page per ink that prints."));
        return;
    }
    let t = Tokens::get(ui.ctx());
    egui::Grid::new("print-inks").num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
        for h in [tl!("Print"), tl!("Ink"), tl!("Frequency"), tl!("Angle")] {
            ui.label(egui::RichText::new(h).size(11.5).color(t.text_dim));
        }
        ui.end_row();
        for ink in inks {
            let name = ink["name"].as_str().unwrap_or_default();
            let on = ink["print"].as_bool().unwrap_or(true);
            if widgets::check_box(ui, name, on, true) {
                set_ink(d, name, "print", json!(!on));
            }
            let spot = if ink["spot"] == true { format!(" ({})", tl!("spot")) } else { String::new() };
            ui.label(egui::RichText::new(format!("{name}{spot}")).color(t.text));
            for (k, suffix) in [("frequency", " lpi"), ("angle", "°")] {
                let v = ink[k].as_f64().unwrap_or(0.0);
                let heading = if k == "frequency" { tl!("Frequency") } else { tl!("Angle") };
                let field_name = format!("{heading} {name}");
                if let Some(x) = widgets::plain_field_named(ui, ("print-ink", name, k), Some(&field_name), v, suffix, 2, 72.0) {
                    set_ink(d, name, k, json!(x));
                }
            }
            ui.end_row();
        }
    });
    note(ui, tl!("Frequencies and angles are the output device's to apply."));
}

/// Set option `key` of ink `name` in `output.inks` (the ink gets its own entry the first time).
fn set_ink(d: &mut Dialog, name: &str, key: &str, value: Value) {
    let mut inks = get(d, "output.inks").as_array().cloned().unwrap_or_default();
    match inks.iter_mut().find(|i| i["name"] == name) {
        Some(ink) => ink[key] = value,
        None => {
            let mut ink = json!({ "name": name, "print": true });
            ink[key] = value;
            inks.push(ink);
        }
    }
    set(d, "output.inks", Value::Array(inks));
}

fn graphics(ui: &mut egui::Ui, d: &mut Dialog) {
    heading(ui, tl!("Paths"));
    flag(ui, d, "graphics.autoFlatness", tl!("Automatic flatness"), true);
    let auto = get(d, "graphics.autoFlatness").as_bool() == Some(true);
    row(ui, tl!("Flatness:"), |ui| {
        number(ui, d, "graphics.flatness", "", !auto);
        ui.label(egui::RichText::new(tl!("0.2 (quality) to 100 (speed)")).size(11.5).color(Tokens::get(ui.ctx()).text_dim));
    });
    heading(ui, tl!("Fonts"));
    row(ui, tl!("Download:"), |ui| {
        pick::<FontDownload>(ui, d, "graphics.fonts", 160.0, |_| true);
    });
}

fn color(ui: &mut egui::Ui, d: &mut Dialog) {
    let profiles = vectorcraft_color::cms::profiles();
    let names: Vec<&str> = std::iter::once(SAME_AS_SOURCE).chain(profiles.iter().map(|p| p.name.as_str())).collect();
    row(ui, tl!("Printer profile:"), |ui| super::save_pdf::profile_pick(ui, d, "color.profile", &names, 1, true));
    note(ui, tl!("Composite colours are converted to it; separations separate with it when it is a CMYK profile."));
    row(ui, tl!("Rendering intent:"), |ui| {
        let current = serde_json::from_value::<Intent>(get(d, "color.intent").clone()).unwrap_or_default();
        let labels: Vec<&str> = Intent::ALL.iter().map(Intent::label).collect();
        if let Some(i) = widgets::dropdown(ui, "color.intent", current.label(), &labels, 200.0).and_then(|i| Intent::ALL.get(i)) {
            set(d, "color.intent", serde_json::to_value(i).unwrap_or_default());
        }
    });
    note(ui, tl!("How colours outside the press's gamut are separated."));
    flag(ui, d, "color.preserveNumbers", tl!("Preserve CMYK Numbers"), true);
    note(ui, tl!("CMYK colours print with their own values; off, they go through the colour settings too."));
}

/// Overprints and the transparency flattener's preset.
fn overprints(app: &VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let composite = choice::<OutputMode>(d, "output.mode") != Some(OutputMode::Separations);
    heading(ui, tl!("Overprint and Transparency Flattener Options"));
    row(ui, tl!("Overprints:"), |ui| {
        ui.add_enabled_ui(composite, |ui| pick::<PrintOverprints>(ui, d, "advanced.overprints", 160.0, |_| true));
    });
    let presets = app.session.flattener_presets();
    let names: Vec<&str> = std::iter::once(KEEP_TRANSPARENCY).chain(presets.iter().map(|p| p.name.as_str())).collect();
    // None and the built-in presets are ours; the saved presets are names.
    let builtins = names.len().saturating_sub(app.session.prefs.flattener_presets.len());
    row(ui, tl!("Preset:"), |ui| super::save_pdf::profile_pick(ui, d, "advanced.flattenerPreset", &names, builtins, true));
    note(
        ui,
        tl!(
            "Simulate prints overprints as Overprint Preview shows them; separations always keep them. A preset flattens transparency before printing (PostScript files always flatten it)."
        ),
    );
}

/// The Printer Profile entry for no conversion.
const SAME_AS_SOURCE: &str = "Same As Source";
/// The flattener Preset entry for transparency printed as it is.
const KEEP_TRANSPARENCY: &str = "None (keep transparency)";

/// The tab an option is set in (its index in [`TABS`]), and whether its first key is the tab's
/// own object (`color.intent` → Color › Intent, `advanced.overprints` → Composite › Overprints).
pub(super) fn section_of(option: &str) -> (usize, bool) {
    match option.split('.').next().unwrap_or_default() {
        "copies" | "collate" | "reverse" | "artboards" | "range" => (0, false),
        "color" => (1, true),
        "output" | "graphics" => (2, false),
        "advanced" => (2, true),
        "marks" | "bleed" | "margin" => (4, false),
        _ => (3, false),
    }
}

/// `output.mode` → "Composite › Output › Mode", `placement.x` → "Layout › Placement › X".
pub(super) fn option_label(option: &str) -> String {
    let (tab, own) = section_of(option);
    let keys = option.split('.').skip(usize::from(own)).map(|k| form::humanize(k).trim_end_matches(':').to_string());
    std::iter::once(TABS.get(tab).copied().unwrap_or_default().to_string()).chain(keys).collect::<Vec<_>>().join(" › ")
}

/// Changed options (`{option, value}`) with their choices as the dialog names them
/// (`tileFull` → "Tile Full Pages").
pub(super) fn labelled(changed: &mut [Value]) {
    fn label<T: Choice>(id: &str) -> Option<&'static str> {
        T::IDS.iter().position(|i| *i == id).and_then(|i| T::LABELS.get(i)).copied()
    }
    for c in changed {
        let Some(id) = c["value"].as_str() else { continue };
        let named = match c["option"].as_str().unwrap_or_default() {
            "artboards" => label::<PrintArtboards>(id),
            "media" => label::<Media>(id),
            "orientation" => label::<Orientation>(id),
            "printLayers" => label::<PrintLayers>(id),
            "placement.origin" => label::<Origin>(id),
            "scaling" => label::<PrintScaling>(id),
            "marks.kind" => label::<vectorcraft_pdf::MarkKind>(id),
            "output.mode" => label::<OutputMode>(id),
            "output.emulsion" => label::<Emulsion>(id),
            "output.image" => label::<PrintImage>(id),
            "graphics.fonts" => label::<FontDownload>(id),
            "advanced.overprints" => label::<PrintOverprints>(id),
            "color.intent" => serde_json::from_value::<Intent>(c["value"].clone()).ok().map(|i| i.label()),
            _ => None,
        };
        if let Some(l) = named {
            c["value"] = json!(l);
        }
    }
}
