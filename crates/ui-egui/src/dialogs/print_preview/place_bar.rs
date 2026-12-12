//! Moving and resizing the art in Print Preview when imposition is off: the Selection tool's
//! handles on the sheet and the property bar above it.
//!
//! **On the sheet.** The art has a body to drag (it moves) and eight 8-point handles: the corners
//! change the size keeping the proportion (Shift: free), the sides only the width or only the
//! height. Each is a control the keyboard reaches with Tab and named for screen readers; with the
//! focus on one the arrow keys do what dragging does, 1 mm a press (Shift: 10 mm).
//!
//! **The bar.** X, Y, Width and Height in millimetres on the paper, the proportion lock, Scale in
//! percent and a Position menu (As in the document, Center on page, Fit to page).
//!
//! **What they write.** The fields the Print dialog has: `placement.x` and `y` with the origin at
//! the top left once the art is touched by hand, `scaling: custom` with `scale.width` and `height`,
//! `placement.origin: center` to centre it and `scaling: fit` to fit it. The window lays nothing
//! out: the art's rectangle comes from `print.preview` (the engine's transform of the artboard),
//! and an edit changes the fields, asks the engine again and moves the placement by what is still
//! missing ([`print::move_placement`], the Print dialog's own), so a size change keeps the corner
//! it is anchored on whatever the bleed and marks do. A drag measures from where it began, so
//! rounding never adds up.
//!
//! With tiling on nothing drags and the bar is off, with a hint; with imposition on the art has no
//! handles (imposition ignores the placement). These edits are not on the window's Undo stack
//! (`__undo` keeps `imposition` values only), and a drag past the sheet stops at what the engine
//! takes (±14400 pt).

use serde_json::{Value, json};
use vectorcraft_doc::Unit;
use vectorcraft_pdf::{Origin, PrintScaling};

use super::super::print::{self, PLACED, move_placement, rect_of};
use super::super::save_pdf::{choice, get, set};
use super::{LOCK, SHEET, TOOL, impose_bar, ring};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};

/// The least and the most the engine takes for a scale (percent).
const MIN_SCALE_PERCENT: f64 = 1.0;
const MAX_SCALE_PERCENT: f64 = 1000.0;
/// The side of a handle (points).
pub(super) const HANDLE: f32 = 8.0;
/// Sides shorter than this on the screen (points) get no side handle: the corners are all there is.
const SIDE_MIN: f32 = 24.0;
/// One press of an arrow key moves or resizes by this much (mm); with Shift, [`BIG_STEP`].
const STEP: f64 = 1.0;
const BIG_STEP: f64 = 10.0;

/// Where the art can be edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// Not with this tool, or with imposition on: nothing to show.
    Off,
    /// Tiling places the pages: the bar is there but off, and the hint says why.
    Tiled,
    Free,
}

/// What the window does for the fields it has now.
pub(super) fn mode(d: &Dialog) -> Mode {
    if d.str(TOOL) != "select" || impose_bar::current(d).active() {
        Mode::Off
    } else if choice::<PrintScaling>(d, "scaling").is_some_and(PrintScaling::tiles) {
        Mode::Tiled
    } else {
        Mode::Free
    }
}

/// The proportion lock (on until it is turned off).
pub(super) fn locked(d: &Dialog) -> bool {
    d.fields.get(LOCK).and_then(Value::as_bool).unwrap_or(true)
}

/// The art on a sheet as the engine placed it: its box on the page (points, y down) and its scale
/// (percent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Art {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub sx: f64,
    pub sy: f64,
}

impl Art {
    fn w(&self) -> f64 {
        self.x1 - self.x0
    }

    fn h(&self) -> f64 {
        self.y1 - self.y0
    }
}

/// The sheet `__sheet` shows, clamped to the sheets there are.
fn sheet_of<'a>(d: &Dialog, pv: &'a Result<Value, String>) -> Option<&'a Value> {
    let sheets = pv.as_ref().ok()?["sheets"].as_array()?;
    sheets.get((d.f64(SHEET, 0.0).max(0.0) as usize).min(sheets.len().checked_sub(1)?))
}

/// The art of `sheet` where `print.preview` puts it: the engine's transform of the artboard's
/// rectangle, so the box is whole when part of it is off the page (the engine's own `trim` is cut
/// to the page); the engine's `trim` when the sheet isn't one artboard. `None` when the art has no
/// size or the numbers aren't finite.
pub(super) fn art_of(app: &VectorcraftApp, sheet: &Value) -> Option<Art> {
    let n = |k: &str, i: usize| sheet[k].get(i).and_then(Value::as_f64);
    let (sx, sy) = (n("scale", 0)?, n("scale", 1)?);
    let board = sheet["artboard"]
        .as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| app.session.active().and_then(|st| st.doc.artboards.get(i)).map(|a| a.rect));
    let (x0, y0, x1, y1) = match (board, [0, 1, 2, 3, 4, 5].map(|i| n("transform", i))) {
        (Some(r), [Some(a), Some(b), Some(c), Some(dd), Some(e), Some(f)]) => {
            let at = |x: f64, y: f64| (a * x + c * y + e, b * x + dd * y + f);
            let p = [at(r.x0, r.y0), at(r.x1, r.y0), at(r.x1, r.y1), at(r.x0, r.y1)];
            let (xs, ys) = (p.map(|p| p.0), p.map(|p| p.1));
            (
                xs.into_iter().fold(f64::INFINITY, f64::min),
                ys.into_iter().fold(f64::INFINITY, f64::min),
                xs.into_iter().fold(f64::NEG_INFINITY, f64::max),
                ys.into_iter().fold(f64::NEG_INFINITY, f64::max),
            )
        }
        _ => {
            let r = rect_of(&sheet["trim"])?;
            (r.x0, r.y0, r.x1, r.y1)
        }
    };
    let art = Art { x0, y0, x1, y1, sx, sy };
    let sound = [x0, y0, x1, y1, sx, sy].iter().all(|v| v.is_finite()) && art.w() > 1e-6 && art.h() > 1e-6 && sx > 0.0 && sy > 0.0;
    sound.then_some(art)
}

// ---------- the edit: fields, then what the engine says ----------

/// Which handle: the side it is on across and down (-1 left or top, 1 right or bottom, 0 the middle);
/// (0, 0) is the art itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Grip {
    pub hx: i8,
    pub hy: i8,
}

impl Grip {
    pub const BODY: Self = Self { hx: 0, hy: 0 };

    fn corner(self) -> bool {
        self.hx != 0 && self.hy != 0
    }
}

/// What an edit asks for: perhaps a new scale (percent), and the point `anchor` of the art (0 to 1
/// across and down it) to be at `at` on the page (points) when it is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Want {
    pub scale: Option<(f64, f64)>,
    pub anchor: (f64, f64),
    pub at: (f64, f64),
}

/// The new scale and anchor for dragging `grip` of `start` by `(dx, dy)` points: a corner keeps the
/// proportion unless `free`, a side changes one measure; the scale stays within what the engine
/// takes, and the art never turns inside out. `None` for the body and for art with no size.
pub(super) fn resized(start: &Art, grip: Grip, (dx, dy): (f64, f64), free: bool) -> Option<Want> {
    if grip == Grip::BODY || !(dx.is_finite() && dy.is_finite()) {
        return None;
    }
    let (w, h) = (start.w(), start.h());
    let nw = if grip.hx == 0 { w } else { w + f64::from(grip.hx) * dx };
    let nh = if grip.hy == 0 { h } else { h + f64::from(grip.hy) * dy };
    let (lo_x, hi_x) = (MIN_SCALE_PERCENT / start.sx, MAX_SCALE_PERCENT / start.sx);
    let (lo_y, hi_y) = (MIN_SCALE_PERCENT / start.sy, MAX_SCALE_PERCENT / start.sy);
    let (fx, fy) = if grip.corner() && !free {
        // Along the diagonal: the factor that puts the new size nearest the pointer.
        let k = ((nw * w + nh * h) / (w * w + h * h)).clamp(lo_x.max(lo_y), hi_x.min(hi_y));
        (k, k)
    } else {
        ((nw / w).clamp(lo_x, hi_x), (nh / h).clamp(lo_y, hi_y))
    };
    let (fx, fy) = (if grip.hx == 0 { 1.0 } else { fx }, if grip.hy == 0 { 1.0 } else { fy });
    // The side not being dragged stays put: the left and the top for a middle handle.
    let anchor = (if grip.hx < 0 { 1.0 } else { 0.0 }, if grip.hy < 0 { 1.0 } else { 0.0 });
    Some(Want { scale: Some((start.sx * fx, start.sy * fy)), anchor, at: (start.x0 + anchor.0 * w, start.y0 + anchor.1 * h) })
}

/// Dragging the art itself by `(dx, dy)` points.
pub(super) fn moved(start: &Art, (dx, dy): (f64, f64)) -> Option<Want> {
    (dx.is_finite() && dy.is_finite()).then_some(Want { scale: None, anchor: (0.0, 0.0), at: (start.x0 + dx, start.y0 + dy) })
}

/// The fields an edit touches, to put back when the engine can't lay the result out.
struct Saved(Vec<(&'static str, Value)>);

const PATHS: [&str; 8] = ["placement.origin", "placement.x", "placement.y", "scaling", "scale.width", "scale.height", "tileOrigin.x", "tileOrigin.y"];

impl Saved {
    fn take(d: &Dialog) -> Self {
        Self(PATHS.iter().map(|p| (*p, get(d, p).clone())).collect())
    }

    fn put(&self, d: &mut Dialog) {
        for (p, v) in &self.0 {
            if get(d, p) != v {
                set(d, p, v.clone());
            }
        }
    }
}

/// The sheet and art `print.preview` gives for the fields now.
fn laid_out(app: &mut VectorcraftApp, ctx: &egui::Context, d: &Dialog) -> Option<(std::sync::Arc<Result<Value, String>>, Art)> {
    let pv = print::preview_of(app, ctx, &print::settings(d));
    let art = sheet_of(d, &pv).and_then(|s| art_of(app, s))?;
    Some((pv, art))
}

/// Do `want`: the scale (as `scaling: custom`), the origin at the top left, then move the placement
/// by what the engine's layout says is still missing. Puts everything back and returns false when
/// the result can't be laid out.
pub(super) fn apply(app: &mut VectorcraftApp, ctx: &egui::Context, d: &mut Dialog, want: Want) -> bool {
    let saved = Saved::take(d);
    if let Some((sx, sy)) = want.scale
        && sx.is_finite()
        && sy.is_finite()
    {
        let r = |v: f64| (v.clamp(MIN_SCALE_PERCENT, MAX_SCALE_PERCENT) * 1000.0).round() / 1000.0;
        set(d, "scaling", json!(PrintScaling::Custom.id()));
        set(d, "scale.width", json!(r(sx)));
        set(d, "scale.height", json!(r(sy)));
    }
    // The pages a tiling tool placed move by their own origin, which move_placement knows.
    let placed = get(d, PLACED).as_bool() == Some(true);
    if !placed && choice::<Origin>(d, "placement.origin") != Some(Origin::TopLeft) {
        set(d, "placement.origin", json!(Origin::TopLeft.id()));
    }
    let done = laid_out(app, ctx, d).and_then(|(pv, now)| {
        let sheet = sheet_of(d, &pv)?;
        let here = (now.x0 + want.anchor.0 * now.w(), now.y0 + want.anchor.1 * now.h());
        let by = (want.at.0 - here.0, want.at.1 - here.1);
        if by.0.abs() > 1e-9 || by.1.abs() > 1e-9 {
            move_placement(d, sheet, by);
        }
        Some(())
    });
    if done.is_none() {
        saved.put(d);
    }
    done.is_some()
}

/// Position ▾: 0 as in the document (no scaling, centred at the Print dialog's own start), 1 centre
/// on the page, 2 fit to the page.
fn position(app: &mut VectorcraftApp, ctx: &egui::Context, d: &mut Dialog, choice: usize) {
    let saved = Saved::take(d);
    set(d, "placement.origin", json!(Origin::Center.id()));
    set(d, "placement.x", json!(0.0));
    set(d, "placement.y", json!(0.0));
    match choice {
        0 => {
            set(d, "scaling", json!(PrintScaling::None.id()));
            set(d, "scale.width", json!(100.0));
            set(d, "scale.height", json!(100.0));
        }
        2 => set(d, "scaling", json!(PrintScaling::Fit.id())),
        _ => {}
    }
    if laid_out(app, ctx, d).is_none() {
        saved.put(d);
    }
}

// ---------- the bar ----------

/// The property bar: X, Y, Width and Height, the lock, Scale and Position. Off, with a hint, while
/// tiling places the pages; not there at all with another tool or with imposition.
pub(super) fn show(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let mode = mode(d);
    if mode == Mode::Off {
        return;
    }
    let ctx = ui.ctx().clone();
    let pv = print::preview_of(app, &ctx, &print::settings(d));
    let art = sheet_of(d, &pv).and_then(|s| art_of(app, s));
    let on = mode == Mode::Free && art.is_some();
    // Something to show while it is off.
    let now = art.unwrap_or(Art { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0, sx: 100.0, sy: 100.0 });
    ui.horizontal_wrapped(|ui| {
        impose_bar::row_title(ui, tl!("Art"));
        ui.add_enabled_ui(on, |ui| {
            let mm = |pt: f64| Unit::Millimeters.from_pt(pt);
            let to_pt = |v: f64| Unit::Millimeters.to_pt(v);
            let big = 100_000.0;
            if let Some(v) = mm_field(ui, "x", tl!("X:"), mm(now.x0), -big..=big) {
                apply(app, &ctx, d, Want { scale: None, anchor: (0.0, 0.0), at: (to_pt(v), now.y0) });
            }
            if let Some(v) = mm_field(ui, "y", tl!("Y:"), mm(now.y0), -big..=big) {
                apply(app, &ctx, d, Want { scale: None, anchor: (0.0, 0.0), at: (now.x0, to_pt(v)) });
            }
            if let Some(v) = mm_field(ui, "width", tl!("Width:"), mm(now.w()), 0.01..=big) {
                let k = to_pt(v) / now.w();
                let scale = if locked(d) { (now.sx * k, now.sy * k) } else { (now.sx * k, now.sy) };
                apply(app, &ctx, d, Want { scale: Some(clamped(now, scale)), anchor: (0.0, 0.0), at: (now.x0, now.y0) });
            }
            if let Some(v) = mm_field(ui, "height", tl!("Height:"), mm(now.h()), 0.01..=big) {
                let k = to_pt(v) / now.h();
                let scale = if locked(d) { (now.sx * k, now.sy * k) } else { (now.sx, now.sy * k) };
                apply(app, &ctx, d, Want { scale: Some(clamped(now, scale)), anchor: (0.0, 0.0), at: (now.x0, now.y0) });
            }
            lock_button(ui, d);
            ui.add_space(6.0);
            widgets::field_label(ui, tl!("Scale:"));
            let shown = (now.sx * 100.0).round() / 100.0;
            if let Some(v) = widgets::range_field(ui, ("print-preview-place", "scale"), shown, MIN_SCALE_PERCENT..=MAX_SCALE_PERCENT, "", 2, 64.0)
                && v.is_finite()
                && (v - shown).abs() > 0.004
            {
                apply(app, &ctx, d, Want { scale: Some((v, v)), anchor: (0.0, 0.0), at: (now.x0, now.y0) });
            }
            ui.label(egui::RichText::new("%").color(Tokens::get(&ctx).text_dim));
            ui.add_space(6.0);
            let names = [tl!("As in the document"), tl!("Center on page"), tl!("Fit to page")];
            if let Some(i) = widgets::dropdown_names_named(ui, "print-preview-position", Some(tl!("Position")), tl!("Position"), &names, 150.0) {
                position(app, &ctx, d, i);
            }
        });
    });
    if mode == Mode::Tiled {
        hint(ui);
    }
    ui.add_space(4.0);
}

/// `scale` kept within what the engine takes (each side on its own).
fn clamped(_art: Art, (sx, sy): (f64, f64)) -> (f64, f64) {
    let c = |v: f64| if v.is_finite() { v.clamp(MIN_SCALE_PERCENT, MAX_SCALE_PERCENT) } else { 100.0 };
    (c(sx), c(sy))
}

/// A millimetre field named `label`: the number typed when it changes what the bar shows.
fn mm_field(ui: &mut egui::Ui, id: &str, label: &str, shown_mm: f64, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
    widgets::field_label(ui, label);
    let shown = (shown_mm * 100.0).round() / 100.0;
    let v = widgets::range_field(ui, ("print-preview-place", id), shown, range, "", 2, 64.0);
    ui.label(egui::RichText::new("mm").color(Tokens::get(ui.ctx()).text_dim));
    ui.add_space(4.0);
    v.filter(|v| v.is_finite() && (v - shown).abs() > 0.004)
}

/// The proportion lock, a padlock from the app's icons: open or closed, named for screen readers.
fn lock_button(ui: &mut egui::Ui, d: &mut Dialog) {
    let on = locked(d);
    let r = widgets::icon_button(ui, if on { "lock" } else { "lock-open" }, tl!("Keep proportions"), on, 24.0);
    ring(ui, &r);
    if r.clicked() {
        d.fields.insert(LOCK.into(), json!(!on));
    }
}

/// Why the bar is off, in the warning colour and announced as it appears.
fn hint(ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        super::super::print_summary::paint_alert(ui.painter(), rect, t.warning);
        let text = tl!("Tiling places the pages: turn it off to move or resize the art here");
        let label = ui.add(egui::Label::new(egui::RichText::new(text).color(t.warning).size(12.5)).selectable(false));
        ui.ctx().accesskit_node_builder(label.id, |n| n.set_live(egui::accesskit::Live::Assertive));
    });
}

// ---------- the handles on the sheet ----------

/// The handles: their `(hx, hy)` and what screen readers call them.
const GRIPS: [(i8, i8, &str); 8] = [
    (-1, -1, "Resize from the top left corner"),
    (0, -1, "Resize from the top side"),
    (1, -1, "Resize from the top right corner"),
    (-1, 0, "Resize from the left side"),
    (1, 0, "Resize from the right side"),
    (-1, 1, "Resize from the bottom left corner"),
    (0, 1, "Resize from the bottom side"),
    (1, 1, "Resize from the bottom right corner"),
];

/// Where a drag began: the art then, and the last pointer move applied (so a still pointer asks the
/// engine nothing).
#[derive(Clone, Copy)]
struct Drag {
    start: Art,
    last: Option<(f32, f32, bool)>,
}

fn drag_key() -> egui::Id {
    egui::Id::unique("print-preview-place-drag")
}

/// The art's body and handles over the sheet (`page` on the screen at `fit` points per pt), with the
/// Selection tool and no tiling or imposition: dragging them writes the placement and scale.
pub(super) fn grips(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, sheet: &Value, page: egui::Rect, fit: f32) {
    if mode(d) != Mode::Free || !(fit.is_finite() && fit > 0.0) {
        return;
    }
    let Some(art) = art_of(app, sheet) else { return };
    let t = Tokens::get(ui.ctx());
    let at = |x: f64, y: f64| page.min + egui::vec2(x as f32, y as f32) * fit;
    let rect = egui::Rect::from_min_max(at(art.x0, art.y0), at(art.x1, art.y1));
    if !(rect.min.is_finite() && rect.max.is_finite()) {
        return;
    }
    let body = ui.interact(rect, egui::Id::unique("print-preview-art-body"), egui::Sense::click_and_drag());
    let name = tl!("Move the art");
    body.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    work(app, ui, d, &body, art, Grip::BODY, fit);
    if body.hovered() || body.dragged() {
        ui.ctx().set_cursor_icon(if body.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
    if body.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 0.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Outside);
    }
    for (hx, hy, label) in GRIPS {
        let grip = Grip { hx, hy };
        // A side too short on the screen to hold a handle leaves the corners.
        if (hy == 0 && rect.height() < SIDE_MIN) || (hx == 0 && rect.width() < SIDE_MIN) {
            continue;
        }
        let centre = egui::pos2(rect.left() + rect.width() * (f32::from(hx) + 1.0) / 2.0, rect.top() + rect.height() * (f32::from(hy) + 1.0) / 2.0);
        let r = egui::Rect::from_center_size(centre, egui::Vec2::splat(HANDLE));
        let resp = ui.interact(r, egui::Id::unique(("print-preview-art-grip", hx, hy)), egui::Sense::click_and_drag());
        let name = tl!(label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        work(app, ui, d, &resp, art, grip, fit);
        let fill = if resp.hovered() || resp.dragged() { t.accent_strong } else { t.accent };
        ui.painter().rect(r, 1.0, fill, egui::Stroke::new(1.0, t.text_strong), egui::StrokeKind::Inside);
        if resp.has_focus() {
            ui.painter().rect_stroke(r.expand(2.5), 2.0, egui::Stroke::new(2.0, t.accent_strong), egui::StrokeKind::Outside);
        }
        if resp.hovered() || resp.dragged() {
            let cursor = match (hx, hy) {
                (0, _) => egui::CursorIcon::ResizeVertical,
                (_, 0) => egui::CursorIcon::ResizeHorizontal,
                (x, y) if x == y => egui::CursorIcon::ResizeNwSe,
                _ => egui::CursorIcon::ResizeNeSw,
            };
            ui.ctx().set_cursor_icon(cursor);
        }
    }
}

/// What a drag or the arrow keys on `resp` (the body or handle `grip` of `art`) do to the fields.
fn work(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, resp: &egui::Response, art: Art, grip: Grip, fit: f32) {
    let ctx = ui.ctx().clone();
    let free = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        ctx.data_mut(|m| m.insert_temp(drag_key(), Drag { start: art, last: None }));
        resp.request_focus();
    } else if resp.clicked() {
        resp.request_focus();
    }
    if resp.dragged()
        && let Some(mut drag) = ctx.data(|m| m.get_temp::<Drag>(drag_key()))
        && let Some((from, to)) = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos().or(i.pointer.latest_pos())))
    {
        let by = (to - from) / fit;
        let seen = (by.x, by.y, free);
        if drag.last != Some(seen) {
            drag.last = Some(seen);
            ctx.data_mut(|m| m.insert_temp(drag_key(), drag));
            change(app, &ctx, d, &drag.start, grip, (f64::from(by.x), f64::from(by.y)), free);
        }
    }
    if resp.drag_stopped() {
        ctx.data_mut(|m| m.remove::<Drag>(drag_key()));
    }
    if resp.has_focus() {
        // The arrow keys are this control's, not the focus's walk.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, filter));
        let step = Unit::Millimeters.to_pt(if free { BIG_STEP } else { STEP });
        let press = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let dx = f64::from(i32::from(press(egui::Key::ArrowRight)) - i32::from(press(egui::Key::ArrowLeft)));
        let dy = f64::from(i32::from(press(egui::Key::ArrowDown)) - i32::from(press(egui::Key::ArrowUp)));
        if dx != 0.0 || dy != 0.0 {
            // A key press is a small drag from the art as it is: corners keep the proportion.
            change(app, &ctx, d, &art, grip, (dx * step, dy * step), false);
        }
    }
}

/// Drag `grip` of `start` by `by` points.
fn change(app: &mut VectorcraftApp, ctx: &egui::Context, d: &mut Dialog, start: &Art, grip: Grip, by: (f64, f64), free: bool) {
    let want = if grip == Grip::BODY { moved(start, by) } else { resized(start, grip, by, free) };
    if let Some(want) = want
        && apply(app, ctx, d, want)
    {
        ctx.request_repaint();
    }
}
