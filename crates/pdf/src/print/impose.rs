//! Imposition: a grid of slots on each sheet ([`Imposition`]), each slot an artboard at its trim
//! size. The grid with what goes around it (the outer bleed, or the marks' reach) is centred on
//! the paper inside the larger of the margin and [`IMPOSITION_INSET`]; between slots the bleed is
//! cut to half the space (none when the slots touch), on the grid's outer edges it is whole.

use kurbo::{Affine, Rect};
use vectorcraft_doc::Document;
use vectorcraft_doc::marks::{PrinterMarks, outset};

use super::layout::{Layout, LayoutCell, regions, too_many_pages, turns};
use super::{
    IMPOSITION_INSET, Imposition, ImpositionFill, MAX_GRID, MAX_PAGES, MAX_SLOTS, Media, Orientation, Placement, PrintArtboards, PrintScaling,
    PrintSettings,
};
use crate::PdfError;

/// A page a grid can take: the 0-based artboard and its rect.
type Page = (usize, Rect);

/// Lengths that differ by less than this are the same (pt).
const EPS: f64 = 1e-6;

/// The pages a grid can take: the artboards that print (range and blank ones as without
/// imposition), 0-based with their rects, and warnings for those with no area, left out.
fn pages(doc: &Document, set: &PrintSettings) -> Result<(Vec<Page>, Vec<String>), PdfError> {
    if set.artboards == PrintArtboards::Ignore {
        return Err(PdfError::BadSetting("imposition needs artboards: print them, not the art as one page".into()));
    }
    let (mut out, mut warnings) = (vec![], vec![]);
    for (artboard, r) in regions(doc, set)? {
        let Some(i) = artboard else { continue };
        if r.width() > 0.0 && r.height() > 0.0 {
            out.push((i, r));
        } else {
            warnings.push(format!("Artboard {} has no area and was left out", i + 1));
        }
    }
    if out.is_empty() {
        return Err(PdfError::BadSetting("nothing to print".into()));
    }
    Ok((out, warnings))
}

/// The 1-based page slot `i` asks for with [`ImpositionFill::Custom`] (page 1 past the list).
fn asked(imp: &Imposition, i: usize) -> u32 {
    imp.pages.get(i).copied().unwrap_or(1)
}

/// Page `k` (1-based) if it prints.
fn find(pages: &[Page], k: u32) -> Option<Page> {
    pages.iter().find(|(i, _)| *i as u64 + 1 == u64::from(k)).copied()
}

/// The paper turned as `o` says.
fn paper_of(set: &PrintSettings, o: Orientation) -> (f64, f64) {
    let (w, h) = set.paper();
    if o.landscape() { (h, w) } else { (w, h) }
}

/// The length of `k` slots `slot` long, `gap` apart.
fn span(k: u32, slot: f64, gap: f64) -> f64 {
    f64::from(k) * slot + f64::from(k.saturating_sub(1)) * gap
}

/// A grid's measures, whatever its columns and rows.
struct Frame {
    /// The slot's trim size.
    slot: (f64, f64),
    gap: (f64, f64),
    /// What goes around the grid, `[top, bottom, left, right]`: the bleed or the marks' reach,
    /// whichever is further.
    around: [f64; 4],
    /// How far in from the paper's edge the grid and what goes around it stay.
    inset: f64,
}

impl Frame {
    fn new(doc: &Document, set: &PrintSettings, imp: &Imposition, pages: &[Page]) -> Result<Self, PdfError> {
        // The first artboard the grid prints sets the slot: with custom fill, the first slot's
        // page that prints.
        let n = imp.columns as usize * imp.rows as usize;
        let custom = (imp.fill == ImpositionFill::Custom).then(|| (0..n).find_map(|i| find(pages, asked(imp, i)))).flatten();
        let (_, slot) = custom.or_else(|| pages.first().copied()).ok_or_else(|| PdfError::BadSetting("nothing to print".into()))?;
        let bleed = set.bleed.of(doc);
        let marks = PrinterMarks { trim: imp.cut_marks, ..set.marks.printer_marks() };
        let reach = marks.reach(bleed);
        Ok(Self {
            slot: (slot.width(), slot.height()),
            gap: (imp.gap_x, imp.gap_y),
            around: std::array::from_fn(|i| bleed[i].max(reach[i])),
            inset: set.margin.max(IMPOSITION_INSET),
        })
    }

    /// The grid's width and height with what goes around it.
    fn extent(&self, cols: u32, rows: u32) -> (f64, f64) {
        let a = self.around;
        (a[2] + span(cols, self.slot.0, self.gap.0) + a[3], a[0] + span(rows, self.slot.1, self.gap.1) + a[1])
    }

    fn fits(&self, cols: u32, rows: u32, paper: (f64, f64)) -> bool {
        let (w, h) = self.extent(cols, rows);
        w <= paper.0 - 2.0 * self.inset + EPS && h <= paper.1 - 2.0 * self.inset + EPS
    }

    /// The most columns and rows that fit `paper` (at most [`MAX_GRID`] each and [`MAX_SLOTS`]
    /// in all).
    fn most(&self, paper: (f64, f64)) -> (u32, u32) {
        let cols = (1..=MAX_GRID).rev().find(|k| self.fits(*k, 1, paper)).unwrap_or(0);
        let rows = (1..=MAX_GRID).rev().find(|k| self.fits(1, *k, paper)).unwrap_or(0);
        let rows = if cols > 0 { rows.min(u32::try_from(MAX_SLOTS / cols as usize).unwrap_or(MAX_GRID)) } else { rows };
        if cols == 0 || rows == 0 { (0, 0) } else { (cols, rows) }
    }

    /// The most that fit on the paper as `set` turns it: with auto-rotate, the orientation that
    /// takes more slots (portrait when even).
    fn most_turned(&self, set: &PrintSettings) -> (u32, u32, Orientation) {
        if !set.auto_rotate {
            let (c, r) = self.most(paper_of(set, set.orientation));
            return (c, r, set.orientation);
        }
        let (p, l) = (self.most(paper_of(set, Orientation::Portrait)), self.most(paper_of(set, Orientation::Landscape)));
        if l.0 * l.1 > p.0 * p.1 { (l.0, l.1, Orientation::Landscape) } else { (p.0, p.1, Orientation::Portrait) }
    }
}

/// The most columns and rows of the grid `set` asks for (its spaces and cut marks; a default grid
/// without one) that fit the paper, and the paper's orientation: with auto-rotate, the one that
/// takes more slots (portrait when even). The slot is the first artboard the grid would print.
pub fn most_that_fits(doc: &Document, set: &PrintSettings) -> Result<(u32, u32, Orientation), PdfError> {
    set.check()?;
    most(&super::printed_document(doc, set), set)
}

/// [`most_that_fits`] for the document as it prints.
pub(crate) fn most(doc: &Document, set: &PrintSettings) -> Result<(u32, u32, Orientation), PdfError> {
    let imp = set.imposition.clone().unwrap_or_default();
    let (pages, _) = pages(doc, set)?;
    Ok(Frame::new(doc, set, &imp, &pages)?.most_turned(set))
}

/// The sheets of `doc` (whose layers are those that print) imposed as `imp` says, and warnings.
pub(crate) fn layout(doc: &Document, set: &PrintSettings, imp: &Imposition, warnings: &mut Vec<String>) -> Result<Vec<Layout>, PdfError> {
    let (pages, more) = pages(doc, set)?;
    warnings.extend(more);
    if set.scaling != PrintScaling::None || set.placement != Placement::default() {
        warnings.push("scaling and placement don't apply with imposition: the grid sets the size and place".into());
    }
    let (cols, rows) = (imp.columns, imp.rows);
    let n = cols as usize * rows as usize;
    // The job is refused past MAX_PAGES (inks only add to it): count the sheets before making them.
    let count = match imp.fill {
        ImpositionFill::PerPage => pages.len(),
        ImpositionFill::Custom => 1,
        ImpositionFill::Sequence => pages.len().div_ceil(n.max(1)),
    };
    if count.saturating_mul(set.copies.max(1) as usize) > MAX_PAGES {
        return Err(too_many_pages());
    }
    let frame = Frame::new(doc, set, imp, &pages)?;
    let fits = |o: Orientation| frame.fits(cols, rows, paper_of(set, o));
    let orientation = if set.auto_rotate {
        [Orientation::Portrait, Orientation::Landscape].into_iter().find(|o| fits(*o))
    } else {
        Some(set.orientation).filter(|o| fits(*o))
    };
    let Some(orientation) = orientation else {
        let (mc, mr, _) = frame.most_turned(set);
        let mm = |pt: f64| (pt * 25.4 / 72.0).round();
        let paper = if set.media == Media::Custom { "the paper" } else { set.media.label() };
        let (w, h) = (mm(frame.slot.0), mm(frame.slot.1));
        return Err(PdfError::BadSetting(format!(
            "imposition: the grid {cols} × {rows} of {w} × {h} mm doesn't fit {paper}: at most {mc} × {mr} fit"
        )));
    };

    // Which page each slot of each sheet takes.
    let slots: Vec<Vec<Option<Page>>> = match imp.fill {
        ImpositionFill::PerPage => pages.iter().map(|p| vec![Some(*p); n]).collect(),
        ImpositionFill::Custom => vec![
            (0..n)
                .map(|i| {
                    let k = asked(imp, i);
                    let page = find(&pages, k);
                    if page.is_none() {
                        warnings.push(format!("slot {} asks for page {k}, which doesn't print: it is left empty", i + 1));
                    }
                    page
                })
                .collect(),
        ],
        ImpositionFill::Sequence => pages
            .chunks(n.max(1))
            .map(|chunk| {
                let mut v: Vec<Option<Page>> = chunk.iter().copied().map(Some).collect();
                v.resize(n, None);
                v
            })
            .collect(),
    };

    // The grid, centred on the paper with what goes around it.
    let paper = paper_of(set, orientation);
    let (ew, eh) = frame.extent(cols, rows);
    let (cw, ch) = frame.slot;
    let (gx, gy) = ((paper.0 - ew) / 2.0 + frame.around[2], (paper.1 - eh) / 2.0 + frame.around[0]);
    let grid = Rect::new(gx, gy, gx + span(cols, cw, frame.gap.0), gy + span(rows, ch, frame.gap.1));
    let bleed = set.bleed.of(doc);
    let flipped = !set.auto_rotate && orientation.flipped();
    let (view, size) = turns(set, paper, flipped);
    let page = Rect::new(0.0, 0.0, size.0, size.1);
    let (page_trim, page_bleed) = {
        let b = view.transform_rect_bbox(outset(grid, bleed)).intersect(page);
        let t = view.transform_rect_bbox(grid).intersect(b);
        if t.area() > 0.0 { (t, b) } else { (page, page) }
    };
    let (cols, rows) = (cols as usize, rows as usize);
    // Slot `s` in drawing space, and the bleed its edges allow `[top, bottom, left, right]`: whole
    // on the grid's outer edges, at most half the space between slots.
    let slot = |s: usize| {
        let (c, r) = (s % cols, s / cols);
        let (x, y) = (gx + c as f64 * (cw + frame.gap.0), gy + r as f64 * (ch + frame.gap.1));
        let inner = |b: f64, gap: f64| b.min(gap / 2.0);
        let edges = [
            if r == 0 { bleed[0] } else { inner(bleed[0], frame.gap.1) },
            if r + 1 == rows { bleed[1] } else { inner(bleed[1], frame.gap.1) },
            if c == 0 { bleed[2] } else { inner(bleed[2], frame.gap.0) },
            if c + 1 == cols { bleed[3] } else { inner(bleed[3], frame.gap.0) },
        ];
        (Rect::new(x, y, x + cw, y + ch), edges)
    };
    let mut odd: Vec<usize> = vec![];
    let total = slots.len();
    let mut sheets = Vec::with_capacity(total);
    for (k, sheet) in slots.into_iter().enumerate() {
        let cells: Vec<LayoutCell> = sheet
            .into_iter()
            .enumerate()
            .map(|(s, page)| {
                let (trim, edges) = slot(s);
                let Some((i, r)) = page else {
                    return LayoutCell { slot: s, artboard: None, place: Affine::translate(trim.origin().to_vec2()), area: Rect::ZERO, trim };
                };
                if ((r.width() - cw).abs() > EPS || (r.height() - ch).abs() > EPS) && !odd.contains(&i) {
                    odd.push(i);
                    warnings.push(format!("Artboard {} is not the size of the grid's slots: it is centred and cut to them", i + 1));
                }
                // The artboard centred on the slot, its art cut to the slot with the bleed its edges allow.
                let at = trim.origin() + ((cw - r.width()) / 2.0, (ch - r.height()) / 2.0);
                let place = Affine::translate(at - r.origin());
                let room = place.inverse().transform_rect_bbox(outset(trim, edges));
                LayoutCell { slot: s, artboard: Some(i), place, area: outset(r, edges).intersect(room), trim }
            })
            .collect();
        let first = cells.iter().find(|c| c.artboard.is_some());
        sheets.push(Layout {
            artboard: first.and_then(|c| c.artboard),
            tile: None,
            size,
            orientation,
            scale: (1.0, 1.0),
            view,
            window: None,
            place: first.map_or(Affine::IDENTITY, |c| c.place),
            area: first.map_or(Rect::ZERO, |c| c.area),
            trim: grid,
            bleed,
            page_trim,
            page_bleed,
            cells,
            sheet: Some((k, total)),
        });
    }
    Ok(sheets)
}
