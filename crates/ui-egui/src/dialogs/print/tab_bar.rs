//! The Print dialog's row of tabs ([`super::TABS`]), on top of the dialog as CorelDRAW has them.
//!
//! A click chooses a tab (`__section`) and focuses it. Only the chosen tab is a stop of Tab; while it has the
//! focus ← and → choose the tab beside it (past either end to the other), Home and End the first
//! and the last, and the focus goes with them; Tab goes on into the tab's content. Screen readers
//! hear each tab as "Tab Layout, 4 of 6", and the chosen one as "…, selected". The Issues tab
//! counts the problems on its label ("⚠ 2 problems", or "No problems"); screen readers hear it
//! as "Tab Issues: 2 problems, 6 of 6" or "Tab Issues: no problems, 6 of 6".

use serde_json::json;

use super::TABS;
use crate::state::Dialog;
use crate::theme::{self, Tokens};

/// The height of a tab.
const HEIGHT: f32 = 28.0;

/// Draw the tabs with `current` chosen and `issues` problems counted on Issues; a click or a key
/// on the chosen tab chooses another.
pub(super) fn show(ui: &mut egui::Ui, d: &mut Dialog, current: &str, issues: usize) {
    let t = Tokens::get(ui.ctx());
    let at = TABS.iter().position(|s| *s == current).unwrap_or(0);
    // The line under the tabs, drawn first so the chosen tab covers it.
    let line = ui.painter().add(egui::Shape::Noop);
    let mut chosen = None;
    let mut keyed = false;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_space(4.0);
        for (i, tab) in TABS.iter().enumerate() {
            let resp = tab_button(ui, i, tab, i == at, issues);
            if resp.clicked() {
                // The click takes the keyboard along: the arrows work from the tab.
                chosen = Some(i);
                keyed = true;
            }
            if i == at && resp.has_focus() {
                // The arrows choose tabs here; they don't move the focus about the dialog.
                let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
                ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
                if let Some(to) = key_choice(ui.ctx(), at) {
                    chosen = Some(to);
                    keyed = true;
                }
            }
        }
    });
    let r = row.response.rect;
    ui.painter().set(line, egui::Shape::hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, t.border)));
    if let Some(i) = chosen.filter(|i| *i != at)
        && let Some(tab) = TABS.get(i)
    {
        d.fields.insert("__section".into(), json!(tab));
        if keyed {
            ui.memory_mut(|m| m.request_focus(id_of(i)));
        }
    }
}

/// The id of tab `i`, the same every frame, so the focus can follow the keys to it.
fn id_of(i: usize) -> egui::Id {
    egui::Id::unique(("print-tab", i))
}

/// The tab the keys pressed choose from tab `at`: ← and → the one beside it (around the ends),
/// Home and End the first and the last.
fn key_choice(ctx: &egui::Context, at: usize) -> Option<usize> {
    let n = TABS.len();
    let key = |k: egui::Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if key(egui::Key::ArrowRight) {
        Some((at + 1) % n)
    } else if key(egui::Key::ArrowLeft) {
        Some((at + n - 1) % n)
    } else if key(egui::Key::Home) {
        Some(0)
    } else if key(egui::Key::End) {
        Some(n - 1)
    } else {
        None
    }
}

/// What tab `tab` says: its name, or on Issues the count of problems; and whether the alert sign
/// leads it.
fn label(tab: &str, issues: usize) -> (String, bool) {
    match (tab, issues) {
        ("Issues", 0) => (tl!("No problems").to_string(), false),
        ("Issues", n) => (crate::i18n::tn(n as u64, "{n} problem", "{n} problems"), true),
        _ => (tl!(tab).to_string(), false),
    }
}

/// What screen readers call tab `tab`: its name, and on Issues that it is Issues with the count
/// (its label alone, "No problems", would hide which tab it is).
fn spoken(tab: &str, issues: usize) -> String {
    match (tab, issues) {
        ("Issues", 0) => tl!("Issues: no problems").to_string(),
        ("Issues", n) => crate::i18n::tn(n as u64, "Issues: {n} problem", "Issues: {n} problems"),
        _ => tl!(tab).to_string(),
    }
}

/// Tab `i` (`tab`), chosen or not: a box open at the bottom with the accent along its top when
/// chosen, the hover colour when the pointer is on it.
fn tab_button(ui: &mut egui::Ui, i: usize, tab: &str, selected: bool, issues: usize) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (text, alert) = label(tab, issues);
    let font = if selected { theme::semibold(12.5) } else { egui::FontId::proportional(12.5) };
    let color = if selected { t.text_strong } else { t.text };
    let galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), color);
    let sign = alert.then(|| ui.painter().layout_no_wrap("⚠".into(), font, t.warning));
    let sign_width = sign.as_ref().map_or(0.0, |s| s.size().x + 4.0);
    let (_, rect) = ui.allocate_space(egui::vec2(galley.size().x + sign_width + 24.0, HEIGHT));
    // Only the chosen tab takes the focus by Tab; the others answer the pointer.
    let sense = if selected { egui::Sense::click() } else { egui::Sense::CLICK };
    let resp = ui.interact(rect, id_of(i), sense);
    let painter = ui.painter();
    let corners = egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
    if selected {
        painter.rect_filled(rect, corners, t.panel);
        let edge = egui::Stroke::new(1.0, t.border);
        painter.line_segment([rect.left_bottom(), rect.left_top()], edge);
        painter.line_segment([rect.right_top(), rect.right_bottom()], edge);
        painter.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 2.0)), corners, t.accent);
    } else if resp.hovered() {
        painter.rect_filled(rect, corners, t.hover);
    }
    let mut x = rect.left() + 12.0;
    let y = rect.center().y;
    if let Some(sign) = sign {
        let width = sign.size().x;
        painter.galley(egui::pos2(x, y - sign.size().y / 2.0), sign, t.warning);
        x += width + 4.0;
    }
    let height = galley.size().y;
    painter.galley(egui::pos2(x, y - height / 2.0), galley, color);
    if resp.has_focus() {
        painter.rect_stroke(rect.shrink(2.0), 3.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Inside);
    }
    let (n, count) = ((i + 1).to_string(), TABS.len().to_string());
    let spoken = spoken(tab, issues);
    let place = [("name", spoken.as_str()), ("n", n.as_str()), ("count", count.as_str())];
    let name = if selected {
        crate::i18n::fmt(tl!("Tab {name}, {n} of {count}, selected"), &place)
    } else {
        crate::i18n::fmt(tl!("Tab {name}, {n} of {count}"), &place)
    };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, &name));
    resp
}
