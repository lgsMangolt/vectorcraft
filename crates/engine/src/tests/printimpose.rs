//! Imposition through the engine: `print.setup`, `print.preview`, `file.print` and
//! `print.imposition.most`.

use serde_json::json;

use crate::*;

/// A session of `n` business-card artboards (255.118 × 141.732 pt).
fn cards_session(n: u32) -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 255.118, "height": 141.732, "artboards": n})).unwrap();
    s
}

#[test]
fn file_print_imposes_through_the_engine() {
    let mut s = cards_session(3);
    let set = json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}});
    let r = s.execute("file.print", &json!({"settings": set})).unwrap();
    assert_eq!(r["pages"], json!(3));
    let r = s.execute("file.print", &json!({"settings": set, "format": "postscript"})).unwrap();
    assert_eq!(r["pages"], json!(3));
}

#[test]
fn print_setup_stores_imposition_and_old_settings_stay_the_same() {
    let mut s = cards_session(1);
    let before = s.execute("print.setup", &json!({})).unwrap()["settings"].clone();
    assert!(before.get("imposition").is_none());
    s.execute("print.setup", &json!({"settings": {"imposition": {"columns": 2, "rows": 5}}})).unwrap();
    let v = s.execute("print.setup", &json!({})).unwrap()["settings"]["imposition"].clone();
    assert_eq!((v["fill"].clone(), v["cutMarks"].clone()), (json!("perPage"), json!(true)));
}

#[test]
fn preview_lists_cells_and_most_that_fits() {
    let mut s = cards_session(1);
    let v = s.execute("print.preview", &json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}})).unwrap();
    assert_eq!(v["sheets"][0]["cells"].as_array().unwrap().len(), 10);
    assert_eq!(v["imposition"]["most"], json!([2, 5]));
    let m = s
        .execute("print.imposition.most", &json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 3, "rows": 6}}}))
        .unwrap();
    assert_eq!((m["columns"].clone(), m["rows"].clone(), m["orientation"].clone()), (json!(2), json!(5), json!("portrait")));
}

#[test]
fn a_grid_that_does_not_fit_is_a_clear_error() {
    let mut s = cards_session(1);
    let e = s.execute("file.print", &json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 3, "rows": 4}}})).unwrap_err();
    assert!(e.to_string().contains("at most 2 × 5 fit"), "{e}");
}

#[test]
fn most_with_auto_rotate_answers_the_larger_landscape_grid() {
    // A 400 × 100 pt slot: portrait A4 takes 1 × 8 = 8, landscape 2 × 5 = 10.
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 400, "height": 100})).unwrap();
    let m = s.execute("print.imposition.most", &json!({"settings": {"media": "a4", "imposition": {"cutMarks": false}}})).unwrap();
    assert_eq!((m["columns"].clone(), m["rows"].clone(), m["orientation"].clone()), (json!(2), json!(5), json!("landscape")));
}

#[test]
fn a_grid_that_only_fits_landscape_prints_landscape_by_default() {
    let mut s = cards_session(1);
    let set = json!({"media": "a4", "imposition": {"columns": 3, "rows": 2, "cutMarks": false}});
    let v = s.execute("print.preview", &json!({"settings": set})).unwrap();
    assert_eq!(v["sheets"][0]["orientation"], json!("landscape"));
    let r = s.execute("file.print", &json!({"settings": set, "format": "postscript"})).unwrap();
    assert_eq!(r["pages"], json!(1));
}

#[test]
fn too_much_art_is_a_clear_error_for_preview_and_print() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 10, "height": 10})).unwrap();
    let set = json!({"copies": 201, "imposition": {"columns": 50, "rows": 10, "cutMarks": false}});
    for (cmd, extra) in [("print.preview", json!({})), ("file.print", json!({})), ("file.print", json!({"format": "postscript"}))] {
        let mut p = extra;
        p["settings"] = set.clone();
        let e = s.execute(cmd, &p).unwrap_err();
        assert!(e.to_string().contains("would draw the art 100500 times, at most 100000"), "{cmd}: {e}");
    }
}

#[test]
fn preview_lists_the_grid_cut_marks_on_the_page() {
    let mut s = cards_session(1);
    let set = |cut: bool| json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "cutMarks": cut}}});
    let v = s.execute("print.preview", &set(true)).unwrap();
    let sheet = &v["sheets"][0];
    let marks = sheet["marks"].as_array().unwrap();
    // Three column edges and six row edges, each marked on both sides of the grid.
    assert_eq!(marks.len(), 3 * 2 + 6 * 2);
    let t: Vec<f64> = sheet["trim"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let inside = |x: f64, y: f64| x > t[0] + 0.01 && x < t[2] - 0.01 && y > t[1] + 0.01 && y < t[3] - 0.01;
    for m in marks {
        let m: Vec<f64> = m.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        assert!(!inside(m[0], m[1]) && !inside(m[2], m[3]), "a cut mark lies outside the grid: {m:?}");
        assert!(m.iter().all(|x| (0.0..=842.0).contains(x)), "on the page: {m:?}");
    }
    let v = s.execute("print.preview", &set(false)).unwrap();
    assert!(v["sheets"][0].get("marks").is_none(), "no cut marks asked for");
}
