//! PostScript print jobs: DSC page comments, the setup of each sheet, and a file the PostScript
//! reader reads back.

use vectorcraft_color::{Color, Paint};
use vectorcraft_doc::{Appearance, Document, Node, NodeId};
use vectorcraft_geom::{Affine, Rect, shapes};

use super::*;

/// A 200 × 100 pt document with a red rectangle.
fn doc() -> Document {
    let mut d = Document::new(200.0, 100.0);
    let layer = d.layers[0].id;
    let look = Appearance::basic(Paint::solid(Color::rgb(1.0, 0.0, 0.0)), Paint::None, 0.0);
    let n = Node::path(d.alloc_id(), shapes::rectangle(Rect::new(20.0, 20.0, 120.0, 60.0)), look);
    d.insert(Some(layer), 0, n).unwrap();
    d
}

/// The document on a letter page, 36 pt in from its top-left corner.
fn page<'a>(d: &'a Document, marks: Option<&'a Node>) -> PrintPage<'a> {
    PrintPage {
        doc: d,
        size: (612.0, 792.0),
        view: Affine::IDENTITY,
        window: None,
        place: Affine::translate((36.0, 36.0)),
        area: d.artboards[0].rect,
        imposed: false,
        cells: vec![],
        marks,
        negative: false,
        ink: None,
    }
}

fn text(out: &EpsOutput) -> String {
    String::from_utf8(out.bytes.clone()).unwrap()
}

#[test]
fn pages_follow_dsc_and_repeat_for_copies() {
    let d = doc();
    let mark =
        Node::path(NodeId(9999), shapes::rectangle(Rect::new(0.0, 0.0, 10.0, 10.0)), Appearance::basic(Paint::None, Paint::registration(), 0.25));
    let pages = [page(&d, None), PrintPage { size: (792.0, 612.0), ..page(&d, Some(&mark)) }];
    let job = PrintJob { title: "Job".into(), created: Some(0), ..PrintJob::default() };
    let out = print(&pages, &[0, 1, 0, 1], &job).unwrap();
    let ps = text(&out);
    assert!(ps.starts_with("%!PS-Adobe-3.0\n") && ps.ends_with("%%EOF\n"));
    let dsc = |key: &str| ps.lines().filter_map(|l| l.strip_prefix(key)).map(str::trim).collect::<Vec<_>>();
    assert_eq!(dsc("%%Pages:"), ["4"]);
    assert_eq!(dsc("%%Page:"), ["1 1", "2 2", "3 3", "4 4"]);
    assert_eq!(dsc("%%PageBoundingBox:"), ["0 0 612 792", "0 0 792 612", "0 0 612 792", "0 0 792 612"]);
    assert_eq!(dsc("%%BoundingBox:"), ["0 0 792 792"]);
    assert_eq!(dsc("%%LanguageLevel:"), ["3"]);
    assert_eq!(ps.matches("showpage").count(), 4);
    assert!(ps.contains("<< /PageSize [792 612] >> setpagedevice"));
    // The marks are drawn in Registration on the pages that have them.
    assert_eq!(ps.matches("/All /DeviceCMYK").count(), 2, "{ps}");
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    // The PostScript reader reads the first page back: the rectangle 36 pt in, clipped to the
    // artboard.
    let back = crate::import(&out.bytes).unwrap();
    let art = back.document.layers[0].children().unwrap().clone();
    let clipped = art[0].children().unwrap();
    assert_eq!(clipped[0].geometric_bounds().unwrap(), Rect::new(36.0, 36.0, 236.0, 136.0));
    assert_eq!(clipped[1].geometric_bounds().unwrap(), Rect::new(56.0, 56.0, 156.0, 96.0));
    assert!(back.warnings.iter().any(|w| w.contains("first of the file's 4 pages")), "{:?}", back.warnings);
}

#[test]
fn separations_screens_flatness_negatives_and_tiles() {
    let d = doc();
    let sheet = PrintPage { negative: true, ink: Some(("Cyan", 85.0, 15.0)), window: Some(Rect::new(0.0, 0.0, 100.0, 100.0)), ..page(&d, None) };
    let job = PrintJob { level: Level::Two, flatness: Some(3.0), ..PrintJob::default() };
    let ps = text(&print(&[sheet], &[0], &job).unwrap());
    assert!(ps.contains("%%PlateColor: Cyan\n"));
    assert!(ps.contains("85 15 {dup mul exch dup mul add 1 exch sub} setscreen"));
    assert!(ps.contains("{1 exch sub} settransfer 1 g 0 0 612 792 rectfill"));
    assert!(ps.contains("3 setflat"));
    assert!(ps.contains("%%LanguageLevel: 2"));
    // The tile clips the page.
    assert!(ps.contains("0 0 m\n100 0 l\n100 100 l\n0 100 l\n"), "{ps}");
    assert!(print(&[], &[], &job).is_err());
    assert!(print(&[PrintPage { size: (f64::NAN, 1.0), ..page(&d, None) }], &[0], &job).is_err());
}

#[test]
fn imposed_sheets_draw_each_slot_and_none_without_art_slots() {
    let d = doc();
    let job = PrintJob::default();
    let slots = |cells: Vec<(Affine, Rect)>| {
        let p = PrintPage { imposed: true, cells, ..page(&d, None) };
        text(&print(&[p], &[0], &job).unwrap())
    };
    let r = d.artboards[0].rect;
    let two = slots(vec![(Affine::translate((36.0, 36.0)), r), (Affine::translate((36.0, 236.0)), r)]);
    assert_eq!(two.matches("W\n").count(), 2, "a clip per slot: {two}");
    // No art slots: nothing of the art, not even the plain page's placement.
    let none = slots(vec![]);
    assert_eq!(none.matches("W\n").count(), 0, "{none}");
    assert!(none.len() < two.len());
}

#[test]
fn printing_stops_when_cancelled() {
    let d = doc();
    let token = vectorcraft_doc::cancel::CancelToken::new();
    token.cancel();
    let r = vectorcraft_doc::cancel::scope(&token, None, || print(&[page(&d, None)], &[0], &PrintJob::default()));
    assert_eq!(r.err().as_deref(), Some("cancelled"));
}

/// The PostScript of `d` printed with the print settings `v` (JSON), at a fixed time.
fn printed(d: &Document, v: serde_json::Value) -> Vec<u8> {
    let settings = serde_json::from_value(v).unwrap();
    let opts = vectorcraft_pdf::PrintOptions { settings, created: Some(1_791_200_000), postscript: true, ..Default::default() };
    let plan = vectorcraft_pdf::plan(d, &opts).unwrap();
    let pages: Vec<PrintPage> = plan
        .sheets
        .iter()
        .map(|sh| PrintPage {
            doc: &plan.doc,
            size: sh.size,
            view: sh.view,
            window: sh.window,
            place: sh.place,
            area: sh.area,
            imposed: sh.imposed,
            cells: sh.cell_places(),
            marks: sh.marks.as_ref(),
            negative: sh.negative,
            ink: None,
        })
        .collect();
    let job = PrintJob { title: plan.title.clone(), created: plan.created, ..Default::default() };
    print(&pages, &plan.order, &job).unwrap().bytes
}

#[test]
fn a_one_by_one_grid_prints_the_same_postscript_as_no_imposition() {
    let d = doc();
    let marks = serde_json::json!({"marks": {"trim": true, "pageInfo": true}, "copies": 2});
    let mut with = marks.clone();
    with["imposition"] = serde_json::json!({"columns": 1, "rows": 1});
    assert_eq!(printed(&d, with), printed(&d, marks));
}
