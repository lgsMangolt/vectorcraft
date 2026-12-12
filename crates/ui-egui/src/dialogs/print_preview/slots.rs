//! Choosing each slot's page in Print Preview (the fill "Choose per slot").
//!
//! The slots picked are `__selected` (0-based, across then down), and `__anchor` is the one the next
//! Shift-click or Shift-arrow measures from. A click picks one; Shift-click the rectangle from the
//! anchor; Ctrl-click adds or takes one away; a drag on the sheet draws a box ([`super::sheet`]); a
//! header C1… or L1… picks a whole column or row. The Slots row of the Imposition bar has Select All
//! and a button for each page the document has ("1 · Ana": its number and the artboard's name) that
//! puts that page in the slots picked; the keys do the same (arrows walk, Shift extends, 1–9 put
//! that page, Ctrl+A picks all). A page the document doesn't have is refused with a notice
//! (`__notice`) that screen readers announce, and the status bar says it too.
//!
//! The page of slot `i` is `imposition.pages[i]` (slots past its end print page 1), so putting a page
//! in a slot fills the ones before it with 1. Every change goes through [`impose_bar::edit`], which
//! keeps the imposition it replaces on the Undo stack, so Ctrl+Z takes them back one at a time.
//! Which slot is where, and which page exists, come from `print.preview` and the document: the
//! window only counts the grid it was asked for.

use serde_json::{Value, json};
use vectorcraft_pdf::{ImpositionFill, MAX_PAGE_NUMBER, MAX_SLOTS};

use super::{ANCHOR, NOTICE, SELECTED, TOOL, impose_bar, ring};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, i18n, widgets};

/// The digit keys and the page each puts.
const DIGITS: [(egui::Key, u32); 9] = [
    (egui::Key::Num1, 1),
    (egui::Key::Num2, 2),
    (egui::Key::Num3, 3),
    (egui::Key::Num4, 4),
    (egui::Key::Num5, 5),
    (egui::Key::Num6, 6),
    (egui::Key::Num7, 7),
    (egui::Key::Num8, 8),
    (egui::Key::Num9, 9),
];

/// The grid's columns (at least 1).
pub(super) fn columns(d: &Dialog) -> usize {
    (impose_bar::current(d).columns as usize).max(1)
}

/// How many slots the grid has, at most as many as the engine prints.
pub(super) fn count(d: &Dialog) -> usize {
    let i = impose_bar::current(d);
    (i.columns as usize).saturating_mul(i.rows as usize).min(MAX_SLOTS)
}

/// Whether slots can be picked: the fill is Choose per slot, the grid is on and the tool isn't Zoom
/// (whose clicks zoom).
pub(super) fn picking(d: &Dialog) -> bool {
    let i = impose_bar::current(d);
    i.active() && i.fill == ImpositionFill::Custom && d.str(TOOL) != "zoom"
}

/// The slots picked (0-based, ascending), those the grid still has.
pub(super) fn selection(d: &Dialog) -> Vec<usize> {
    let n = count(d);
    let mut v: Vec<usize> = d
        .fields
        .get(SELECTED)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter_map(|i| usize::try_from(i).ok())
        .filter(|i| *i < n)
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The slot the next Shift-click measures from, if the grid still has it.
fn anchor(d: &Dialog) -> Option<usize> {
    d.fields.get(ANCHOR).and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok()).filter(|i| *i < count(d))
}

/// Pick `slots` (and drop what an earlier refusal said).
fn select(d: &mut Dialog, mut slots: Vec<usize>) {
    slots.sort_unstable();
    slots.dedup();
    d.fields.insert(SELECTED.into(), json!(slots));
    d.fields.remove(NOTICE);
}

fn set_anchor(d: &mut Dialog, slot: usize) {
    d.fields.insert(ANCHOR.into(), json!(slot));
}

/// Keep `__selected` to slots the grid has (after a smaller grid or an Undo).
pub(super) fn prune(d: &mut Dialog) {
    let raw = d.fields.get(SELECTED).and_then(Value::as_array).map_or(0, Vec::len);
    let kept = selection(d);
    let same = d
        .fields
        .get(SELECTED)
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() == kept.len() && a.iter().zip(&kept).all(|(x, y)| x.as_u64() == Some(*y as u64)));
    if raw > 0 && !same {
        select(d, kept);
    }
}

/// The slots in the rectangle whose corners are slots `a` and `b` of a grid `columns` wide with
/// `count` slots.
fn between(columns: usize, count: usize, a: usize, b: usize) -> Vec<usize> {
    if columns == 0 {
        return vec![];
    }
    let (ac, ar, bc, br) = (a % columns, a / columns, b % columns, b / columns);
    let mut out = vec![];
    for r in ar.min(br)..=ar.max(br) {
        for c in ac.min(bc)..=ac.max(bc) {
            let i = r * columns + c;
            if i < count {
                out.push(i);
            }
        }
    }
    out
}

/// A click on slot `slot` (0-based) with `mods` held: it alone; with Shift the rectangle from the
/// anchor (added to the slots picked with Ctrl too); with Ctrl it added or taken away.
pub(super) fn click(d: &mut Dialog, slot: usize, mods: egui::Modifiers) {
    let n = count(d);
    if slot >= n {
        return;
    }
    let mut now = selection(d);
    if mods.shift {
        let from = anchor(d).unwrap_or(slot);
        let rect = between(columns(d), n, from, slot);
        if mods.command || mods.ctrl {
            now.extend(rect);
        } else {
            now = rect;
        }
        if anchor(d).is_none() {
            set_anchor(d, slot);
        }
    } else if mods.command || mods.ctrl {
        match now.iter().position(|i| *i == slot) {
            Some(at) => {
                now.remove(at);
            }
            None => now.push(slot),
        }
        set_anchor(d, slot);
    } else {
        now = vec![slot];
        set_anchor(d, slot);
    }
    select(d, now);
}

/// Pick the slots `hit` (a drag's box), added to those picked when Shift or Ctrl is held.
pub(super) fn pick(d: &mut Dialog, hit: Vec<usize>, mods: egui::Modifiers) {
    let n = count(d);
    let mut now = if mods.shift || mods.command || mods.ctrl { selection(d) } else { vec![] };
    if let Some(first) = hit.iter().copied().filter(|i| *i < n).min() {
        set_anchor(d, first);
    }
    now.extend(hit.into_iter().filter(|i| *i < n));
    select(d, now);
}

/// A column or a row of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Column(usize),
    Row(usize),
}

/// A click on a column or row header with `mods` held: the whole line, added to the slots picked
/// with Shift or Ctrl.
pub(super) fn line(d: &mut Dialog, line: Line, mods: egui::Modifiers) {
    let (n, columns) = (count(d), columns(d));
    let hit: Vec<usize> = (0..n)
        .filter(|i| match line {
            Line::Column(c) => i % columns == c,
            Line::Row(r) => i / columns == r,
        })
        .collect();
    pick(d, hit, mods);
}

/// Pick every slot.
pub(super) fn select_all(d: &mut Dialog) {
    select(d, (0..count(d)).collect());
    set_anchor(d, 0);
}

/// Put page `page` (1-based) in `slots`: the slots before the last one that have no page yet get 1.
/// Changes nothing, and keeps nothing on the Undo stack, when they all print it already. Returns
/// whether anything changed.
pub(super) fn put_page(ctx: &egui::Context, d: &mut Dialog, slots: &[usize], page: u32) -> bool {
    let n = count(d);
    let slots: Vec<usize> = slots.iter().copied().filter(|i| *i < n).collect();
    let now = impose_bar::current(d);
    if page == 0 || page > MAX_PAGE_NUMBER || !slots.iter().any(|i| now.pages.get(*i).copied().unwrap_or(1) != page) {
        return false;
    }
    impose_bar::edit(ctx, d, |im| {
        let last = slots.iter().copied().max().unwrap_or(0);
        if im.pages.len() <= last {
            im.pages.resize(last + 1, 1);
        }
        for i in &slots {
            im.pages[*i] = page;
        }
    })
}

/// The slot a key acts on: the ones picked, else the one the keyboard is on.
fn targets(d: &Dialog, focused: Option<usize>) -> Vec<usize> {
    let picked = selection(d);
    if picked.is_empty() { focused.into_iter().collect() } else { picked }
}

/// The slot (0-based) the keyboard is on, if it is on one.
fn focused_slot(ctx: &egui::Context, d: &Dialog) -> Option<usize> {
    let id = ctx.memory(|m| m.focused())?;
    (0..count(d)).find(|i| super::sheet::slot_id(*i as u64 + 1) == id)
}

/// Put the page the document hasn't got to the notice: the window says it, the status bar too.
fn refuse(app: &mut VectorcraftApp, d: &mut Dialog, text: String) {
    app.status(text.clone());
    d.fields.insert(NOTICE.into(), json!(text));
}

/// What the keys do with the slots: the arrows walk (Shift extends the rectangle from the anchor),
/// 1–9 put that page in the slots picked, and Ctrl+A picks all. Only while slots can be picked
/// ([`picking`]); never over a text field (the caller).
pub(super) fn keys(ctx: &egui::Context, app: &mut VectorcraftApp, d: &mut Dialog) {
    if !picking(d) {
        return;
    }
    let n = count(d);
    if n == 0 {
        return;
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
        select_all(d);
    }
    let focused = focused_slot(ctx, d);
    // The arrows are the slots' when one has the focus, or nothing does.
    if focused.is_some() || ctx.memory(|m| m.focused()).is_none() {
        let cursor = focused.or_else(|| anchor(d)).or_else(|| selection(d).last().copied());
        for (key, dc, dr) in [(egui::Key::ArrowLeft, -1, 0), (egui::Key::ArrowRight, 1, 0), (egui::Key::ArrowUp, 0, -1), (egui::Key::ArrowDown, 0, 1)]
        {
            let shift = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, key));
            if !(shift || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))) {
                continue;
            }
            let columns = columns(d);
            let to = match cursor {
                // Nothing picked yet: the first slot.
                None => 0,
                Some(at) => {
                    let (c, r) = ((at % columns) as i64 + dc, (at / columns) as i64 + dr);
                    let moved = usize::try_from(r).ok().zip(usize::try_from(c).ok()).filter(|(_, c)| *c < columns).map(|(r, c)| r * columns + c);
                    moved.filter(|i| *i < n).unwrap_or(at)
                }
            };
            if shift {
                let from = anchor(d).or(cursor).unwrap_or(to);
                set_anchor(d, from);
                select(d, between(columns, n, from, to));
            } else {
                select(d, vec![to]);
                set_anchor(d, to);
            }
            ctx.memory_mut(|m| m.request_focus(super::sheet::slot_id(to as u64 + 1)));
            ctx.request_repaint();
            // One key a frame is enough for the cursor to follow.
            return;
        }
    }
    let pages = app.session.active().map_or(0, |s| s.doc.artboards.len());
    for (key, page) in DIGITS {
        if !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
            continue;
        }
        let slots = targets(d, focused);
        if page as usize > pages {
            let text = i18n::trn(
                i18n::current(),
                pages as u64,
                "Page {page} doesn't exist: the document has {n} page",
                "Page {page} doesn't exist: the document has {n} pages",
            );
            refuse(app, d, i18n::fmt(&text, &[("page", &page.to_string())]));
        } else if slots.is_empty() {
            refuse(app, d, tl!("Pick the slots first").to_string());
        } else if put_page(ctx, d, &slots, page) {
            d.fields.remove(NOTICE);
        }
        return;
    }
}

/// A page button's text: "1 · Ana", the page number and the artboard's name (cut short when long).
fn page_label(page: usize, name: &str) -> String {
    const LONGEST: usize = 24;
    let mut name: String = name.chars().take(LONGEST).collect();
    if name.chars().count() == LONGEST {
        name.push('…');
    }
    if name.is_empty() { page.to_string() } else { format!("{page} · {name}") }
}

/// The Slots row of the Imposition bar: Select All, and a button for each page the document has
/// that puts it in the slots picked.
pub(super) fn row(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let t = Tokens::get(ui.ctx());
    let pages: Vec<String> = app.session.active().map(|s| s.doc.artboards.iter().map(|a| a.name.clone()).collect()).unwrap_or_default();
    let picked = selection(d);
    ui.horizontal(|ui| {
        impose_bar::row_title(ui, tl!("Slots"));
        let all = widgets::flat_button_fit(ui, tl!("Select all"), 72.0).on_hover_text(tl!("Picks every slot (Ctrl+A)"));
        ring(ui, &all);
        if all.clicked() {
            select_all(d);
        }
        ui.add_space(8.0);
        let hint = if picked.is_empty() {
            tl!("Pick slots, then a page").to_string()
        } else {
            i18n::trn(i18n::current(), picked.len() as u64, "{n} slot picked", "{n} slots picked")
        };
        ui.label(egui::RichText::new(hint).size(12.0).color(t.text_dim));
        ui.add_space(8.0);
        egui::ScrollArea::horizontal().id_salt("print-preview-slot-pages").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, name) in pages.iter().enumerate() {
                    let text = page_label(i + 1, name);
                    let r = ui
                        .add_enabled_ui(!picked.is_empty(), |ui| widgets::flat_button_fit(ui, &text, 56.0))
                        .inner
                        .on_hover_text(i18n::fmt(tl!("Put page {n} in the slots picked"), &[("n", &(i + 1).to_string())]));
                    ring(ui, &r);
                    if r.clicked() {
                        put_page(ui.ctx(), d, &picked, u32::try_from(i + 1).unwrap_or(u32::MAX));
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rectangle_between_two_slots() {
        // A 3-wide grid of 7 slots: slots 1 and 5 are the corners of a 2 × 2 block.
        assert_eq!(between(3, 7, 1, 5), vec![1, 2, 4, 5]);
        assert_eq!(between(3, 7, 5, 1), vec![1, 2, 4, 5], "the order of the corners doesn't matter");
        assert_eq!(between(3, 7, 3, 6), vec![3, 6], "past the last slot there is none");
        assert_eq!(between(0, 7, 0, 1), Vec::<usize>::new(), "no columns, no slots");
    }
}
