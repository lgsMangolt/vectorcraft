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
