//! A PDF whose fonts are missing here opens with that text as curves: Preferences › File Handling ›
//! PDF With Missing Fonts, the `outlinedFonts` of `document.open`, and `file.reopenAsCurves`.

use std::path::PathBuf;

use serde_json::{Value, json};
use vectorcraft_doc::NodeKind;
use vectorcraft_testkit::pdf::{PdfPage, first_extra, pdf_with_streams};

use crate::*;

const SOURCE_SANS: &[u8] = include_bytes!("../../../../assets/fonts/SourceSans3-Regular.ttf");

/// Source Sans 3 renamed `SourceSans9-Regular`, family Source Sans 9: a font no machine has
/// installed.
fn missing_font() -> Vec<u8> {
    let (from, to) = (b"SourceSans3-Regular".as_slice(), b"SourceSans9-Regular".as_slice());
    let mut bytes = SOURCE_SANS.to_vec();
    let mut i = 0;
    while let Some(at) = bytes[i..].windows(from.len()).position(|w| w == from) {
        bytes[i + at..i + at + from.len()].copy_from_slice(to);
        i += at + from.len();
    }
    bytes
}

/// A PDF of `pages`, whose content draws with `/F1`: Source Sans 9 ([`missing_font`]), a
/// TrueType font the file carries; encrypted with `password` when given.
fn missing_font_pdf(pages: Vec<PdfPage>, password: Option<&str>) -> Vec<u8> {
    font_pdf(pages, password, "SourceSans9-Regular", &missing_font())
}

/// A PDF of `pages`, whose content draws with `/F1`: the TrueType font `program` named `name`,
/// which the file carries; encrypted with `password` when given.
fn font_pdf(mut pages: Vec<PdfPage>, password: Option<&str>, name: &str, program: &[u8]) -> Vec<u8> {
    let font = first_extra(pages.len());
    for p in &mut pages {
        p.resources = format!("/Font << /F1 {font} 0 R >>");
    }
    let dict = format!("<< /Type /Font /Subtype /TrueType /BaseFont /{name} /Encoding /WinAnsiEncoding /FontDescriptor {} 0 R >>", font + 1);
    let descriptor = format!(
        "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [-500 -300 1500 1000] /ItalicAngle 0 \
         /Ascent 1024 /Descent -400 /CapHeight 660 /StemV 80 /FontFile2 {} 0 R >>",
        font + 2
    );
    let length1 = format!("/Length1 {} ", program.len());
    pdf_with_streams(&pages, &[&dict, &descriptor], &[(&length1, program)], password)
}

/// A page `w` × `h` pt with `text` in the missing font, 24 pt, at 20, 50.
fn page(w: f64, h: f64, text: &str) -> PdfPage {
    PdfPage::new(w, h, &format!("BT /F1 24 Tf 20 50 Td ({text}) Tj ET"))
}

/// `bytes` written as `name` in a folder of this test's own → its path.
fn written(tag: &str, name: &str, bytes: &[u8]) -> String {
    let dir: PathBuf = std::env::temp_dir().join(format!("vc-missingcurves-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

/// How many text objects and how many paths the active document holds.
fn texts_and_paths(s: &Session) -> (usize, usize) {
    let (mut texts, mut paths) = (0, 0);
    s.doc().unwrap().doc.walk(|n| {
        texts += usize::from(matches!(n.kind, NodeKind::Text(_)));
        paths += usize::from(matches!(n.kind, NodeKind::Path { .. } | NodeKind::Compound { .. }));
    });
    (texts, paths)
}

/// The ids of the active document's text objects.
fn text_ids(s: &Session) -> Vec<u64> {
    let mut ids = vec![];
    s.doc().unwrap().doc.walk(|n| {
        if matches!(n.kind, NodeKind::Text(_)) {
            ids.push(n.id.0);
        }
    });
    ids
}

#[test]
fn open_reports_outlined_fonts_and_the_preference_picks_the_mode() {
    let path = written("prefs", "missing.pdf", &missing_font_pdf(vec![page(300.0, 200.0, "Gagaku")], None));
    let mut s = Session::new();
    // pdfMissingFonts ask (the default): the PDF opens as text, outlinedFonts [].
    assert_eq!(s.execute("prefs.get", &json!({"key": "pdfMissingFonts"})).unwrap(), json!("ask"));
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert_eq!(r["outlinedFonts"], json!([]), "{r}");
    assert_eq!(texts_and_paths(&s).0, 1, "{r}");
    assert!(r["warnings"].to_string().contains("Source Sans 9"), "the font is missing here: {r}");
    // prefs.set pdfMissingFonts outlines: the same open turns Source Sans 9 into curves, no text.
    s.execute("prefs.set", &json!({"key": "pdfMissingFonts", "value": "outlines"})).unwrap();
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]), "{r}");
    let (texts, paths) = texts_and_paths(&s);
    assert_eq!(texts, 0, "no text: {r}");
    assert!(paths > 0, "the glyphs are curves: {r}");
    // textAs: text given, with the preference at outlines: still text.
    let r = s.execute("document.open", &json!({"path": path, "textAs": "text"})).unwrap();
    assert_eq!(r["outlinedFonts"], json!([]), "{r}");
    assert_eq!(texts_and_paths(&s).0, 1, "{r}");
    // The preference takes only its three values.
    let e = s.execute("prefs.set", &json!({"key": "pdfMissingFonts", "value": "sometimes"})).unwrap_err().to_string();
    assert!(e.contains("pdfMissingFonts"), "{e}");
    assert_eq!(s.prefs.pdf_missing_fonts, "outlines");
    // textAs takes outlinesMissing, and nothing like it.
    let r = s.execute("document.open", &json!({"path": path, "textAs": "outlinesMissing"})).unwrap();
    assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]), "{r}");
    let e = s.execute("document.open", &json!({"path": path, "textAs": "outlinesMissingX"})).unwrap_err().to_string();
    assert!(e.contains("textAs must be one of text, outlines, outlinesMissing"), "{e}");
}

#[test]
fn reopen_as_curves_rereads_with_the_same_pages_crop_and_password() {
    // Three pages; the second has a media box larger than its crop box.
    let second = PdfPage { crop: Some([50.0, 20.0, 350.0, 280.0]), ..page(400.0, 300.0, "Gagaku") };
    let bytes = missing_font_pdf(vec![page(300.0, 200.0, "One"), second, page(300.0, 200.0, "Three")], Some("secret"));
    let path = written("reopen", "locked.pdf", &bytes);
    let mut s = Session::new();
    let r = s.execute("document.open", &json!({"path": path, "pages": "2", "cropTo": "media", "password": "secret"})).unwrap();
    assert_eq!(r["outlinedFonts"], json!([]), "{r}");
    assert_eq!(texts_and_paths(&s).0, 1, "opened as text: {r}");
    let (uid, before_path, docs) = (s.doc().unwrap().uid, s.doc().unwrap().path.clone(), s.documents().len());
    // The password is kept for the reopen in memory only.
    let reopen = s.doc().unwrap().reopen.clone().expect("a PDF opened from disk can be reopened");
    assert_eq!(reopen.params["password"], json!("secret"));
    assert!(reopen.params.get("dataBase64").is_none());

    let r = s.execute("file.reopenAsCurves", &json!({})).unwrap();
    assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]), "{r}");
    assert!(r["warnings"].is_array(), "{r}");
    let st = s.doc().unwrap();
    // One artboard, page 2's media box (not its crop box): the same pages, box and password.
    assert_eq!(st.doc.artboards.len(), 1);
    let board = st.doc.artboards[0].rect;
    assert_eq!((board.width(), board.height()), (400.0, 300.0), "{board:?}");
    // The missing text is curves.
    let (texts, paths) = texts_and_paths(&s);
    assert_eq!(texts, 0);
    assert!(paths > 0);
    // The same tab, with the same path.
    let st = s.doc().unwrap();
    assert_eq!((st.uid, st.path.clone(), s.documents().len()), (uid, before_path, docs));
    assert!(!st.is_dirty(), "the reopened file is as read");
}

#[test]
fn reopen_as_curves_refuses_after_an_edit_and_for_other_files() {
    let pdf = missing_font_pdf(vec![page(300.0, 200.0, "Gagaku")], None);
    let path = written("refuses", "missing.pdf", &pdf);
    let mut s = Session::new();
    s.execute("document.open", &json!({"path": path})).unwrap();
    let id = text_ids(&s)[0];
    s.execute("object.move", &json!({"ids": [id], "dx": 10, "dy": 0})).unwrap();
    let doc = s.doc().unwrap().doc.clone();
    // Edited (object.move): refused, the document left as it is.
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains("the document changed since it opened: undo the changes or revert it first"), "{e}");
    assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().doc, &doc), "the document is intact");
    assert_eq!(texts_and_paths(&s).0, 1);

    let only = "only a PDF, .ai or .ait file just opened from disk can be reopened with its missing fonts as curves";
    // An SVG opened from disk.
    let svg = written(
        "refuses-svg",
        "art.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text x="10" y="50" font-family="Source Sans 9">Hi</text></svg>"#,
    );
    s.execute("document.open", &json!({"path": svg})).unwrap();
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(only), "{e}");
    // A PDF opened from its bytes, without a path.
    s.execute("document.open", &json!({"name": "missing.pdf", "dataBase64": vectorcraft_format::base64_encode(&pdf)})).unwrap();
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(only), "{e}");
    assert_eq!(texts_and_paths(&s).0, 1, "the document is intact");
}

#[test]
fn reopen_as_curves_still_works_after_a_selection_or_an_undone_edit() {
    let pdf = missing_font_pdf(vec![page(300.0, 200.0, "Gagaku")], None);
    let path = written("selection", "missing.pdf", &pdf);
    // Only the selection changed: not an edit.
    let mut s = Session::new();
    s.execute("document.open", &json!({"path": path})).unwrap();
    s.execute("select.all", &json!({})).unwrap();
    s.execute("select.none", &json!({})).unwrap();
    let r = s.execute("file.reopenAsCurves", &json!({})).unwrap();
    assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]));
    assert_eq!(texts_and_paths(&s).0, 0);
    // An edit undone: the document is as it opened again.
    let mut s = Session::new();
    s.execute("document.open", &json!({"path": path})).unwrap();
    let id = text_ids(&s)[0];
    s.execute("object.move", &json!({"ids": [id], "dx": 10, "dy": 0})).unwrap();
    s.execute("edit.undo", &json!({})).unwrap();
    let r = s.execute("file.reopenAsCurves", &json!({})).unwrap();
    assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]));
    assert_eq!(texts_and_paths(&s).0, 0);
}

/// Why `file.reopenAsCurves` keeps a document none of whose text would become curves.
const NOTHING: &str = "there is no text in a missing font that the file carries to turn into curves";

#[test]
fn reopen_as_curves_ends_once_the_document_is_saved() {
    let pdf = missing_font_pdf(vec![page(300.0, 200.0, "Gagaku")], None);
    let path = written("saved", "missing.pdf", &pdf);
    let mut s = Session::new();
    s.execute("document.open", &json!({"path": path})).unwrap();
    let native = std::path::Path::new(&path).with_extension("vectorcraft").to_string_lossy().into_owned();
    s.execute("document.save", &json!({"path": native})).unwrap();
    assert!(s.doc().unwrap().reopen.is_none(), "the tab now holds the saved file");
    let doc = s.doc().unwrap().doc.clone();
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains("only a PDF, .ai or .ait file just opened from disk can be reopened with its missing fonts as curves"), "{e}");
    assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().doc, &doc), "the document is intact");
    assert_eq!(texts_and_paths(&s).0, 1);
    assert!(!s.doc().unwrap().is_dirty());
}

#[test]
fn reopen_as_curves_leaves_a_pdf_whose_fonts_are_installed_alone() {
    // Source Sans 3 under its own name: the font is available here, so nothing becomes curves.
    let pdf = font_pdf(vec![page(300.0, 200.0, "Gagaku")], None, "SourceSans3-Regular", SOURCE_SANS);
    let path = written("installed", "installed.pdf", &pdf);
    let mut s = Session::new();
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert_eq!(r["outlinedFonts"], json!([]), "{r}");
    assert_eq!(texts_and_paths(&s).0, 1, "{r}");
    let id = text_ids(&s)[0];
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    let doc = s.doc().unwrap().doc.clone();
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(NOTHING), "{e}");
    let st = s.doc().unwrap();
    assert!(std::sync::Arc::ptr_eq(&st.doc, &doc), "the document is intact");
    assert!(st.reopen.is_some(), "it can still be reopened later");
    assert_eq!(texts_and_paths(&s).0, 1);
}

#[test]
fn an_ai_read_from_its_editing_copy_has_nothing_to_turn_into_curves() {
    // A `.ai` whose page draws nothing and whose editing copy holds one story, "Hi": it opens from
    // its editing copy (its layers alone; with cropTo media, the copy alone in place of the page).
    let file = vectorcraft_testkit::ai::ai(&crate::cmd::fileio::tests_aiimport::typed_data(), "");
    let path = written("ai", "typed.ai", &file);
    for extra in [json!({}), json!({"cropTo": "media"})] {
        let mut s = Session::new();
        let mut p = json!({"path": path, "textAs": "outlinesMissing"});
        if let (Some(p), Value::Object(e)) = (p.as_object_mut(), extra.clone()) {
            p.extend(e);
        }
        let r = s.execute("document.open", &p).unwrap();
        assert_eq!(r["outlinedFonts"], json!([]), "{extra}: {r}");
        assert_eq!(texts_and_paths(&s).0, 1, "the type stays type: {extra}: {r}");
        // Reopening it with its missing fonts as curves would turn nothing into curves: refused,
        // the document, its history and its reopen state as they were.
        let doc = s.doc().unwrap().doc.clone();
        let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
        assert!(e.contains(NOTHING), "{extra}: {e}");
        assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().doc, &doc), "{extra}: the document is intact");
        assert!(s.doc().unwrap().reopen.is_some(), "{extra}");
        let layers: Vec<_> = s.doc().unwrap().doc.layers.iter().map(|l| l.name.clone().unwrap_or_default()).collect();
        assert_eq!(layers, ["Art"], "the editing copy's layers: {extra}");
        // The preference at outlines reads it the same way.
        s.execute("prefs.set", &json!({"key": "pdfMissingFonts", "value": "outlines"})).unwrap();
        if let Some(p) = p.as_object_mut() {
            p.remove("textAs");
        }
        let r = s.execute("document.open", &p).unwrap();
        assert_eq!(r["outlinedFonts"], json!([]), "{extra}: {r}");
        assert_eq!(texts_and_paths(&s).0, 1, "{extra}: {r}");
    }
}
