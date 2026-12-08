//! File → Print with imposition: a grid of slots per sheet, one sheet per page, a page per slot
//! or the pages in sequence, the bleed cut between slots, and the grid's limits.

use serde_json::json;
use vectorcraft_color::{Color, Paint};
use vectorcraft_doc::{Appearance, Document, Node};
use vectorcraft_geom::{Rect, shapes};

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

/// `n` business-card artboards side by side, each with a rectangle of its own colour covering it
/// and a 9 pt bleed, and a 9 pt document bleed.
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
        let t = i as f32 / n.max(1) as f32;
        let r = ab.rect.inflate(9.0, 9.0);
        let id = d.alloc_id();
        d.insert(Some(layer), 0, Node::path(id, shapes::rectangle(r), Appearance::basic(rgb(t, 1.0 - t, 0.5), Paint::None, 0.0))).unwrap();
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
