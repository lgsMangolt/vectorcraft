//! A PDF whose fonts are missing here opens with that text as curves: Preferences › File Handling ›
//! PDF With Missing Fonts, the `outlinedFonts` of `document.open`, and `file.reopenAsCurves`.

use std::path::PathBuf;

use serde_json::{Value, json};
use vectorcraft_doc::NodeKind;
use vectorcraft_testkit::pdf::{PdfPage, font_page as page, font_pdf, missing_font_pdf, source_sans};

use crate::*;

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

    let only = NOT_REOPENABLE;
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
/// Why `file.reopenAsCurves` refuses a document it can't read again with text as curves.
const NOT_REOPENABLE: &str =
    "only a PDF, .ai or .ait file just opened from disk with text in a missing font that it carries can be reopened with its missing fonts as curves";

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
    assert!(e.contains(NOT_REOPENABLE), "{e}");
    assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().doc, &doc), "the document is intact");
    assert_eq!(texts_and_paths(&s).0, 1);
    assert!(!s.doc().unwrap().is_dirty());
}

#[test]
fn reopen_as_curves_leaves_a_pdf_whose_fonts_are_installed_alone() {
    // Source Sans 3 under its own name: the font is available here, so nothing becomes curves.
    let pdf = font_pdf(vec![page(300.0, 200.0, "Gagaku")], None, "SourceSans3-Regular", &source_sans());
    let path = written("installed", "installed.pdf", &pdf);
    let mut s = Session::new();
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert_eq!(r["outlinedFonts"], json!([]), "{r}");
    assert_eq!(texts_and_paths(&s).0, 1, "{r}");
    let id = text_ids(&s)[0];
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    let doc = s.doc().unwrap().doc.clone();
    // Nothing would become curves: it isn't offered to be reopened.
    assert!(s.doc().unwrap().reopen.is_none());
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(NOT_REOPENABLE), "{e}");
    let st = s.doc().unwrap();
    assert!(std::sync::Arc::ptr_eq(&st.doc, &doc), "the document is intact");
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
        // Reopening it with its missing fonts as curves would turn nothing into curves: it can't
        // be reopened, and the document and its history are as they were.
        assert!(s.doc().unwrap().reopen.is_none(), "{extra}");
        let doc = s.doc().unwrap().doc.clone();
        let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
        assert!(e.contains(NOT_REOPENABLE), "{extra}: {e}");
        assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().doc, &doc), "{extra}: the document is intact");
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

/// A page `w` × `h` pt with `text` in the Type 1 font `NoSuchFontAtAll`, which the file doesn't
/// carry (no `FontFile` in a font descriptor).
fn unembedded_font_pdf(text: &str) -> Vec<u8> {
    let resources = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /NoSuchFontAtAll /Encoding /WinAnsiEncoding >> >>".to_string();
    let content = format!("BT /F1 24 Tf 10 50 Td ({text}) Tj ET");
    vectorcraft_testkit::pdf::pdf(&[PdfPage { resources, ..PdfPage::new(300.0, 200.0, &content) }], None)
}

#[test]
fn a_pdf_whose_missing_font_is_not_in_the_file_cannot_be_reopened_as_curves() {
    let path = written("unembedded", "plain.pdf", &unembedded_font_pdf("Plain"));
    let mut s = Session::new();
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert!(r["warnings"].to_string().contains("fallback font"), "the font is missing here: {r}");
    assert!(s.doc().unwrap().reopen.is_none(), "nothing in it would become curves");
    let doc = s.doc().unwrap().doc.clone();
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(NOT_REOPENABLE), "{e}");
    assert!(std::sync::Arc::ptr_eq(&s.doc().unwrap().doc, &doc), "the document is intact");
}

#[test]
fn reopen_as_curves_ends_when_the_file_no_longer_has_text_to_turn_into_curves() {
    let path = written("changed-on-disk", "missing.pdf", &missing_font_pdf(vec![page(300.0, 200.0, "Gagaku")], None));
    let mut s = Session::new();
    s.execute("document.open", &json!({"path": path})).unwrap();
    assert!(s.doc().unwrap().reopen.is_some());
    // The file is saved again elsewhere, now with a font that is installed here.
    std::fs::write(&path, font_pdf(vec![page(300.0, 200.0, "Gagaku")], None, "SourceSans3-Regular", &source_sans())).unwrap();
    let doc = s.doc().unwrap().doc.clone();
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(NOTHING), "{e}");
    let st = s.doc().unwrap();
    assert!(std::sync::Arc::ptr_eq(&st.doc, &doc), "the document is intact");
    // Asking again would get the same answer: it is no longer offered.
    assert!(st.reopen.is_none());
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(NOT_REOPENABLE), "{e}");
}

#[test]
fn revert_follows_pdf_missing_fonts() {
    let path = written("revert", "missing.pdf", &missing_font_pdf(vec![page(300.0, 200.0, "Gagaku")], None));
    let mut s = Session::new();
    s.execute("prefs.set", &json!({"key": "pdfMissingFonts", "value": "outlines"})).unwrap();
    s.execute("document.open", &json!({"path": path})).unwrap();
    let opened = texts_and_paths(&s);
    assert_eq!(opened.0, 0, "opened as curves");
    assert!(opened.1 > 0);
    // An edit, then File › Revert: the file read again as it opened, its missing font as curves.
    let mut id = None;
    s.doc().unwrap().doc.walk(|n| {
        if id.is_none() && matches!(n.kind, NodeKind::Path { .. } | NodeKind::Compound { .. }) {
            id = Some(n.id.0);
        }
    });
    s.execute("object.move", &json!({"ids": [id.unwrap()], "dx": 10, "dy": 0})).unwrap();
    assert!(s.doc().unwrap().is_dirty());
    s.execute("file.revert", &json!({})).unwrap();
    assert_eq!(texts_and_paths(&s), opened, "still curves");
    assert!(!s.doc().unwrap().is_dirty());
}

/// Why a PDF that carries a `.ai`'s editing data opened from its PDF part: its missing fonts
/// became curves.
const LAYERS_LEFT_OUT: &str =
    "this file's layers (its editing data) weren't read: its PDF part opened instead, with the text in its missing fonts as curves";

/// A PDF saved with a `.ai`'s editing data (one layer, "Art", holding the story "Hi"), whose page
/// draws "Gagaku" in the TrueType font `program` named `name`, which the file carries.
fn pdf_with_editing_data(name: &str, program: &[u8]) -> Vec<u8> {
    vectorcraft_testkit::ai::pdf_with_font(&crate::cmd::fileio::tests_aiimport::typed_data(), "Gagaku", name, program)
}

/// The names of the active document's layers.
fn layer_names(s: &Session) -> Vec<String> {
    s.doc().unwrap().doc.layers.iter().map(|l| l.name.clone().unwrap_or_default()).collect()
}

#[test]
fn a_pdf_with_editing_data_opens_its_missing_fonts_as_curves() {
    let path = written("editing-pdf", "client.pdf", &pdf_with_editing_data("SourceSans9-Regular", &vectorcraft_testkit::pdf::missing_font()));
    let mut s = Session::new();
    // As text: from its editing copy, as before.
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert_eq!(r["outlinedFonts"], json!([]), "{r}");
    assert_eq!(layer_names(&s), ["Art"], "{r}");
    assert_eq!(texts_and_paths(&s).0, 1, "{r}");
    assert!(!r["warnings"].to_string().contains(LAYERS_LEFT_OUT), "{r}");
    // With outlinesMissing, given or by the preference: its PDF part, the missing font as curves.
    let curves = |s: &mut Session, p: Value| {
        let r = s.execute("document.open", &p).unwrap();
        assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]), "{p}: {r}");
        assert!(r["warnings"].as_array().unwrap().iter().any(|w| w == LAYERS_LEFT_OUT), "{p}: {r}");
        assert_ne!(layer_names(s), ["Art"], "{p}: not its editing copy's layers");
        let (texts, paths) = texts_and_paths(s);
        assert_eq!(texts, 0, "{p}: {r}");
        assert!(paths > 0, "{p}: the glyphs are curves");
    };
    curves(&mut s, json!({"path": path, "textAs": "outlinesMissing"}));
    s.execute("prefs.set", &json!({"key": "pdfMissingFonts", "value": "outlines"})).unwrap();
    curves(&mut s, json!({"path": path}));
}

#[test]
fn a_pdf_with_editing_data_and_no_missing_font_reads_its_editing_copy() {
    let path = written("editing-installed", "client.pdf", &pdf_with_editing_data("SourceSans3-Regular", &source_sans()));
    let mut s = Session::new();
    for text_as in ["outlinesMissing", "text"] {
        let r = s.execute("document.open", &json!({"path": path, "textAs": text_as})).unwrap();
        assert_eq!(r["outlinedFonts"], json!([]), "{text_as}: {r}");
        assert_eq!(layer_names(&s), ["Art"], "{text_as}: {r}");
        assert_eq!(texts_and_paths(&s).0, 1, "{text_as}: {r}");
        assert!(!r["warnings"].to_string().contains(LAYERS_LEFT_OUT), "{text_as}: {r}");
        assert!(s.doc().unwrap().reopen.is_none(), "{text_as}: nothing would become curves");
    }
}

/// What an export over the file it came from says when the document left something out.
fn refused_over_source(s: &mut Session, path: &str) -> String {
    s.execute("document.export", &json!({"path": path})).unwrap_err().to_string()
}

#[test]
fn a_pdf_opened_from_its_pdf_part_for_curves_is_not_written_over_unasked() {
    let file = pdf_with_editing_data("SourceSans9-Regular", &vectorcraft_testkit::pdf::missing_font());
    // Opened with its missing fonts as curves, or as text and then reopened so: either way its
    // layers (its editing data) weren't read, and writing over it would lose them.
    for reopened in [false, true] {
        let path = written(&format!("editing-loss-{reopened}"), "client.pdf", &file);
        let mut s = Session::new();
        if reopened {
            s.execute("document.open", &json!({"path": path})).unwrap();
            s.execute("file.reopenAsCurves", &json!({})).unwrap();
        } else {
            s.execute("document.open", &json!({"path": path, "textAs": "outlinesMissing"})).unwrap();
        }
        assert_eq!(texts_and_paths(&s).0, 0, "reopened {reopened}: as curves");
        let e = refused_over_source(&mut s, &path);
        assert!(e.contains("acknowledgeLoss") && e.contains(LAYERS_LEFT_OUT), "reopened {reopened}: {e}");
        assert_eq!(std::fs::read(&path).unwrap(), file, "reopened {reopened}");
        s.execute("document.export", &json!({"path": path, "acknowledgeLoss": true})).unwrap();
        assert_ne!(std::fs::read(&path).unwrap(), file, "reopened {reopened}");
    }
}

#[test]
fn an_ai_whose_layers_cant_be_read_is_not_offered_curves() {
    // A `.ai` whose editing data can't be decompressed opens from its PDF part, its type as type;
    // reopened as curves it would read the same (a `.ai` keeps its editing copy's way), so it
    // can't be.
    let file =
        vectorcraft_testkit::ai::pdf_with_font(b"%AI12_CompressedDataxx", "Gagaku", "SourceSans9-Regular", &vectorcraft_testkit::pdf::missing_font());
    let path = written("ai-unread", "art.ai", &file);
    let mut s = Session::new();
    let r = s.execute("document.open", &json!({"path": path})).unwrap();
    assert!(r["warnings"].to_string().contains("layers weren't read"), "{r}");
    assert!(texts_and_paths(&s).0 > 0, "its type as type: {r}");
    assert!(s.doc().unwrap().reopen.is_none(), "{r}");
    let e = s.execute("file.reopenAsCurves", &json!({})).unwrap_err().to_string();
    assert!(e.contains(NOT_REOPENABLE), "{e}");
}

#[test]
fn a_pdf_with_editing_data_opened_as_text_can_be_reopened_as_curves() {
    let path = written("editing-reopen", "client.pdf", &pdf_with_editing_data("SourceSans9-Regular", &vectorcraft_testkit::pdf::missing_font()));
    // At Ask (the default) and as text given, on the trim box: its layers alone, the PDF part not
    // imported. On the media box its layers are read with its PDF part, whose art (another text)
    // they don't match: it opens from its PDF part, its type as type.
    for (extra, copy) in [(json!({}), true), (json!({"textAs": "text"}), true), (json!({"cropTo": "media"}), false)] {
        let mut p = json!({"path": path});
        if let (Some(p), Value::Object(e)) = (p.as_object_mut(), extra.clone()) {
            p.extend(e);
        }
        let mut s = Session::new();
        let r = s.execute("document.open", &p).unwrap();
        assert_eq!(layer_names(&s) == ["Art"], copy, "{extra}: its editing copy: {r}");
        assert!(texts_and_paths(&s).0 > 0, "{extra}: as text: {r}");
        assert!(s.doc().unwrap().reopen.is_some(), "{extra}: its missing font could become curves: {r}");
        let r = s.execute("file.reopenAsCurves", &json!({})).unwrap();
        assert_eq!(r["outlinedFonts"], json!(["Source Sans 9"]), "{extra}: {r}");
        assert!(r["warnings"].as_array().unwrap().iter().any(|w| w == LAYERS_LEFT_OUT), "{extra}: {r}");
        assert_eq!(texts_and_paths(&s).0, 0, "{extra}: {r}");
    }
}
