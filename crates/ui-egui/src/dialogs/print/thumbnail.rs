//! The sheet beside the Print dialog's tabs, which ↗ shows and hides (`__thumbnail`: shown unless
//! false; the preset editor always shows it). It is the sheet `__sheet` as it prints, drawn by
//! Print Preview's own code ([`print_preview::paint_sheet`]): every slot of an imposed sheet, the
//! imageable area, the trim and the cut marks. ◀ ▶ step through the sheets, and under them what
//! the sheet is. Dragging the art moves its placement on the paper (not when tiling, nor with
//! imposition, which ignores the placement).

use serde_json::{Value, json};
use vectorcraft_pdf::PrintScaling;

use super::super::print_preview;
use super::super::save_pdf::choice;
use super::{PRESET_KIND, THUMBNAIL, current_sheet, draggable, move_placement, round2};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};

/// The sheet's room.
const SHEET: egui::Vec2 = egui::vec2(220.0, 250.0);
/// The room the panel takes beside the tabs: the sheet, the arrows and two lines, in a frame.
pub(super) const ROOM: egui::Vec2 = egui::vec2(SHEET.x + 12.0, SHEET.y + 84.0);

/// Whether the sheet shows beside the tabs.
pub(super) fn shown(d: &Dialog) -> bool {
    d.kind == PRESET_KIND || d.fields.get(THUMBNAIL).and_then(Value::as_bool) != Some(false)
}

/// Draw the panel in `ui` (its room, [`ROOM`]).
pub(super) fn show(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::NONE.fill(t.panel_darker).corner_radius(egui::CornerRadius::same(4)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.set_width(SHEET.x);
        sheet(app, ui, d, pv);
    });
}

/// The sheet, ◀ n of N ▶ and what the sheet is.
fn sheet(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>) {
    let t = Tokens::get(ui.ctx());
    // Dragged, not a stop of Tab: the keyboard moves the art in Print Preview.
    let (rect, resp) = ui.allocate_exact_size(SHEET, egui::Sense::DRAG);
    ui.painter().rect_filled(rect, 3.0, t.pasteboard);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tl!("The sheet as it prints")));
    let Some((index, count, sheet)) = pv.as_ref().ok().and_then(|v| current_sheet(d, v)) else {
        let text = match pv {
            _ if app.session.active().is_none() => tl!("Open a document to preview its pages"),
            Ok(_) => tl!("Nothing to print"),
            Err(_) => tl!("Can't print these settings: see Issues"),
        };
        let font = egui::FontId::proportional(11.0);
        let galley = ui.painter().layout(text.into(), font, t.text_dim, rect.width() - 16.0);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, t.text_dim);
        return;
    };
    let size = egui::vec2(sheet["width"].as_f64().unwrap_or(0.0) as f32, sheet["height"].as_f64().unwrap_or(0.0) as f32);
    let fit = ((rect.width() - 16.0) / size.x).min((rect.height() - 16.0) / size.y);
    if !(fit.is_finite() && fit > 0.0) {
        return;
    }
    let page = egui::Rect::from_center_size(rect.center(), size * fit);
    // Dragging moves the art (and its trim box) on the paper; the placement changes on release.
    let tiling = choice::<PrintScaling>(d, "scaling").is_some_and(PrintScaling::tiles);
    let movable = !tiling && draggable(sheet);
    let drag_id = egui::Id::unique("print-preview-drag");
    let mut offset = ui.ctx().data(|m| m.get_temp::<egui::Vec2>(drag_id)).unwrap_or_default();
    if movable && resp.dragged() {
        offset += resp.drag_delta();
        ui.ctx().data_mut(|m| m.insert_temp(drag_id, offset));
    }
    print_preview::paint_sheet(app, ui, d, sheet, page, fit, offset);
    if resp.drag_stopped() && offset != egui::Vec2::ZERO {
        move_placement(d, sheet, (f64::from(offset.x / fit), f64::from(offset.y / fit)));
    }
    if !resp.dragged() {
        ui.ctx().data_mut(|m| m.remove::<egui::Vec2>(drag_id));
    }
    let resp = if movable { resp.on_hover_cursor(egui::CursorIcon::Grab) } else { resp };
    resp.on_hover_text(if movable { tl!("Drag the art to move it on the paper") } else { tl!("The page as it prints") });
    // ◀ n of N ▶, then what the sheet is.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if widgets::icon_button_enabled(ui, "chevron-left", tl!("Previous page"), false, index > 0, 20.0).clicked() {
            d.fields.insert("__sheet".into(), json!(index - 1));
        }
        let text = crate::i18n::fmt(tl!("{page} of {count}"), &[("page", &(index + 1).to_string()), ("count", &count.to_string())]);
        ui.add_sized([SHEET.x - 44.0, 20.0], egui::Label::new(egui::RichText::new(text).size(11.5).color(t.text)));
        if widgets::icon_button_enabled(ui, "chevron-right", tl!("Next page"), false, index + 1 < count, 20.0).clicked() {
            d.fields.insert("__sheet".into(), json!(index + 1));
        }
    });
    let mut what = vec![];
    match sheet["artboard"].as_u64() {
        Some(a) => what.push(crate::i18n::fmt(tl!("Artboard {number}"), &[("number", &(a + 1).to_string())])),
        None if draggable(sheet) => what.push(tl!("All the art").into()),
        // An imposed sheet: its slots.
        None => {
            let slots = sheet["cells"].as_array().map_or(0, Vec::len);
            what.push(crate::i18n::tn(slots as u64, "{n} slot", "{n} slots"));
        }
    }
    if let Some(tile) = sheet["tile"].as_u64() {
        what.push(crate::i18n::fmt(tl!("tile {number}"), &[("number", &tile.to_string())]));
    }
    if let Some(ink) = sheet["ink"].as_str() {
        what.push(ink.to_string());
    }
    let unit = app.session.general_unit();
    let scale = sheet["scale"].as_array().map(|s| s.iter().filter_map(Value::as_f64).collect::<Vec<_>>()).unwrap_or_default();
    let scale = match scale.as_slice() {
        [w, h] if (w - h).abs() < 1e-6 => format!(" · {}%", round2(*w)),
        [w, h] => format!(" · {}% × {}%", round2(*w), round2(*h)),
        _ => String::new(),
    };
    let paper = format!("{} × {}", unit.number(f64::from(size.x)), unit.format(f64::from(size.y)));
    for line in [what.join(" · "), format!("{paper}{scale}")] {
        ui.label(egui::RichText::new(line).size(11.0).color(t.text_dim));
    }
}
