//! File → Print with imposition: a grid of slots per sheet, one sheet per page, a page per slot
//! or the pages in sequence, the bleed cut between slots, and the grid's limits.

use serde_json::json;
use vectorcraft_color::{Color, Paint};
use vectorcraft_doc::{Appearance, Document, Node, NodeKind};
use vectorcraft_geom::{Rect, shapes};
use vectorcraft_testkit::raster::render_region;

use crate::*;

/// A `w` × `h` document with filled rectangles `(rect, paint)` on its one layer.
fn doc(w: f64, h: f64, shapes_: &[(Rect, Paint)]) -> Document {
    let mut d = Document::new(w, h);
    let layer = d.default_layer().unwrap();
    for (r, p) in shapes_ {
        let id = d.alloc_id();
        d.insert(Some(layer), 0, Node::path(id, shapes::rectangle(*r), Appearance::basic(p.clone(), Paint::None, 0.0))).unwrap();
    }
    d
}

fn rgb(r: f32, g: f32, b: f32) -> Paint {
    Paint::solid(Color::rgb(r, g, b))
}

fn settings(v: serde_json::Value) -> PrintSettings {
    serde_json::from_value(v).unwrap()
}

/// A business card's width and height (90 × 50 mm), in points.
const CARD: (f64, f64) = (255.118, 141.732);

/// The colour of each card's rectangle, by artboard (round after the last).
const CARD_COLORS: [[u8; 3]; 4] = [[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 0]];

/// `n` business-card artboards side by side, each with a rectangle of its own colour
/// ([`CARD_COLORS`]) covering it and a 9 pt bleed, and a 9 pt document bleed.
fn cards(n: usize) -> Document {
    let mut d = Document::new(CARD.0, CARD.1);
    let first = d.artboards[0].clone();
    d.artboards = (0..n)
        .map(|i| {
            let x = i as f64 * 300.0;
            vectorcraft_doc::Artboard {
                id: i as u32 + 1,
                name: format!("Artboard {}", i + 1),
                rect: Rect::new(x, 0.0, x + CARD.0, CARD.1),
                ..first.clone()
            }
        })
        .collect();
    let layer = d.default_layer().unwrap();
    for (i, ab) in d.artboards.clone().iter().enumerate() {
        let [r, g, b] = CARD_COLORS[i % CARD_COLORS.len()].map(|c| f32::from(c) / 255.0);
        let rect = ab.rect.inflate(9.0, 9.0);
        let id = d.alloc_id();
        d.insert(Some(layer), 0, Node::path(id, shapes::rectangle(rect), Appearance::basic(rgb(r, g, b), Paint::None, 0.0))).unwrap();
    }
    d.setup.bleed = [9.0; 4];
    d
}

#[test]
fn imposition_is_off_unless_asked_and_keeps_old_json() {
    let s = PrintSettings::default();
    assert!(s.imposition.is_none() && s.imposed().is_none());
    assert!(serde_json::to_value(&s).unwrap().get("imposition").is_none(), "old settings serialize as before");
    let s = settings(json!({"imposition": {"columns": 2, "rows": 5}}));
    let i = s.imposed().unwrap();
    assert_eq!((i.fill, i.cut_marks, i.gap_x, i.pages.len()), (ImpositionFill::PerPage, true, 0.0, 0));
    assert!(settings(json!({"imposition": {"columns": 1, "rows": 1}})).imposed().is_none(), "1 × 1 is off");
    assert_eq!(serde_json::to_value(ImpositionFill::Sequence).unwrap(), json!("sequence"));
}

#[test]
fn imposition_limits_are_refused() {
    for bad in [
        json!({"columns": 0, "rows": 2}),
        json!({"columns": 51, "rows": 1}),
        json!({"columns": 25, "rows": 21}), // 525 slots
        json!({"columns": 2, "rows": 2, "gapX": -1}),
        json!({"columns": 2, "rows": 2, "gapY": 142}),
        json!({"columns": 2, "rows": 2, "pages": [0]}),
        json!({"columns": 2, "rows": 2, "pages": [10000]}),
        json!({"columns": 2, "rows": 2, "pages": vec![1; 501]}),
    ] {
        let s = settings(json!({ "imposition": bad }));
        assert!(matches!(s.check(), Err(PdfError::BadSetting(m)) if m.starts_with("imposition")), "{bad}");
    }
    assert!(settings(json!({"imposition": {"columns": 20, "rows": 25, "gapX": 141.7, "pages": [9999]}})).check().is_ok());
}

#[test]
fn imposition_needs_artboards() {
    let d = doc(100.0, 100.0, &[(Rect::new(0.0, 0.0, 50.0, 50.0), rgb(1.0, 0.0, 0.0))]);
    let s = settings(json!({"artboards": "ignore", "imposition": {"columns": 2, "rows": 2}}));
    assert!(matches!(preview(&d, &s), Err(PdfError::BadSetting(m)) if m.contains("imposition needs artboards")));
}

const A4_GRID: &str = r#"{"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}"#;

#[test]
fn per_page_gives_one_full_sheet_per_page() {
    let pv = preview(&cards(3), &settings(serde_json::from_str(A4_GRID).unwrap())).unwrap();
    assert_eq!(pv.sheets.len(), 3);
    for (k, sh) in pv.sheets.iter().enumerate() {
        assert_eq!(sh.cells.len(), 10);
        assert!(sh.cells.iter().all(|c| c.page == Some(k + 1) && !c.missing));
        assert_eq!(sh.cells.iter().map(|c| c.slot).collect::<Vec<_>>(), (1..=10).collect::<Vec<_>>());
    }
    let i = pv.imposition.unwrap();
    assert_eq!((i.columns, i.rows, i.most, i.sheets, i.empty_slots), (2, 5, [2, 5], 3, 0));
}

#[test]
fn slots_touch_with_no_gap_and_are_centred() {
    let pv = preview(&cards(1), &settings(serde_json::from_str(A4_GRID).unwrap())).unwrap();
    let t: Vec<[f64; 4]> = pv.sheets[0].cells.iter().map(|c| c.trim).collect();
    assert!((t[0][2] - t[1][0]).abs() < 1e-6, "columns touch");
    assert!((t[0][3] - t[2][1]).abs() < 1e-6, "rows touch");
    let (w, h) = (t[1][2] - t[0][0], t[9][3] - t[0][1]);
    assert!((t[0][0] - (595.276 - w) / 2.0).abs() < 0.01 && (t[0][1] - (841.89 - h) / 2.0).abs() < 0.01, "centred: {t:?}");
}

#[test]
fn inner_bleed_is_cut_and_outer_bleed_stays() {
    let pv = preview(&cards(1), &settings(serde_json::from_str(A4_GRID).unwrap())).unwrap();
    let c0 = &pv.sheets[0].cells[0]; // top-left
    // area is in document space: the artboard is [0, 0, 255.118, 141.732]
    assert!((c0.area[0] + 9.0).abs() < 1e-6 && (c0.area[1] + 9.0).abs() < 1e-6, "outer edges keep the bleed");
    assert!((c0.area[2] - 255.118).abs() < 0.01 && (c0.area[3] - 141.732).abs() < 0.01, "inner edges are cut at the trim");
    // Without cut marks: with them, two cards and a 10 pt space don't fit A4's width.
    let gap = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "gapX": 10, "cutMarks": false}}));
    let c0 = preview(&cards(1), &gap).unwrap().sheets[0].cells[0].clone();
    assert!((c0.area[2] - (255.118 + 5.0)).abs() < 0.01, "half the gap");
}

#[test]
fn custom_puts_the_chosen_page_in_one_slot() {
    let s =
        settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 1, 1, 1, 1, 2]}}));
    let pv = preview(&cards(2), &s).unwrap();
    assert_eq!(pv.sheets.len(), 1);
    let pages: Vec<Option<usize>> = pv.sheets[0].cells.iter().map(|c| c.page).collect();
    assert_eq!(pages, [1, 1, 1, 1, 1, 2, 1, 1, 1, 1].map(Some).to_vec(), "unnumbered slots use page 1");
}

#[test]
fn a_slot_asking_for_a_missing_page_is_left_empty() {
    let s =
        settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 1, 1, 1, 1, 4]}}));
    let pv = preview(&cards(3), &s).unwrap();
    let c = &pv.sheets[0].cells[5];
    assert!(c.missing && c.page.is_none());
    assert_eq!(pv.imposition.unwrap().missing, vec![6]);
    assert!(pv.warnings.iter().any(|w| w == "slot 6 asks for page 4, which doesn't print: it is left empty"));
    // A page left out by the range counts as missing too.
    let s = settings(
        json!({"media": "a4", "autoRotate": false, "artboards": "range", "range": "1", "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [2]}}),
    );
    assert_eq!(preview(&cards(3), &s).unwrap().imposition.unwrap().missing, vec![1]);
}

#[test]
fn sequence_runs_on_and_leaves_the_rest_empty() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "sequence"}}));
    let pv = preview(&cards(12), &s).unwrap();
    assert_eq!(pv.sheets.len(), 2);
    assert_eq!(pv.sheets[1].cells.iter().filter(|c| c.page.is_some()).count(), 2);
    assert_eq!(pv.sheets[1].cells[0].page, Some(11));
    assert_eq!(pv.imposition.unwrap().empty_slots, 8);
}

#[test]
fn changing_fill_keeps_the_pages_list() {
    let s = settings(json!({"imposition": {"columns": 2, "rows": 2, "fill": "perPage", "pages": [2, 1]}}));
    assert_eq!(serde_json::to_value(&s).unwrap()["imposition"]["pages"], json!([2, 1]));
}

#[test]
fn a_grid_that_does_not_fit_is_refused_with_the_most_that_fits() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 3, "rows": 4}}));
    let e = preview(&cards(1), &s).unwrap_err();
    assert!(matches!(&e, PdfError::BadSetting(m) if m == "imposition: the grid 3 × 4 of 90 × 50 mm doesn't fit A4: at most 2 × 5 fit"), "{e:?}");
    assert_eq!(most_that_fits(&cards(1), &s).unwrap(), (2, 5, Orientation::Portrait));
}

#[test]
fn artboards_of_another_size_are_centred_and_cut() {
    let mut d = cards(2);
    d.artboards[1].rect = Rect::new(400.0, 0.0, 500.0, 300.0); // 100 × 300 pt
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}));
    let pv = preview(&d, &s).unwrap();
    assert!(pv.warnings.iter().any(|w| w == "Artboard 2 is not the size of the grid's slots: it is centred and cut to them"));
    let c = &pv.sheets[1].cells[0];
    assert!(c.area[3] - c.area[1] <= 141.732 + 9.0 + 0.01, "cut to the slot height plus the outer bleed: {:?}", c.area);
}

#[test]
fn imposition_ignores_scaling_with_a_warning() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "scaling": "fit", "imposition": {"columns": 2, "rows": 5}}));
    let pv = preview(&cards(1), &s).unwrap();
    assert!(pv.warnings.iter().any(|w| w.starts_with("scaling and placement don't apply with imposition")));
    assert_eq!(pv.sheets[0].scale, [100.0, 100.0]);
}

#[test]
fn too_many_sheets_are_refused_before_they_are_made() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "copies": 999, "imposition": {"columns": 2, "rows": 5}}));
    assert!(matches!(preview(&cards(3), &s), Err(PdfError::BadSetting(m)) if m.contains("more than 2000 pages")));
}

#[test]
fn a_gap_with_cut_marks_shows_half_the_gap_of_bleed() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "gapY": 5}}));
    let c0 = preview(&cards(1), &s).unwrap().sheets[0].cells[0].clone();
    assert!((c0.area[3] - (141.732 + 2.5)).abs() < 0.01, "half the row gap: {:?}", c0.area);
}

fn job(d: &Document, v: serde_json::Value) -> PrintReport {
    let opts = PrintOptions { settings: settings(v), created: Some(1_791_200_000), uncompressed: true, ..Default::default() };
    print(d, &opts).unwrap()
}

/// A printed page read back: its size and every filled path on it (bounds in page space, y
/// down; paint), left to right.
type Page = ((f64, f64), Vec<(Rect, Paint)>);

fn pages(bytes: &[u8]) -> Vec<Page> {
    let back = import(bytes).unwrap();
    back.artboards
        .iter()
        .map(|ab| {
            let r = ab.rect;
            let mut paths = vec![];
            back.walk(|n| {
                if let (Some(b), Some(f)) = (n.path_data().and_then(|p| p.bounds()), n.appearance.fill())
                    && f.paint.color().is_some()
                    && b.intersect(r).area() > 0.0
                {
                    paths.push((b - r.origin().to_vec2(), f.paint.clone()));
                }
            });
            paths.sort_by(|a, b| a.0.x0.total_cmp(&b.0.x0));
            ((r.width(), r.height()), paths)
        })
        .collect()
}

fn rgb8(p: &Paint) -> [u8; 3] {
    let c = p.color().unwrap().to_rgba8(1.0);
    [c[0], c[1], c[2]]
}

/// The type in `n` and under it.
fn texts(n: &Node) -> Vec<String> {
    let mut out = vec![];
    if let NodeKind::Text(t) = &n.kind {
        out.push(t.plain_text());
    }
    for c in n.children().into_iter().flatten() {
        out.extend(texts(c));
    }
    out
}

/// On the first page of `bytes`, 2 pt inside each edge of every slot of `cells` (at its middle),
/// the slot's own card colour: no neighbour's bleed shows over it.
fn assert_inner_edges_clean(bytes: &[u8], cells: &[CellSummary]) {
    let back = import(bytes).unwrap();
    let img = render_region(&back, back.artboards[0].rect, 1.0);
    for c in cells {
        let want = CARD_COLORS[c.page.unwrap() - 1];
        let [x0, y0, x1, y1] = c.trim;
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        for (x, y) in [(x0 + 2.0, cy), (x1 - 2.0, cy), (cx, y0 + 2.0), (cx, y1 - 2.0)] {
            let got = img.over_white(x as u32, y as u32);
            assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 40), "slot {} at ({x}, {y}): {got:?} vs {want:?}", c.slot);
        }
    }
}

#[test]
fn a_card_grid_prints_ten_cards_and_cut_marks() {
    let r = job(&cards(1), json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}));
    assert_eq!(r.pages, 1);
    let p = &pages(&r.bytes)[0];
    assert_eq!(p.1.iter().filter(|(_, paint)| rgb8(paint) == CARD_COLORS[0]).count(), 10, "ten cards");
    // The grid's cut marks: a line above and below each of the 3 column edges, left and right of
    // each of the 6 row edges, and no trim marks around each card.
    let back = import(&r.bytes).unwrap();
    let mut marks = 0;
    back.walk(|n| marks += usize::from(n.appearance.stroke().is_some_and(|s| s.paint.is_registration())));
    assert_eq!(marks, 3 * 2 + 6 * 2);
}

#[test]
fn no_card_bleeds_over_its_neighbour() {
    // A checkerboard of two cards, so a neighbour's bleed would show as the wrong colour.
    let s = json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 2, 2, 1, 1, 2, 2, 1, 1, 2]}});
    let r = job(&cards(2), s.clone());
    let pv = preview(&cards(2), &settings(s)).unwrap();
    assert_inner_edges_clean(&r.bytes, &pv.sheets[0].cells);
}

#[test]
fn per_page_with_copies_and_separations_counts_right() {
    let r = job(&cards(3), json!({"media": "a4", "autoRotate": false, "copies": 2, "imposition": {"columns": 2, "rows": 5}}));
    assert_eq!(r.pages, 6);
    let r = job(&cards(3), json!({"media": "a4", "autoRotate": false, "output": {"mode": "separations"}, "imposition": {"columns": 2, "rows": 5}}));
    assert_eq!(r.pages, 3 * 4, "three sheets, four process plates");
}

#[test]
fn page_info_says_which_sheet() {
    // The page information prints as glyph outlines: its text is read from the planned marks.
    let s = json!({"media": "a4", "autoRotate": false, "marks": {"pageInfo": true}, "imposition": {"columns": 2, "rows": 5}});
    let r = job(&cards(2), s.clone());
    assert_eq!(r.pages, 2);
    let d = cards(2);
    let plan =
        plan(&d, &PrintOptions { settings: settings(s), title: Some("Cards".into()), created: Some(1_791_200_000), ..Default::default() }).unwrap();
    let info = texts(plan.sheets[1].marks.as_ref().unwrap());
    assert_eq!(info, ["Cards  ·  2026-10-05 11:33 UTC  ·  sheet 2 of 2"]);
}

#[test]
fn for_printer_turns_the_cells_with_the_sheet() {
    // 2 × 3, not 3 × 3: three cards across with cut marks need 820 pt, and landscape A4 keeps
    // 813.5 pt inside the 5 mm imposition inset.
    let s = json!({"media": "a4", "autoRotate": false, "orientation": "landscape", "imposition": {"columns": 2, "rows": 3}});
    let opts = PrintOptions { settings: settings(s), for_printer: true, ..Default::default() };
    let d = cards(1);
    let plan = plan(&d, &opts).unwrap();
    let sh = &plan.sheets[0];
    assert!(sh.size.0 < sh.size.1, "written upright");
    let on_page = |c: &PlannedCell| (sh.view * c.place).transform_rect_bbox(c.area);
    assert!(sh.cells.iter().all(|c| Rect::new(0.0, 0.0, sh.size.0, sh.size.1).contains_rect(on_page(c).inset(-0.01))));
}

#[test]
fn the_plan_has_a_cell_per_slot_for_the_writers() {
    // The PostScript output itself is checked through file.print in Task 4.
    let d = cards(1);
    let plan = plan(&d, &PrintOptions { settings: settings(serde_json::from_str(A4_GRID).unwrap()), ..Default::default() }).unwrap();
    assert_eq!(plan.sheets[0].cells.len(), 10);
}

#[test]
fn an_imposed_sheet_with_no_art_slots_prints_marks_only() {
    // Every slot asks for page 2, which doesn't exist; the card's art touches the origin.
    let s = json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": vec![2; 10]}});
    let r = job(&cards(1), s);
    assert_eq!(r.pages, 1);
    let p = &pages(&r.bytes)[0];
    assert!(p.1.iter().all(|(_, paint)| paint.is_registration()), "no art: {:?}", p.1);
    let back = import(&r.bytes).unwrap();
    let mut marks = 0;
    back.walk(|n| marks += usize::from(n.appearance.stroke().is_some_and(|s| s.paint.is_registration())));
    assert_eq!(marks, 3 * 2 + 6 * 2, "the grid's cut marks still print");
}

/// A 10 × 10 pt artboard with a square on it, and a 50 × 10 grid of it (500 slots) on letter
/// paper with `copies` copies.
fn tiny_grid(copies: u32) -> (Document, PrintSettings) {
    let d = doc(10.0, 10.0, &[(Rect::new(0.0, 0.0, 10.0, 10.0), rgb(1.0, 0.0, 0.0))]);
    let s = settings(json!({"copies": copies, "imposition": {"columns": 50, "rows": 10, "cutMarks": false}}));
    (d, s)
}

#[test]
fn too_much_art_per_job_is_refused_before_anything_prints() {
    // 201 sheets × 500 slots: few pages, but the art is drawn 100500 times.
    let (d, s) = tiny_grid(201);
    let want = "the job would draw the art 100500 times, at most 100000: print fewer copies or use fewer slots";
    assert!(matches!(preview(&d, &s), Err(PdfError::BadSetting(m)) if m == want), "{:?}", preview(&d, &s));
    let opts = PrintOptions { settings: s, ..Default::default() };
    assert!(matches!(plan(&d, &opts), Err(PdfError::BadSetting(m)) if m == want));
    assert!(matches!(print(&d, &opts), Err(PdfError::BadSetting(m)) if m == want));
    // Exactly the limit is fine.
    let (d, s) = tiny_grid(200);
    assert_eq!(preview(&d, &s).unwrap().pages, 200);
}

#[test]
fn separation_plates_count_towards_the_art_drawn() {
    // 50 sheets × 4 plates × 500 slots = 100000; one more copy is too many.
    let (d, mut s) = tiny_grid(50);
    s.output.mode = OutputMode::Separations;
    assert!(preview(&d, &s).is_ok());
    s.copies = 51;
    assert!(matches!(preview(&d, &s), Err(PdfError::BadSetting(m)) if m.contains("102000 times")));
}

#[test]
fn printing_stops_when_cancelled_and_reports_each_page() {
    use std::cell::RefCell;
    use std::rc::Rc;
    use vectorcraft_doc::cancel::{CancelToken, ProgressSink, scope};
    let s = json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}});
    let opts = PrintOptions { settings: settings(s), ..Default::default() };
    let d = cards(3);
    let seen = Rc::new(RefCell::new(vec![]));
    let sink: ProgressSink = {
        let seen = seen.clone();
        Rc::new(move |done, total, what: &str| seen.borrow_mut().push((done, total, what.to_string())))
    };
    scope(&CancelToken::new(), Some(sink), || print(&d, &opts)).unwrap();
    let pages: Vec<_> = seen.borrow().iter().filter(|(_, _, w)| w.starts_with("Printing page")).cloned().collect();
    assert_eq!(pages, (1..=3).map(|k| (k, 3, format!("Printing page {k} of 3"))).collect::<Vec<_>>());
    let token = CancelToken::new();
    token.cancel();
    assert!(matches!(scope(&token, None, || print(&d, &opts)), Err(PdfError::Cancelled)));
}

#[test]
fn a_grid_that_only_fits_landscape_prints_landscape_with_auto_rotate() {
    // Three cards across don't fit portrait A4 but do fit landscape (no cut marks).
    let s = json!({"media": "a4", "imposition": {"columns": 3, "rows": 2, "cutMarks": false}});
    assert!(settings(s.clone()).auto_rotate, "auto-rotate is the default");
    let pv = preview(&cards(1), &settings(s.clone())).unwrap();
    assert_eq!(pv.sheets[0].orientation, Orientation::Landscape);
    assert!(pv.sheets[0].width > pv.sheets[0].height);
    let r = job(&cards(1), s);
    let (size, paths) = &pages(&r.bytes)[0];
    assert!(size.0 > size.1, "printed landscape: {size:?}");
    assert_eq!(paths.iter().filter(|(_, paint)| rgb8(paint) == CARD_COLORS[0]).count(), 6, "six cards");
}

#[test]
fn most_that_fits_with_auto_rotate_takes_the_orientation_that_fits_more() {
    // A 400 × 100 pt slot: portrait A4 takes 1 × 8, landscape 2 × 5.
    let d = doc(400.0, 100.0, &[(Rect::new(0.0, 0.0, 400.0, 100.0), rgb(1.0, 0.0, 0.0))]);
    let s = settings(json!({"media": "a4", "imposition": {"cutMarks": false}}));
    assert_eq!(most_that_fits(&d, &s).unwrap(), (2, 5, Orientation::Landscape));
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"cutMarks": false}}));
    assert_eq!(most_that_fits(&d, &s).unwrap(), (1, 8, Orientation::Portrait));
}

#[test]
fn a_one_by_one_grid_prints_the_same_bytes_as_no_imposition() {
    for extra in [json!({}), json!({"marks": {"trim": true, "pageInfo": true}, "copies": 2})] {
        let mut with = extra.clone();
        with["imposition"] = json!({"columns": 1, "rows": 1});
        assert_eq!(job(&cards(2), with).bytes, job(&cards(2), extra.clone()).bytes, "{extra}");
    }
}
