//! The summary line printed above the Print button (Print Preview; the Print dialog too, PRINT.3):
//! how many sheets of which paper go to which printer, what each sheet holds and whether it has cut
//! marks. Everything it counts comes from `print.preview`. A ✓ leads it, or the alert icon when
//! there is a problem (a slot asks for a page that doesn't exist, or the settings can't print).

use std::collections::BTreeMap;

use serde_json::Value;
use vectorcraft_pdf::{ImpositionFill, Media};

use crate::i18n;
use crate::theme::Tokens;

/// The line for `preview` (`print.preview`'s result) printed on `printer` (its name as shown),
/// `copies` times: its text, and whether there is a problem. The sheets are the preview's times
/// the copies.
pub(crate) fn line(preview: &Value, printer: &str, copies: u32) -> (String, bool) {
    let set = &preview["settings"];
    let sheets = preview["sheets"].as_array().map_or(0, Vec::len) as u64 * u64::from(copies.max(1));
    let paper = serde_json::from_value::<Media>(set["media"].clone()).map(|m| tl!(m.label())).unwrap_or_default();
    let count = i18n::fmt(&i18n::trn(i18n::current(), sheets, "{n} sheet {paper}", "{n} sheets {paper}"), &[("paper", paper)]);
    let imposition = preview.get("imposition").filter(|i| i.is_object());
    let holds = match imposition {
        None => tl!("1 per sheet").to_string(),
        Some(i) => holds(preview, i, &set["imposition"]),
    };
    let cut = match imposition {
        Some(_) => set["imposition"]["cutMarks"].as_bool().unwrap_or(true),
        None => set["marks"]["trim"].as_bool().unwrap_or(false),
    };
    let marks = i18n::fmt(tl!("cut marks: {answer}"), &[("answer", if cut { tl!("yes") } else { tl!("no") })]);
    let problem = imposition.is_some_and(|i| i["missing"].as_array().is_some_and(|m| !m.is_empty()));
    (format!("{count} · {printer} · {holds} · {marks}"), problem)
}

/// What each sheet of an imposed job holds: its slots of one page each (one sheet per page), the
/// count of each page (chosen per slot) or the pages in order.
fn holds(preview: &Value, imposition: &Value, set: &Value) -> String {
    let n = |k: &str| imposition[k].as_u64().unwrap_or(0);
    let fill = serde_json::from_value::<ImpositionFill>(set["fill"].clone()).unwrap_or_default();
    let pages =
        |sheet: &Value| -> Vec<u64> { sheet["cells"].as_array().map(|c| c.iter().filter_map(|c| c["page"].as_u64()).collect()).unwrap_or_default() };
    match fill {
        ImpositionFill::PerPage => i18n::fmt(tl!("{n} per sheet, one sheet for each page"), &[("n", &(n("columns") * n("rows")).to_string())]),
        ImpositionFill::Custom => {
            let mut counts: BTreeMap<u64, u64> = BTreeMap::new();
            for p in pages(&preview["sheets"][0]) {
                *counts.entry(p).or_default() += 1;
            }
            let mut parts: Vec<String> = counts
                .iter()
                .map(|(page, count)| i18n::fmt(tl!("p.{page} ×{count}"), &[("page", &page.to_string()), ("count", &count.to_string())]))
                .collect();
            let missing = imposition["missing"].as_array().map_or(0, Vec::len);
            if missing > 0 {
                parts.push(i18n::fmt(tl!("empty slots: {n}"), &[("n", &missing.to_string())]));
            }
            parts.join(", ")
        }
        ImpositionFill::Sequence => {
            let all: Vec<u64> = preview["sheets"].as_array().into_iter().flatten().flat_map(pages).collect();
            let (first, last) = (all.iter().min().copied().unwrap_or(0), all.iter().max().copied().unwrap_or(0));
            i18n::fmt(tl!("pages {first}–{last} in sequence"), &[("first", &first.to_string()), ("last", &last.to_string())])
        }
    }
}

/// Draw the line (`problem`: in the warning colour, led by the alert icon instead of the ✓), as a
/// label screen readers announce when it changes.
pub(crate) fn show(ui: &mut egui::Ui, text: &str, problem: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let color = if problem { t.warning } else { t.text };
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            if problem {
                paint_alert(ui.painter(), rect, t.warning);
            } else {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "✓", egui::FontId::proportional(13.0), t.accent);
            }
            ui.add(egui::Label::new(egui::RichText::new(text).color(color).size(12.5)).selectable(false))
        })
        .inner;
    let id = r.id;
    // Read out again whenever it changes, a problem first of all.
    let live = if problem { egui::accesskit::Live::Assertive } else { egui::accesskit::Live::Polite };
    ui.ctx().accesskit_node_builder(id, |n| n.set_live(live));
    r
}

/// The alert icon, drawn in code: a triangle in `color` with a "!" cut out of it.
pub(crate) fn paint_alert(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let cut = Tokens::get(painter.ctx()).panel;
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let (top, left, right) = (c + egui::vec2(0.0, -s * 0.46), c + egui::vec2(-s * 0.5, s * 0.42), c + egui::vec2(s * 0.5, s * 0.42));
    painter.add(egui::Shape::convex_polygon(vec![top, right, left], color, egui::Stroke::NONE));
    let bar = egui::Stroke::new((s * 0.12).max(1.0), cut);
    painter.line_segment([c + egui::vec2(0.0, -s * 0.18), c + egui::vec2(0.0, s * 0.12)], bar);
    painter.circle_filled(c + egui::vec2(0.0, s * 0.27), (s * 0.07).max(0.8), cut);
}
