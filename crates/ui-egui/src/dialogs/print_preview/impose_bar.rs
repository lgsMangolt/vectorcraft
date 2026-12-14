//! The Imposition bar of Print Preview, and what the window does when the grid doesn't fit.
//!
//! With the Imposition tool the bar has two rows. **Grid**: Columns and Rows (whole numbers, 1–50),
//! the H and V gaps (millimetres to a hundredth, 0–50, kept in points in `imposition.gapX` and
//! `gapY`), Cut marks (`imposition.cutMarks`) and Most That Fits, which shows on its own button how
//! much fits and applies it. **Pages**: the three
//! fills (`imposition.fill`) with a hint of what each sheet holds, and Undo. Columns and rows of
//! 1 × 1 turn the imposition off (the `imposition` field is removed).
//!
//! A grid the paper can't hold makes `print.preview` fail with "at most C × R fit": the window then
//! shows a red band above the sheet (never over the slots, which aren't drawn) with Use C × R and
//! Undo, and Print is disabled as "Doesn't fit the sheet". A slot that asks for a page that doesn't
//! exist makes Print say "Print anyway (1 problem)" in the warning colour. The band and that state
//! are announced to screen readers when they appear.
//!
//! The window computes nothing of this: how much fits comes from `print.imposition.most`, how many
//! sheets and empty slots from `print.preview`. Every change goes through [`edit`], which keeps the
//! imposition it replaces on the Undo stack (`__undo`): a change that alters nothing that prints
//! (nothing the bar lets you do: the gaps are off on a 1 × 1 grid) keeps nothing, and a number scrubbed by dragging
//! its label is one entry however many steps the drag passes.

use serde_json::{Value, json};
use vectorcraft_doc::Unit;
use vectorcraft_pdf::{Choice, Imposition, ImpositionFill, MAX_GAP, MAX_GRID};

use super::super::print;
use super::{NOTICE, TOOL, UNDO, push_undo, ring, slots, undo};
use crate::state::Dialog;
use crate::theme::{self, Tokens};
use crate::{VectorcraftApp, i18n, widgets};

/// How Print stands: what its button says and whether it can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::dialogs) enum PrintState {
    /// Nothing to warn about.
    Ready,
    /// This many slots ask for a page that doesn't exist: they print empty.
    Problems(usize),
    /// The grid doesn't fit the sheet: the engine would refuse it.
    Blocked,
}

/// Whether the error of `print.preview` says the grid doesn't fit the paper.
pub(in crate::dialogs) fn doesnt_fit(error: &str) -> bool {
    error.contains("doesn't fit") && error.contains("at most")
}

/// How Print stands for what `print.preview` returned.
pub(in crate::dialogs) fn print_state(preview: &Result<Value, String>) -> PrintState {
    match preview {
        Err(e) if doesnt_fit(e) => PrintState::Blocked,
        Ok(v) => match v["imposition"]["missing"].as_array().map_or(0, Vec::len) {
            0 => PrintState::Ready,
            n => PrintState::Problems(n),
        },
        Err(_) => PrintState::Ready,
    }
}

/// The Print button as `state` says: normal, in the warning colour with the problems counted, or
/// disabled. Anything but normal is announced.
pub(in crate::dialogs) fn print_button(ui: &mut egui::Ui, state: PrintState) -> egui::Response {
    let live = egui::accesskit::Live::Assertive;
    match state {
        PrintState::Ready => widgets::primary_button(ui, tl!("Print")),
        PrintState::Blocked => {
            let r = widgets::primary_button_enabled(ui, tl!("Doesn't fit the sheet"), false);
            ui.ctx().accesskit_node_builder(r.id, |n| n.set_live(live));
            r
        }
        PrintState::Problems(n) => {
            let text = i18n::trn(i18n::current(), n as u64, "Print anyway ({n} problem)", "Print anyway ({n} problems)");
            let r = alert_button(ui, &text);
            ui.ctx().accesskit_node_builder(r.id, |n| n.set_live(live));
            r
        }
    }
}

/// The WCAG contrast ratio of two colours.
fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
    let lum = |c: egui::Color32| {
        let ch = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A button in the warning colour, as wide as its label needs.
fn alert_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    // The theme's text colour that reads best on the warning colour.
    let fg = [t.text_strong, t.text, t.panel_darker, t.input]
        .into_iter()
        .max_by(|a, b| contrast(*a, t.warning).total_cmp(&contrast(*b, t.warning)))
        .unwrap_or(t.text_strong);
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::semibold(12.5), fg);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2((galley.size().x + 32.0).max(72.0), 28.0), egui::Sense::click());
    let bg = if resp.hovered() { t.warning.gamma_multiply(0.85) } else { t.warning };
    ui.painter().rect_filled(rect, 6.0, bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    resp
}

/// The imposition the dialog holds: its `imposition` field, else the default grid (1 × 1).
pub(in crate::dialogs) fn current(d: &Dialog) -> Imposition {
    d.fields.get("imposition").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

/// The decimals the gap fields show and take (millimetres): a gap of 2.4 mm reads 2.4, not 2.
pub(in crate::dialogs) const GAP_DECIMALS: usize = 2;

/// A gap of `pt` points as the gap fields show it: millimetres to [`GAP_DECIMALS`] places.
pub(in crate::dialogs) fn gap_mm(pt: f64) -> f64 {
    let scale = 10f64.powi(GAP_DECIMALS as i32);
    (Unit::Millimeters.from_pt(pt) * scale).round() / scale
}

/// Where the frame of a scrub that already put an entry on the Undo stack is kept (egui memory).
fn drag_key() -> egui::Id {
    egui::Id::unique("print-preview-scrub-undo")
}

/// Change the imposition with `f`: when that changes it, the one it replaces goes on the Undo stack
/// ([`push_undo`]). A grid of 1 × 1 turns imposition off: the field is removed, and a change to a
/// grid that is off and stays off (a gap on a 1 × 1 grid) changes nothing and keeps nothing. The
/// values of one scrub (a drag on a number's label) are one entry: the first keeps what it
/// replaces. Returns whether it changed.
pub(in crate::dialogs) fn edit(ctx: &egui::Context, d: &mut Dialog, f: impl FnOnce(&mut Imposition)) -> bool {
    let was = current(d);
    let mut now = was.clone();
    f(&mut now);
    if now == was || !(was.active() || now.active()) {
        return false;
    }
    let scrubbing =
        matches!(crate::scrub::phase(ctx), crate::scrub::Phase::Dragging | crate::scrub::Phase::Released | crate::scrub::Phase::Cancelled);
    let kept = scrubbing && ctx.data(|m| m.get_temp::<bool>(drag_key())).unwrap_or(false);
    if !kept {
        push_undo(d);
    }
    if scrubbing {
        ctx.data_mut(|m| m.insert_temp(drag_key(), true));
    }
    if now.active() {
        if let Ok(v) = serde_json::to_value(&now) {
            d.fields.insert("imposition".into(), v);
        }
    } else {
        d.fields.remove("imposition");
    }
    true
}

/// Once a scrub is over: when the drag came back to where it began (Escape, or dragged back) its one
/// entry restores nothing, so it goes.
fn settle_scrub(ctx: &egui::Context, d: &mut Dialog) {
    if crate::scrub::phase(ctx) != crate::scrub::Phase::Idle || !ctx.data(|m| m.get_temp::<bool>(drag_key())).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|m| m.remove::<bool>(drag_key()));
    // The same imposition however it was written (a restored value keeps the keys it was given).
    let parsed = |v: &Value| serde_json::from_value::<Imposition>(v.clone()).unwrap_or_default();
    let now = parsed(&d.fields.get("imposition").cloned().unwrap_or(Value::Null));
    if let Some(stack) = d.fields.get_mut(UNDO).and_then(Value::as_array_mut)
        && stack.last().is_some_and(|before| parsed(before) == now)
    {
        stack.pop();
    }
}

/// `print.imposition.most` for `settings` (columns and rows of the most that fit), kept until the
/// settings or the document change. `None` when the engine can't say, or when no slot fits.
pub(in crate::dialogs) fn most_of(app: &mut VectorcraftApp, ctx: &egui::Context, settings: &Value) -> Option<(u32, u32)> {
    let doc = app.session.active().map_or((0, 0), |s| (s.uid, s.revision));
    let stamp = egui::Id::unique((settings.to_string(), doc));
    let key = egui::Id::unique("print-preview-most");
    if let Some((s, v)) = ctx.data(|m| m.get_temp::<(egui::Id, Option<(u32, u32)>)>(key))
        && s == stamp
    {
        return v;
    }
    // Not even one slot fits (0 × 0): there is no grid to offer.
    let v = app.session.execute("print.imposition.most", &json!({ "settings": settings })).ok().and_then(|r| {
        let n = |k: &str| r[k].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
        Some((n("columns")?, n("rows")?))
    });
    ctx.data_mut(|m| m.insert_temp(key, (stamp, v)));
    v
}

/// The bar (with the Imposition tool) and, whatever the tool, the band when the grid doesn't fit
/// and the notice of what the keyboard refused.
pub(super) fn show(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let ctx = ui.ctx().clone();
    settle_scrub(&ctx, d);
    let settings = print::settings(d);
    let preview = print::preview_of(app, &ctx, &settings);
    let most = most_of(app, &ctx, &settings);
    let bar = d.str(TOOL) == "impose";
    if bar {
        grid_row(ui, d, most);
        pages_row(ui, d, &preview);
        if current(d).active() && current(d).fill == ImpositionFill::Custom {
            slots::row(app, ui, d);
        }
    }
    if matches!(print_state(&preview), PrintState::Blocked) {
        band(ui, d, most);
    } else if bar {
        ui.add_space(4.0);
    }
    notice(ui, d);
}

/// What the keyboard refused (`__notice`), in the warning colour and announced as it appears.
fn notice(ui: &mut egui::Ui, d: &Dialog) {
    let text = d.str(NOTICE);
    if text.is_empty() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        super::super::print_summary::paint_alert(ui.painter(), rect, t.warning);
        let label = ui.add(egui::Label::new(egui::RichText::new(text).color(t.warning).size(12.5)).selectable(false));
        ui.ctx().accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Assertive));
    });
    ui.add_space(4.0);
}

/// A row's title at its left, wide enough for both rows to line up.
pub(super) fn row_title(ui: &mut egui::Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.allocate_ui_with_layout(egui::vec2(64.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(64.0);
        ui.label(egui::RichText::new(text).font(theme::semibold(12.5)).color(t.text_strong));
    });
}

/// Columns, Rows, the gaps and Most That Fits.
fn grid_row(ui: &mut egui::Ui, d: &mut Dialog, most: Option<(u32, u32)>) {
    ui.horizontal_wrapped(|ui| {
        row_title(ui, tl!("Grid"));
        let now = current(d);
        for (label, id, value, set) in [
            (tl!("Columns:"), "columns", now.columns, (|i: &mut Imposition, v: u32| i.columns = v) as fn(&mut Imposition, u32)),
            (tl!("Rows:"), "rows", now.rows, |i, v| i.rows = v),
        ] {
            widgets::field_label(ui, label);
            // Typed, stepped or scrubbed, it stays within 1–50 (what the engine takes).
            if let Some(v) = widgets::range_field(ui, ("print-preview-grid", id), f64::from(value), 1.0..=f64::from(MAX_GRID), "", 0, 52.0)
                && v.is_finite()
            {
                edit(ui.ctx(), d, |i| set(i, v.round().clamp(1.0, f64::from(MAX_GRID)) as u32));
            }
            ui.add_space(6.0);
        }
        // Off with a 1 × 1 grid (no imposition to put a gap in), as the fill buttons are.
        ui.add_enabled_ui(now.active(), |ui| {
            for (label, id, pt, set) in [
                (tl!("H gap:"), "gapX", now.gap_x, (|i: &mut Imposition, v: f64| i.gap_x = v) as fn(&mut Imposition, f64)),
                (tl!("V gap:"), "gapY", now.gap_y, |i, v| i.gap_y = v),
            ] {
                widgets::field_label(ui, label);
                let shown = gap_mm(pt);
                let max = Unit::Millimeters.from_pt(MAX_GAP).round();
                if let Some(mm) = widgets::range_field(ui, ("print-preview-grid", id), shown, 0.0..=max, "", GAP_DECIMALS, 52.0)
                    && mm.is_finite()
                    && mm != shown
                {
                    // Millimetres to a hundredth, kept in points, never past what the engine takes.
                    edit(ui.ctx(), d, |i| set(i, Unit::Millimeters.to_pt(mm).clamp(0.0, MAX_GAP)));
                }
                ui.label(egui::RichText::new("mm").color(Tokens::get(ui.ctx()).text_dim));
                ui.add_space(6.0);
            }
            cut_marks(ui, d);
            ui.add_space(6.0);
        });
        let text = match most {
            Some((c, r)) => i18n::fmt(tl!("Most that fits ({columns} × {rows})"), &[("columns", &c.to_string()), ("rows", &r.to_string())]),
            None => tl!("Most that fits").to_string(),
        };
        let r = widgets::flat_button_fit(ui, &text, 120.0).on_hover_text(tl!("Fills the sheet with the most slots that fit"));
        ring(ui, &r);
        if r.clicked()
            && let Some((c, rows)) = most
        {
            edit(ui.ctx(), d, |i| {
                i.columns = c;
                i.rows = rows;
            });
        }
    });
}

/// The grid's Cut marks box (`imposition.cutMarks`, on unless turned off), off with a 1 × 1 grid;
/// a change is one Undo step ([`edit`]). The Grid row has it, and the Print dialog's Layout tab.
pub(in crate::dialogs) fn cut_marks(ui: &mut egui::Ui, d: &mut Dialog) {
    let now = current(d);
    if widgets::check_tip(ui, tl!("Cut marks"), now.cut_marks, now.active(), tl!("Marks along the grid's cut lines")) {
        edit(ui.ctx(), d, |i| i.cut_marks = !now.cut_marks);
    }
}

/// What the red band (and the Print dialog's Issues tab) says when the grid `now` doesn't fit:
/// with `most`, how much does.
pub(in crate::dialogs) fn doesnt_fit_text(now: &Imposition, most: Option<(u32, u32)>) -> String {
    let (c, r) = (now.columns.to_string(), now.rows.to_string());
    match most {
        Some((mc, mr)) => i18n::fmt(
            tl!("The {columns} × {rows} grid doesn't fit: this sheet holds at most {most_columns} × {most_rows}"),
            &[("columns", &c), ("rows", &r), ("most_columns", &mc.to_string()), ("most_rows", &mr.to_string())],
        ),
        None => i18n::fmt(tl!("The {columns} × {rows} grid doesn't fit this sheet"), &[("columns", &c), ("rows", &r)]),
    }
}

/// The three fills, what each sheet holds, and Undo.
fn pages_row(ui: &mut egui::Ui, d: &mut Dialog, preview: &Result<Value, String>) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        row_title(ui, tl!("Pages"));
        let now = current(d);
        // With a 1 × 1 grid there is no imposition to fill: the buttons wait for a grid.
        ui.add_enabled_ui(now.active(), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (fill, label) in ImpositionFill::ALL.iter().zip(ImpositionFill::LABELS) {
                let on = now.fill == *fill;
                let text = egui::RichText::new(tl!(label)).size(12.5).color(if on { t.text_strong } else { t.text });
                let r = ui.add(egui::Button::selectable(on, text).min_size(egui::vec2(0.0, 24.0)));
                ring(ui, &r);
                if r.clicked() && !on {
                    edit(ui.ctx(), d, |i| i.fill = *fill);
                }
            }
        });
        ui.add_space(8.0);
        if let Some(hint) = hint(&now, preview) {
            ui.label(egui::RichText::new(hint).size(12.0).color(t.text_dim));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| undo_button(ui, d));
    });
}

/// What each sheet holds with the fill in force: how many sheets (a page each) or how many slots
/// the last one leaves empty, as `print.preview` counted them.
fn hint(now: &Imposition, preview: &Result<Value, String>) -> Option<String> {
    let i = preview.as_ref().ok()?.get("imposition").filter(|i| i.is_object())?;
    let n = |k: &str| i[k].as_u64().unwrap_or(0);
    match now.fill {
        ImpositionFill::PerPage => {
            Some(i18n::trn(i18n::current(), n("sheets"), "Each sheet is all one page: {n} sheet", "Each sheet is all one page: {n} sheets"))
        }
        ImpositionFill::Sequence => Some(match n("emptySlots") {
            0 => tl!("No empty slots on the last sheet").to_string(),
            e => i18n::trn(i18n::current(), e, "{n} empty slot on the last sheet", "{n} empty slots on the last sheet"),
        }),
        ImpositionFill::Custom => None,
    }
}

/// Undo: the imposition before the last change, enabled while there is one.
fn undo_button(ui: &mut egui::Ui, d: &mut Dialog) {
    let has = d.fields.get(UNDO).and_then(Value::as_array).is_some_and(|a| !a.is_empty());
    let r = ui
        .add_enabled_ui(has, |ui| widgets::flat_button_fit(ui, tl!("Undo"), 72.0).on_hover_text(tl!("Undo the last change to the imposition")))
        .inner;
    ring(ui, &r);
    if r.clicked() {
        undo(d);
    }
}

/// The red band above the sheet: the grid doesn't fit, what does, Use that, and Undo.
fn band(ui: &mut egui::Ui, d: &mut Dialog, most: Option<(u32, u32)>) {
    let t = Tokens::get(ui.ctx());
    let text = doesnt_fit_text(&current(d), most);
    egui::Frame::new()
        .fill(t.error.gamma_multiply(0.22))
        .stroke(egui::Stroke::new(1.0, t.error))
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                super::super::print_summary::paint_alert(ui.painter(), rect, t.error);
                let label = ui.add(egui::Label::new(egui::RichText::new(text).color(t.text_strong).size(12.5)).selectable(false));
                // Read out as soon as it shows.
                ui.ctx().accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Assertive));
                if let Some((mc, mr)) = most {
                    let name = i18n::fmt(tl!("Use {columns} × {rows}"), &[("columns", &mc.to_string()), ("rows", &mr.to_string())]);
                    let use_it = widgets::flat_button_fit(ui, &name, 72.0);
                    ring(ui, &use_it);
                    if use_it.clicked() {
                        edit(ui.ctx(), d, |i| {
                            i.columns = mc;
                            i.rows = mr;
                        });
                    }
                }
                undo_button(ui, d);
            });
        });
    ui.add_space(4.0);
}
