//! The bottom of the Print dialog: the summary line (Print Preview's, [`print_summary::line`]: the
//! sheets, the printer, what each sheet holds and the cut marks), in the alert colour when the
//! Issues tab counts a problem, and under it the buttons. On the left ? (print help: disabled, the
//! app has no print help page), Print Preview… (the large window) and ↗ (shows or hides the sheet
//! beside the tabs, `__thumbnail`); on the right Print (keeps the settings and prints; "Print
//! anyway (1 problem)" or disabled as "Doesn't fit the sheet", as in Print Preview), Cancel (closes
//! keeping nothing more) and Apply (keeps the settings with the document and stays open).

use serde_json::{Value, json};

use super::super::print_preview::{self, impose_bar};
use super::super::print_summary;
use super::super::save_pdf::get;
use super::{APPLY, THUMBNAIL, destination, issues_tab, thumbnail};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::widgets;

/// What a button asked for.
pub(super) enum Act {
    Print,
    Apply,
    Cancel,
}

/// The summary line for the job `pv` lays out, and whether it is a problem: one the line itself
/// sees (a slot without its page), one the Issues tab counts, or settings that can't print (then
/// the line is the reason).
pub(in crate::dialogs) fn summary_line(d: &Dialog, pv: &Result<Value, String>, has_doc: bool) -> (String, bool) {
    let problems = !issues_tab::list(pv, has_doc).is_empty();
    match pv {
        Ok(v) => {
            let copies = get(d, "copies").as_u64().unwrap_or(1).min(u64::from(u32::MAX)) as u32;
            let (text, problem) = print_summary::line(v, &destination(d), copies);
            (text, problem || problems)
        }
        // Said as the Issues tab says it: the grid that doesn't fit in the UI's language, else the
        // engine's reason without the command's prefix.
        Err(e) if impose_bar::doesnt_fit(e) => (impose_bar::doesnt_fit_text(&impose_bar::current(d), None), true),
        Err(e) => (issues_tab::reason(e), true),
    }
}

/// Draw the summary line and the buttons under it, as wide as the dialog's content → what was
/// pressed. Print Preview… and ↗ act here.
pub(super) fn show(ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>, has_doc: bool) -> Option<Act> {
    let width = ui.min_rect().width();
    ui.add_space(10.0);
    let (text, problem) = summary_line(d, pv, has_doc);
    print_summary::show(ui, &text, problem);
    ui.add_space(8.0);
    let state = impose_bar::print_state(pv);
    if state == impose_bar::PrintState::Blocked {
        // Enter doesn't send what the engine would refuse.
        widgets::reject_dialog_commit(ui.ctx());
    }
    let mut act = None;
    ui.allocate_ui_with_layout(egui::vec2(width, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        help_button(ui);
        let preview = widgets::flat_button_fit(ui, tl!("Print Preview…"), 96.0).on_hover_text(tl!("Each sheet large, as it prints"));
        ring(ui, &preview);
        if preview.clicked() {
            print_preview::open_from_print(d);
            return;
        }
        let on = thumbnail::shown(d);
        if thumbnail_button(ui, on).clicked() {
            d.fields.insert(THUMBNAIL.into(), json!(!on));
        }
        // Print, Cancel and Apply at the right end, in that order for Tab too: the room before
        // them is what is left once they are as wide as they were last drawn.
        let key = egui::Id::unique("print-dialog-buttons-width");
        let theirs = ui.ctx().data(|m| m.get_temp::<f32>(key)).unwrap_or(0.0);
        ui.add_space((ui.available_width() - theirs).max(16.0));
        let right = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let print = impose_bar::print_button(ui, state);
            ring(ui, &print);
            if print.clicked() {
                act = Some(Act::Print);
            }
            let cancel = widgets::secondary_button(ui, tl!("Cancel"));
            ring(ui, &cancel);
            if cancel.clicked() {
                act = Some(Act::Cancel);
            }
            let apply = widgets::secondary_button(ui, tl!("Apply")).on_hover_text(tl!("Keeps the settings with the document; the dialog stays open"));
            ring(ui, &apply);
            if apply.clicked() {
                act = Some(Act::Apply);
            }
        });
        ui.ctx().data_mut(|m| m.insert_temp(key, right.response.rect.width()));
    });
    if matches!(act, Some(Act::Apply)) {
        d.fields.insert(APPLY.into(), json!(true));
    }
    act
}

/// The ring a control the keyboard is on gets.
fn ring(ui: &egui::Ui, resp: &egui::Response) {
    if resp.has_focus() {
        let t = Tokens::get(ui.ctx());
        ui.painter().rect_stroke(resp.rect.expand(1.5), 5.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Outside);
    }
}

/// ?: the print help, disabled (there is no print help page to open), named for screen readers.
fn help_button(ui: &mut egui::Ui) {
    ui.add_enabled_ui(false, |ui| {
        let t = Tokens::get(ui.ctx());
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
        let color = t.text_disabled;
        ui.painter().circle_stroke(rect.center(), 9.0, egui::Stroke::new(1.2, color));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(12.5), color);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tl!("Print help")));
        resp.on_disabled_hover_text(tl!("There is no help page for printing yet"));
    });
}

/// ↗: shows or hides the sheet beside the tabs; pressed while it shows. The arrow is drawn here.
fn thumbnail_button(ui: &mut egui::Ui, on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let bg = if on {
        t.tool_active
    } else if resp.hovered() {
        t.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 4.0, bg);
    let color = if on { t.text_strong } else { t.icon };
    let stroke = egui::Stroke::new(1.5, color);
    let r = rect.shrink(7.0);
    // A diagonal arrow, out to the top right.
    ui.painter().line_segment([r.left_bottom(), r.right_top()], stroke);
    ui.painter().line_segment([r.right_top(), r.right_top() + egui::vec2(-6.0, 0.0)], stroke);
    ui.painter().line_segment([r.right_top(), r.right_top() + egui::vec2(0.0, 6.0)], stroke);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, tl!("Sheet thumbnail")));
    ring(ui, &resp);
    resp.on_hover_text(tl!("Shows or hides the sheet beside the dialog"))
}
