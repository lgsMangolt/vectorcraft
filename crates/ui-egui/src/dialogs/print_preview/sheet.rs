//! The sheet in the Print Preview window: the white paper with its imageable area dashed, the art
//! of each slot as it prints, the cut marks, and with the Imposition tool each slot's page number
//! and name. A slot that asks for a page that doesn't exist has an error border, icon and text.
//! Everything is placed as `print.preview` lays it out.
//!
//! With the fill "Choose per slot" the slots can be picked ([`super::slots`]): a click, Shift-click
//! and Ctrl-click on a slot, a box dragged over the sheet, and the headers C1… (above the columns)
//! and L1… (left of the rows). Each slot and header is a control the keyboard reaches with Tab; a
//! slot keeps the arrow keys while it has the focus, for the slots' own walk.
//!
//! The art is one texture per artboard, shared by every slot that prints it (a 2 × 5 grid of page 1
//! renders page 1 once), and kept until the document, the layers or the size changes. Only the
//! sheet shown is drawn.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use vectorcraft_geom::Rect as DRect;
use vectorcraft_pdf::PrintLayers;

use super::super::print::rect_of;
use super::super::save_pdf::{choice, get};
use super::slots::{self, Line};
use super::{SELECTED, TOOL, ZOOM};
use crate::state::Dialog;
use crate::theme::{self, Tokens};
use crate::{VectorcraftApp, i18n, widgets};

/// The name of the art textures.
pub(in crate::dialogs) const ART: &str = "print-preview-sheet-art";

/// Where the sheet was last drawn (an `egui::Rect` in the context's temp data, by `Id::unique`).
pub(in crate::dialogs) const PAGE: &str = "print-preview-sheet-page";

/// The id of slot `number` (1-based).
pub(in crate::dialogs) fn slot_id(number: u64) -> egui::Id {
    egui::Id::unique(("print-preview-slot", number))
}

/// Room around the sheet (points).
const PAD: f32 = 24.0;
/// The longest side of an art texture (pixels).
const MAX_PX: f64 = 2048.0;
/// Art textures are sized in steps of this many pixels, so a small change of size reuses them.
const PX_STEP: f64 = 128.0;
/// At most this many art textures are made in one frame; the rest come in the next frames (a
/// light placeholder until then), so a sheet of 200 pages doesn't hold the app up.
pub(in crate::dialogs) const NEW_PER_FRAME: usize = 8;
/// Slots smaller than this (points, the shorter side) show their number and name without the white
/// outline, and no name.
const SMALL_SLOT: f32 = 48.0;

/// One piece of art on the sheet: the artboard it prints (its 1-based page; 0 for all the art),
/// the part of the document (document space) and where it goes (document space → the page, pt).
struct Draw {
    page: u64,
    area: DRect,
    transform: [f64; 6],
}

/// The art textures shown, by page: the stamp they were made for, the region they hold and the
/// texture.
#[derive(Clone, Default)]
struct Cache(HashMap<u64, (egui::Id, DRect, egui::TextureHandle)>);

/// Draw sheet `sheet` (one of `print.preview`'s `sheets`) at the zoom `__zoom` asks for, filling
/// `ui`'s room; the mouse wheel over it steps the zoom, and the Zoom tool zooms in with a click
/// (out with a secondary click).
pub(super) fn show(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, sheet: &Value) {
    let t = Tokens::get(ui.ctx());
    let view = ui.available_rect_before_wrap();
    ui.painter().rect_filled(view, 0.0, t.pasteboard);
    let size = egui::vec2(sheet["width"].as_f64().unwrap_or(0.0) as f32, sheet["height"].as_f64().unwrap_or(0.0) as f32);
    let bar = ui.spacing().scroll.bar_width;
    // Points per pt at each zoom level, in this room.
    let whole = ((view.width() - 2.0 * PAD) / size.x).min((view.height() - 2.0 * PAD) / size.y);
    let scale_of = |zoom: &str| match zoom {
        "width" => (view.width() - 2.0 * PAD - bar) / size.x,
        "page" => whole,
        // A percentage, whatever the list has: 10% to 800%.
        percent => percent.parse::<f32>().ok().filter(|p| p.is_finite()).map_or(whole, |p| p.clamp(super::MIN_ZOOM, super::MAX_ZOOM) / 100.0),
    };
    if !(scale_of(&d.str(ZOOM)).is_finite() && scale_of(&d.str(ZOOM)) > 0.0) {
        return;
    }
    if ui.rect_contains_pointer(view) {
        let steps = wheel_steps(ui.ctx());
        if steps != 0 {
            super::step_zoom(d, steps, scale_of);
        }
    }
    let fit = scale_of(&d.str(ZOOM));
    let zoom_tool = d.str(TOOL) == "zoom";
    let wheel_off = egui::scroll_area::ScrollSource { mouse_wheel: false, ..Default::default() };
    egui::ScrollArea::both().id_salt("print-preview-sheet").auto_shrink([false, false]).scroll_source(wheel_off).show(ui, |ui| {
        let room = ui.available_size();
        let content = egui::vec2((size.x * fit + 2.0 * PAD).max(room.x), (size.y * fit + 2.0 * PAD).max(room.y));
        // Not focusable: Tab goes through the slots. Picking slots, a drag on it draws a box.
        let picking = slots::picking(d);
        let sense = if picking { egui::Sense::CLICK | egui::Sense::DRAG } else { egui::Sense::CLICK };
        let (area, resp) = ui.allocate_exact_size(content, sense);
        let page = egui::Rect::from_center_size(area.center(), size * fit);
        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(PAGE), page));
        let hit = draw(app, ui, d, sheet, page, fit, &resp, picking);
        if zoom_tool {
            let (zoom_in, zoom_out) = (resp.clicked() || hit.0, resp.secondary_clicked() || hit.1);
            if zoom_in != zoom_out {
                super::step_zoom(d, if zoom_in { 1 } else { -1 }, scale_of);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
            }
        }
    });
}

/// The zoom steps the mouse wheel turned this frame (up: in), a notch each.
fn wheel_steps(ctx: &egui::Context) -> i32 {
    let key = egui::Id::unique("print-preview-wheel");
    let turned: f32 = ctx.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y / 50.0,
                egui::Event::MouseWheel { delta, .. } => delta.y,
                _ => 0.0,
            })
            .sum()
    });
    if turned == 0.0 {
        return 0;
    }
    let total = ctx.data(|m| m.get_temp::<f32>(key)).unwrap_or(0.0) + turned;
    let steps = total.trunc().clamp(-5.0, 5.0);
    ctx.data_mut(|m| m.insert_temp(key, total - total.trunc()));
    steps as i32
}

/// Draw the paper of `sheet` at `page` (`fit` points per pt) and what it prints, and the slots →
/// whether a slot was clicked, and whether one was clicked with the secondary button.
#[allow(clippy::too_many_arguments)]
fn draw(
    app: &mut VectorcraftApp,
    ui: &mut egui::Ui,
    d: &mut Dialog,
    sheet: &Value,
    page: egui::Rect,
    fit: f32,
    background: &egui::Response,
    picking: bool,
) -> (bool, bool) {
    paint(app, ui, d, sheet, page, fit, egui::Vec2::ZERO);
    let to_screen = |x: f64, y: f64| page.min + egui::vec2(x as f32, y as f32) * fit;
    let cells = sheet["cells"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut clicked = (false, false);
    // Where each slot is on the screen, with its 0-based index.
    let mut at: Vec<(usize, egui::Rect)> = vec![];
    // The art's body and handles (Selection tool, no imposition or tiling).
    super::place_bar::grips(app, ui, d, sheet, page, fit);
    if picking {
        headers(ui, d, cells, page, &to_screen);
    }
    let mut drag = Drag::default();
    for cell in cells {
        let c = slot(ui, d, cell, &to_screen, picking);
        clicked = (clicked.0 || c.clicked, clicked.1 || c.secondary);
        drag = drag.or(c.drag);
        if let (Some(number), Some(trim)) = (cell["slot"].as_u64(), rect_of(&cell["trim"])) {
            let r = egui::Rect::from_min_max(to_screen(trim.x0, trim.y0), to_screen(trim.x1, trim.y1));
            at.push((usize::try_from(number).unwrap_or(0).saturating_sub(1), r));
        }
    }
    if picking {
        drag = drag.or(Drag { dragging: background.dragged(), stopped: background.drag_stopped() });
        let mods = ui.input(|i| i.modifiers);
        if background.clicked() && !(mods.shift || mods.command || mods.ctrl) {
            slots::pick(d, vec![], mods);
        }
        selection_box(ui, d, &at, drag, mods);
    }
    clicked
}

/// Paint the paper of `sheet` at `page` (`fit` points per pt) and everything it prints, as
/// `print.preview` lays it out: the art of every slot (or the page's one piece), the imageable area
/// dashed, the trim without imposition and the cut marks. The art and its trim are drawn moved by
/// `offset` (the Print dialog's thumbnail while its art is dragged; zero here). Print Preview's sheet
/// and the Print dialog's thumbnail both draw with this, so they show the same as what prints.
pub(in crate::dialogs) fn paint(app: &mut VectorcraftApp, ui: &egui::Ui, d: &Dialog, sheet: &Value, page: egui::Rect, fit: f32, offset: egui::Vec2) {
    let t = Tokens::get(ui.ctx());
    let painter = ui.painter().clone();
    painter.rect_filled(page.translate(egui::vec2(2.0, 2.0)), 0.0, egui::Color32::from_black_alpha(60));
    // The paper, as it prints.
    painter.rect_filled(page, 0.0, egui::Color32::WHITE);
    let clip = painter.with_clip_rect(page);
    let to_screen = |x: f64, y: f64| page.min + egui::vec2(x as f32, y as f32) * fit;
    let draws = draws_of(sheet);
    let layers = choice::<PrintLayers>(d, "printLayers").unwrap_or(PrintLayers::VisiblePrintable);
    let (textures, pending) = textures(app, ui.ctx(), &draws, layers, fit);
    for dr in &draws {
        let [a, b, c, dd, e, f] = dr.transform;
        let at = |x: f64, y: f64| to_screen(a * x + c * y + e, b * x + dd * y + f) + offset;
        let r = dr.area;
        let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
        // A light placeholder while the art's texture is still to come.
        let (mut mesh, color, uv): (_, _, Box<dyn Fn(f64, f64) -> egui::Pos2>) = match textures.get(&dr.page) {
            Some((region, tex)) => (
                egui::Mesh::with_texture(tex.id()),
                egui::Color32::WHITE,
                Box::new(move |x, y| egui::pos2(((x - region.x0) / region.width()) as f32, ((y - region.y0) / region.height()) as f32)),
            ),
            None if pending.contains(&dr.page) => (egui::Mesh::default(), egui::Color32::from_gray(232), Box::new(|_, _| egui::epaint::WHITE_UV)),
            None => continue,
        };
        for (x, y) in corners {
            mesh.vertices.push(egui::epaint::Vertex { pos: at(x, y), uv: uv(x, y), color });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        clip.add(mesh);
    }
    // The imageable area inside the device's margin.
    let margin = get(d, "margin").as_f64().unwrap_or(0.0) as f32 * fit;
    if margin > 0.5 {
        let r = page.shrink(margin);
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        clip.extend(egui::Shape::dashed_line(&corners, egui::Stroke::new(1.0, t.text_dim), 3.0, 2.0));
    }
    let cells = sheet["cells"].as_array().map(Vec::as_slice).unwrap_or_default();
    if cells.is_empty()
        && let Some(trim) = rect_of(&sheet["trim"])
    {
        let r = egui::Rect::from_min_max(to_screen(trim.x0, trim.y0), to_screen(trim.x1, trim.y1)).translate(offset);
        clip.rect_stroke(r, 0.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Middle);
    }
    // The cut marks as they print (in Registration: black on the paper); the Cut Marks tool shows
    // them in the accent colour.
    let mark = if d.str(TOOL) == "marks" { egui::Stroke::new(1.5, t.accent) } else { egui::Stroke::new(1.0, egui::Color32::BLACK) };
    for m in sheet["marks"].as_array().into_iter().flatten() {
        let n = |i: usize| m.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        clip.line_segment([to_screen(n(0), n(1)), to_screen(n(2), n(3))], mark);
    }
}

/// What a slot or the sheet's background did with the pointer this frame.
#[derive(Clone, Copy, Default)]
struct Drag {
    dragging: bool,
    stopped: bool,
}

impl Drag {
    fn or(self, o: Self) -> Self {
        Self { dragging: self.dragging || o.dragging, stopped: self.stopped || o.stopped }
    }
}

/// The box a drag draws over the sheet: drawn as it grows, and on release it picks the slots it
/// touched at its last frame (added to those picked with Shift or Ctrl held).
fn selection_box(ui: &egui::Ui, d: &mut Dialog, at: &[(usize, egui::Rect)], drag: Drag, mods: egui::Modifiers) {
    let key = egui::Id::unique("print-preview-slot-box");
    if drag.dragging {
        let (from, to) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos().or(i.pointer.latest_pos())));
        if let (Some(from), Some(to)) = (from, to) {
            let rect = egui::Rect::from_two_pos(from, to);
            ui.ctx().data_mut(|m| m.insert_temp(key, rect));
            let t = Tokens::get(ui.ctx());
            ui.painter().rect(rect, 0.0, t.accent.gamma_multiply(0.15), egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
        }
    } else if drag.stopped
        && let Some(rect) = ui.ctx().data(|m| m.get_temp::<egui::Rect>(key))
    {
        ui.ctx().data_mut(|m| m.remove::<egui::Rect>(key));
        slots::pick(d, at.iter().filter(|(_, r)| r.intersects(rect)).map(|(i, _)| *i).collect(), mods);
    }
}

/// The headers of the grid, C1… above the columns and L1… left of the rows, over the pasteboard
/// around the paper: each picks its whole column or row.
fn headers(ui: &mut egui::Ui, d: &mut Dialog, cells: &[Value], page: egui::Rect, to_screen: &dyn Fn(f64, f64) -> egui::Pos2) {
    let t = Tokens::get(ui.ctx());
    let columns = slots::columns(d);
    let picked = slots::selection(d);
    let screen = |cell: &Value| {
        let trim = rect_of(&cell["trim"])?;
        Some(egui::Rect::from_min_max(to_screen(trim.x0, trim.y0), to_screen(trim.x1, trim.y1)))
    };
    for cell in cells {
        let Some(slot) = cell["slot"].as_u64().and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1)) else { continue };
        let Some(r) = screen(cell) else { continue };
        let first_row = slot < columns;
        let first_column = slot % columns == 0;
        if first_row {
            let rect = egui::Rect::from_min_max(egui::pos2(r.left(), page.top() - 22.0), egui::pos2(r.right(), page.top() - 2.0));
            header(ui, &t, rect, Line::Column(slot), &picked, columns, d);
        }
        if first_column {
            let rect = egui::Rect::from_min_max(egui::pos2(page.left() - 24.0, r.top()), egui::pos2(page.left() - 2.0, r.bottom()));
            header(ui, &t, rect, Line::Row(slot / columns), &picked, columns, d);
        }
    }
}

/// One header: its name "C2" or "L3" (also what screen readers say), lit when its whole line is
/// picked.
fn header(ui: &mut egui::Ui, t: &Tokens, rect: egui::Rect, line: Line, picked: &[usize], columns: usize, d: &mut Dialog) {
    let (text, id, whole): (String, _, Vec<usize>) = match line {
        Line::Column(c) => (
            format!("C{}", c + 1),
            egui::Id::unique(("print-preview-header", "column", c)),
            (0..slots::count(d)).filter(|i| i % columns == c).collect(),
        ),
        Line::Row(r) => {
            (format!("L{}", r + 1), egui::Id::unique(("print-preview-header", "row", r)), (0..slots::count(d)).filter(|i| i / columns == r).collect())
        }
    };
    let on = !whole.is_empty() && whole.iter().all(|i| picked.contains(i));
    let resp = ui.interact(rect, id, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &text));
    let hint = match line {
        Line::Column(c) => i18n::fmt(tl!("Pick column {n}"), &[("n", &(c + 1).to_string())]),
        Line::Row(r) => i18n::fmt(tl!("Pick row {n}"), &[("n", &(r + 1).to_string())]),
    };
    let resp = resp.on_hover_text(hint);
    let bg = if on {
        t.tool_active
    } else if resp.hovered() {
        t.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, bg);
    // Narrow columns of a big grid keep the control and lose the text.
    if rect.width() >= 14.0 {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, &text, theme::semibold(10.0), if on { t.text_strong } else { t.text_dim });
    }
    if resp.has_focus() {
        painter.rect_stroke(rect.expand(1.0), 3.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Outside);
    }
    if resp.clicked() {
        let mods = ui.input(|i| i.modifiers);
        slots::line(d, line, mods);
        resp.request_focus();
    }
}

/// The art of `sheet`: each slot that prints a page, or the page's one piece without imposition.
fn draws_of(sheet: &Value) -> Vec<Draw> {
    let coeffs = |v: &Value| -> Option<[f64; 6]> {
        let a = v.as_array()?;
        let n = |i: usize| a.get(i).and_then(Value::as_f64);
        Some([n(0)?, n(1)?, n(2)?, n(3)?, n(4)?, n(5)?])
    };
    match sheet["cells"].as_array().filter(|c| !c.is_empty()) {
        Some(cells) => cells
            .iter()
            .filter_map(|c| Some(Draw { page: c["page"].as_u64()?, area: rect_of(&c["area"])?, transform: coeffs(&c["transform"])? }))
            .collect(),
        None => {
            let page = sheet["artboard"].as_u64().map_or(0, |a| a + 1);
            rect_of(&sheet["area"]).zip(coeffs(&sheet["transform"])).map(|(area, transform)| Draw { page, area, transform }).into_iter().collect()
        }
    }
}

/// The art textures `draws` need, by page: one per artboard, over every part of it a slot prints,
/// as sharp as its largest slot shows it. Kept from frame to frame until the document, the layers
/// or the size change; those no longer shown are let go. At most [`NEW_PER_FRAME`] are made in a
/// frame: until the rest come, an out-of-date texture of the page stands in, else nothing (the
/// pages returned as pending), and another frame is asked for.
fn textures(
    app: &mut VectorcraftApp,
    ctx: &egui::Context,
    draws: &[Draw],
    layers: PrintLayers,
    fit: f32,
) -> (HashMap<u64, (DRect, egui::TextureHandle)>, Vec<u64>) {
    let key = egui::Id::unique(ART);
    let Some(st) = app.session.active() else {
        ctx.data_mut(|m| m.remove::<Cache>(key));
        return (HashMap::new(), vec![]);
    };
    let (uid, revision) = (st.uid, st.revision);
    let ppp = f64::from(ctx.pixels_per_point());
    // Per page: the region the slots print, and the pixels per point the sharpest one needs.
    let mut groups: BTreeMap<u64, (DRect, f64)> = BTreeMap::new();
    for dr in draws {
        let [a, b, c, d, ..] = dr.transform;
        let scale = (a * d - b * c).abs().sqrt() * f64::from(fit) * ppp;
        let g = groups.entry(dr.page).or_insert((dr.area, 0.0));
        g.0 = g.0.union(dr.area);
        g.1 = g.1.max(scale);
    }
    let old: Cache = ctx.data(|m| m.get_temp(key)).unwrap_or_default();
    let mut new = Cache::default();
    let mut doc: Option<vectorcraft_doc::Document> = None;
    let (mut made, mut deferred, mut pending) = (0, false, vec![]);
    for (page, (region, scale)) in groups {
        if !(region.width() > 0.0 && region.height() > 0.0 && scale.is_finite()) {
            continue;
        }
        let px = ((scale * region.width().max(region.height()) / PX_STEP).ceil() * PX_STEP).clamp(PX_STEP, MAX_PX);
        let bits = [region.x0, region.y0, region.x1, region.y1].map(f64::to_bits);
        let stamp = egui::Id::unique((uid, revision, layers, bits, px as u32));
        let tex = match old.0.get(&page) {
            Some((s, _, tex)) if *s == stamp => tex.clone(),
            stale if made >= NEW_PER_FRAME => {
                // Next frame; meanwhile the out-of-date one (kept as out of date), if any.
                deferred = true;
                match stale {
                    Some(entry) => {
                        new.0.insert(page, entry.clone());
                    }
                    None => pending.push(page),
                }
                continue;
            }
            _ => {
                if doc.is_none() {
                    doc = printed(app, layers);
                }
                let Some(doc) = doc.as_ref() else { continue };
                made += 1;
                widgets::region_texture(ctx, &mut app.canvas.renderer, ART, doc, region, px)
            }
        };
        new.0.insert(page, (stamp, region, tex));
    }
    if deferred {
        ctx.request_repaint();
    }
    let shown = new.0.iter().map(|(p, (_, r, tex))| (*p, (*r, tex.clone()))).collect();
    ctx.data_mut(|m| m.insert_temp(key, new));
    (shown, pending)
}

/// The active document as it prints for the preview: the artboards' background colours behind the
/// art, only the layers that print.
fn printed(app: &VectorcraftApp, layers: PrintLayers) -> Option<vectorcraft_doc::Document> {
    let st = app.session.active()?;
    let mut doc = st.doc.with_artboard_fills(0..st.doc.artboards.len()).unwrap_or_else(|| (*st.doc).clone());
    vectorcraft_pdf::keep_layers(&mut doc.layers, layers);
    Some(doc)
}

/// What a slot did this frame.
struct SlotOut {
    clicked: bool,
    secondary: bool,
    drag: Drag,
}

/// Slot `cell` of the sheet: a control screen readers name ("Slot 2, page 9, error: page doesn't
/// exist"), with the Imposition tool its page number large over the art and its name in a corner,
/// and an error border, icon and text when it asks for a page that doesn't exist. When slots can be
/// picked (`picking`) a click picks it (Shift, Ctrl as [`slots::click`] says) and a drag from it
/// draws the sheet's box; it keeps the arrow keys while it has the focus.
fn slot(ui: &mut egui::Ui, d: &mut Dialog, cell: &Value, to_screen: &dyn Fn(f64, f64) -> egui::Pos2, picking: bool) -> SlotOut {
    let t = Tokens::get(ui.ctx());
    let none = SlotOut { clicked: false, secondary: false, drag: Drag::default() };
    let Some(trim) = rect_of(&cell["trim"]) else { return none };
    let rect = egui::Rect::from_min_max(to_screen(trim.x0, trim.y0), to_screen(trim.x1, trim.y1));
    let number = cell["slot"].as_u64().unwrap_or(0);
    let missing = cell["missing"].as_bool().unwrap_or(false);
    let page = cell["page"].as_u64().or_else(|| missing.then(|| asked_page(d, number)));
    let selected = d.fields.get(SELECTED).and_then(Value::as_array).is_some_and(|s| s.iter().any(|i| i.as_u64() == number.checked_sub(1)));
    let label = slot_label(number, page, missing, selected);
    let sense = if picking { egui::Sense::click_and_drag() } else { egui::Sense::click() };
    let resp = ui.interact(rect, slot_id(number), sense);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label));
    if picking && resp.has_focus() {
        // The arrow keys are the walk between slots, not the focus's.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
    }
    if picking && resp.clicked() {
        let mods = ui.input(|i| i.modifiers);
        if let Some(slot) = number.checked_sub(1).and_then(|n| usize::try_from(n).ok()) {
            slots::click(d, slot, mods);
        }
        resp.request_focus();
    }
    let painter = ui.painter().with_clip_rect(rect.expand(3.0));
    let impose = d.str(TOOL) == "impose";
    // Small slots (a 20 × 25 grid) skip the outlines and names: hundreds of them each frame.
    let large = rect.width().min(rect.height()) >= SMALL_SLOT;
    if missing {
        painter.rect_stroke(rect.shrink(1.0), 0.0, egui::Stroke::new(2.0, t.error), egui::StrokeKind::Inside);
        let icon = (rect.height() * 0.3).clamp(10.0, 28.0);
        let at = rect.center() - egui::vec2(0.0, icon * 0.5);
        super::super::print_summary::paint_alert(&painter, egui::Rect::from_center_size(at, egui::vec2(icon, icon)), t.error);
        if large {
            let font = egui::FontId::proportional((icon * 0.55).clamp(9.0, 14.0));
            outlined(&painter, at + egui::vec2(0.0, icon * 0.6), egui::Align2::CENTER_TOP, tl!("page doesn't exist"), font, t.error, true);
        }
    } else if impose && let Some(p) = page {
        let size = (rect.width().min(rect.height()) * 0.45).clamp(10.0, 120.0);
        outlined(&painter, rect.center(), egui::Align2::CENTER_CENTER, &p.to_string(), theme::semibold(size), t.accent, large);
    }
    if (impose || missing) && large {
        let name = crate::i18n::fmt(tl!("Slot {n}"), &[("n", &number.to_string())]);
        let font = theme::semibold((rect.height() * 0.12).clamp(8.0, 12.0));
        outlined(&painter, rect.left_top() + egui::vec2(4.0, 3.0), egui::Align2::LEFT_TOP, &name, font, t.accent, true);
    }
    if selected {
        painter.rect_stroke(rect.shrink(1.0), 0.0, egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(1.0), 2.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Outside);
    }
    SlotOut { clicked: resp.clicked(), secondary: resp.secondary_clicked(), drag: Drag { dragging: resp.dragged(), stopped: resp.drag_stopped() } }
}

/// The page slot `number` (1-based) asks for in the settings (`imposition.pages`; 1 when it has
/// none).
fn asked_page(d: &Dialog, number: u64) -> u64 {
    let i = number.saturating_sub(1) as usize;
    get(d, "imposition.pages").get(i).and_then(Value::as_u64).unwrap_or(1)
}

/// What screen readers say for a slot: "Slot 2, page 9, error: page doesn't exist, selected".
pub(in crate::dialogs) fn slot_label(number: u64, page: Option<u64>, missing: bool, selected: bool) -> String {
    let mut parts = vec![crate::i18n::fmt(tl!("Slot {n}"), &[("n", &number.to_string())])];
    match page {
        Some(p) => parts.push(crate::i18n::fmt(tl!("page {n}"), &[("n", &p.to_string())])),
        None => parts.push(tl!("empty").to_string()),
    }
    if missing {
        parts.push(tl!("error: page doesn't exist").to_string());
    }
    if selected {
        parts.push(tl!("selected").to_string());
    }
    parts.join(", ")
}

/// Text with a white outline (with `halo`), to read over any art.
#[allow(clippy::too_many_arguments)]
fn outlined(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: &str, font: egui::FontId, color: egui::Color32, halo: bool) {
    let w = (font.size / 14.0).clamp(1.0, 3.0);
    let around = [(-w, 0.0), (w, 0.0), (0.0, -w), (0.0, w), (-w, -w), (w, w), (-w, w), (w, -w)];
    for (dx, dy) in around.into_iter().filter(|_| halo) {
        painter.text(at + egui::vec2(dx, dy), align, text, font.clone(), egui::Color32::WHITE);
    }
    painter.text(at, align, text, font, color);
}
