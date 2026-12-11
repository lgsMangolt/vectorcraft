use std::path::{Path, PathBuf};
use std::time::Instant;

use vectorcraft_engine::Session;
use vectorcraft_engine::cmd::findfiles::Rules;

use super::*;

fn frame(app: &mut VectorcraftApp) -> String {
    crate::tests_labels::painted_text(app, |app, ui| super::super::show(app, ui.ctx()))
}

/// A fresh temporary folder (canonical, as a search reports it).
fn folder(tag: &str) -> PathBuf {
    let dir = vectorcraft_testkit::temp_dir(&format!("missing-fonts-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    vectorcraft_engine::cmd::findfiles::plain(std::fs::canonicalize(&dir).unwrap())
}

/// An app that reads files and whose searches may go anywhere in `root`, on two threads.
fn app_for(root: &Path) -> VectorcraftApp {
    let mut app = VectorcraftApp::new(Session::new(), Default::default());
    app.services.read = Some(Box::new(|p: &str| std::fs::read(p).map_err(|e| e.to_string())));
    app.session.search_rules = Some(Rules { user_content: vec![root.to_path_buf()], ..Rules::default() });
    app.session.search_threads = Some(2);
    app
}

fn png() -> Vec<u8> {
    let mut out = vec![];
    image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 0, 0, 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

/// Save a new document with type in `font` at `path`, with a linked image that is then deleted
/// when `link`.
fn save_doc(app: &mut VectorcraftApp, path: &Path, font: &str, link: bool) {
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    let pic = path.with_extension("png");
    if link {
        std::fs::write(&pic, png()).unwrap();
        app.run("file.place", json!({"path": pic.to_string_lossy()})).unwrap();
    }
    app.run("text.create", json!({"x": 10, "y": 40, "text": "Type", "font": font})).unwrap();
    app.run("document.save", json!({"path": path.to_string_lossy()})).unwrap();
    if link {
        std::fs::remove_file(&pic).unwrap();
    }
    // Opened afresh by `open`: an open file would only come to the front (#3455).
    app.run("file.close", json!({})).unwrap();
}

fn open(app: &mut VectorcraftApp, path: &Path) {
    crate::io::open_path(app, &path.to_string_lossy()).unwrap();
}

/// How long a test waits for the dialog's search to end. The wait only ends a test whose search
/// never ends. A machine busy with other builds can hold a walker for seconds. It is shorter than a
/// search's default `maxSeconds` of 60, which would end a search that does not end by itself.
const WAIT: Duration = Duration::from_secs(30);

fn kind(app: &VectorcraftApp) -> Option<&str> {
    app.ui.dialog.as_ref().map(|d| d.kind.as_str())
}

#[test]
fn missing_fonts_are_asked_about_after_the_missing_links() {
    let root = folder("after-links");
    let mut app = app_for(&root);
    let doc = root.join("doc.vectorcraft");
    save_doc(&mut app, &doc, "No Such Font Family", true);
    open(&mut app, &doc);
    assert_eq!(kind(&app), Some(super::super::missing_links::KIND));
    super::super::cancel(&mut app);
    let d = app.ui.dialog.as_ref().expect("Missing Fonts after the linked files");
    assert_eq!((d.kind.as_str(), d.fields["fonts"][0]["family"].as_str()), (KIND, Some("No Such Font Family")));
    let text = frame(&mut app);
    for label in
        ["Missing Fonts", "No Such Font Family Regular", "These fonts aren't available. Their text shows in another font.", "Find Fonts", "Close"]
    {
        assert!(text.contains(label), "{label} in {text}");
    }
    assert!(!text.contains("Search Fonts Folder"), "no Fonts folder next to the document");
    assert!(!text.contains("Add Fonts") && !text.contains("Copy only fonts"), "no file found yet: {text}");
    assert_eq!(super::super::confirm(&mut app).err().as_deref(), Some("choose the font files to add"));
    assert_eq!(kind(&app), Some(KIND), "nothing to add: the dialog stays open");
    super::super::cancel(&mut app);
    assert!(app.ui.dialog.is_none());
}

#[test]
fn the_documents_fonts_folder_is_offered_and_searched_off_the_ui_thread() {
    let root = folder("package");
    let font = root.join("pkg").join("Fonts").join("sub").join("Findme.otf");
    std::fs::create_dir_all(font.parent().unwrap()).unwrap();
    std::fs::write(&font, vectorcraft_testkit::fonts::renamed("Findme Sans 3")).unwrap();
    let mut app = app_for(&root);
    let doc = root.join("pkg/doc.vectorcraft");
    save_doc(&mut app, &doc, "Findme Sans 3", false);
    open(&mut app, &doc);
    let next = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts at once: no links missing").str("fontsNextToDocument");
    assert_eq!(next, root.join("pkg").join("Fonts").to_string_lossy());
    assert!(frame(&mut app).contains("Search Fonts Folder"));
    app.ui.dialog.as_mut().unwrap().fields.insert("searchFolder".into(), json!(next));
    let r = super::super::confirm(&mut app).unwrap();
    assert!(matches!(r["state"].as_str(), Some("searching" | "done")), "{r}");
    assert_eq!(kind(&app), Some(KIND), "the dialog stays open while it searches");
    let until = Instant::now() + WAIT;
    while app.ui.dialog.as_ref().is_some_and(|d| d.str("state") == "searching") && Instant::now() < until {
        frame(&mut app);
        std::thread::sleep(Duration::from_millis(5));
    }
    let d = app.ui.dialog.as_ref().unwrap();
    assert_eq!((d.str("state"), &d.fields["found"][0]["files"]), ("done".to_string(), &json!([font])));
    assert_eq!(d.fields["chosen"], json!([font]), "the font's file is chosen");
    let text = frame(&mut app);
    for label in ["Findme.otf", "Copy only fonts you own or are licensed to install.", "Add Fonts"] {
        assert!(text.contains(label), "{label} in {text}");
    }
    // Adding needs VectorCraft's Fonts folder, which only the apps set.
    let e = super::super::confirm(&mut app).unwrap_err();
    assert!(e.contains("isn't set here"), "{e}");
    assert_eq!(kind(&app), Some(KIND));
}

/// Find Fonts opens Type › Find Font on the first missing font, to replace it, and the Missing
/// Fonts dialog doesn't come back for that open.
#[test]
fn find_fonts_opens_find_font_on_the_missing_font() {
    let root = folder("find-fonts");
    let mut app = app_for(&root);
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    app.run("text.create", json!({"x": 10, "y": 40, "text": "Here", "font": "Source Sans 3"})).unwrap();
    app.run("text.create", json!({"x": 10, "y": 80, "text": "Gone", "font": "Zz Missing Family"})).unwrap();
    let doc = root.join("doc.vectorcraft");
    app.run("document.save", json!({"path": doc.to_string_lossy()})).unwrap();
    // Opened afresh: an open file would only come to the front (#5369).
    app.run("file.close", json!({})).unwrap();
    open(&mut app, &doc);
    assert_eq!(kind(&app), Some(KIND));
    app.ui.dialog.as_mut().unwrap().fields.insert("discard".into(), json!(true));
    super::super::confirm(&mut app).unwrap();
    let d = app.ui.dialog.as_ref().expect("Find Font");
    assert_eq!(d.kind, "findFont");
    let fonts = app.session.execute("text.fonts", &json!({})).unwrap();
    let selected = d.fields["selected"].as_u64().unwrap() as usize;
    assert!(selected > 0 && fonts[selected]["family"] == "Zz Missing Family", "{selected} in {fonts}");
    // Find Font closed: no Missing Fonts dialog follows.
    app.ui.dialog = None;
    frame(&mut app);
    assert!(app.ui.dialog.is_none() && app.ui.pending_fonts.is_empty());
}

/// The dialog of a document in another tab: Find Fonts makes that document the active one, so
/// Find Font lists and replaces its fonts.
#[test]
fn find_fonts_works_on_the_dialog_s_own_document() {
    let root = folder("find-fonts-tab");
    let mut app = app_for(&root);
    let (a, b) = (root.join("a.vectorcraft"), root.join("b.vectorcraft"));
    save_doc(&mut app, &a, "Alpha Missing Family", false);
    save_doc(&mut app, &b, "Beta Missing Family", true);
    open(&mut app, &a);
    open(&mut app, &b);
    // B's linked files are asked about first; then A's fonts, with B the active tab.
    super::super::cancel(&mut app);
    let d = app.ui.dialog.as_mut().unwrap();
    assert_eq!(d.fields["fonts"][0]["family"], "Alpha Missing Family");
    assert_eq!(app.session.active().unwrap().path.as_deref(), Some(&*b.to_string_lossy()));
    app.ui.dialog.as_mut().unwrap().fields.insert("discard".into(), json!(true));
    super::super::confirm(&mut app).unwrap();
    assert_eq!(app.session.active().unwrap().path.as_deref(), Some(&*a.to_string_lossy()));
    let fonts = app.session.execute("text.fonts", &json!({})).unwrap();
    let selected = app.ui.dialog.as_ref().unwrap().fields["selected"].as_u64().unwrap() as usize;
    assert_eq!(fonts[selected]["family"], "Alpha Missing Family", "{fonts}");
}

#[test]
fn closing_the_dialog_stops_its_search() {
    let root = folder("stop");
    // Enough folders that the search usually still runs when the dialog closes.
    for a in 0..40 {
        for b in 0..40 {
            std::fs::create_dir_all(root.join(format!("f{a}/g{b}"))).unwrap();
        }
    }
    let mut app = app_for(&root);
    app.session.search_threads = Some(1);
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    app.run("text.create", json!({"x": 10, "y": 40, "text": "Gone", "font": "No Such Font Family"})).unwrap();
    app.run("ui.missingFontsDialog", json!({"folder": root})).unwrap();
    let id = app.ui.dialog_search.expect("the dialog's search");
    super::super::cancel(&mut app);
    assert!(app.ui.dialog.is_none() && app.ui.dialog_search.is_none());
    // Stopped by the close, unless the walker finished the folders first.
    let r = app.session.execute("text.findFontFiles", &json!({})).unwrap();
    assert_eq!(r["id"].as_u64(), Some(id), "{r}");
    match r["state"].as_str() {
        Some("stopped") => assert_eq!(r["stopped"], "stop", "{r}"),
        state => assert_eq!(state, Some("done"), "{r}"),
    }
    // Without missing fonts there is nothing to open.
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    assert_eq!(app.run("ui.missingFontsDialog", json!({})).err().as_deref(), Some("No fonts are missing in this document"));
}

#[test]
fn one_dialog_at_a_time_document_by_document() {
    let root = folder("queue");
    let mut app = app_for(&root);
    let (a, b) = (root.join("a.vectorcraft"), root.join("b.vectorcraft"));
    save_doc(&mut app, &a, "Alpha Missing Family", false);
    save_doc(&mut app, &b, "Beta Missing Family", true);
    open(&mut app, &a);
    let family = |app: &VectorcraftApp| app.ui.dialog.as_ref().and_then(|d| d.fields["fonts"][0]["family"].as_str().map(str::to_string));
    assert_eq!(family(&app).as_deref(), Some("Alpha Missing Family"));
    // The second document's linked files are asked about first; then each document's fonts.
    open(&mut app, &b);
    assert_eq!(kind(&app), Some(super::super::missing_links::KIND));
    super::super::cancel(&mut app);
    assert_eq!(family(&app).as_deref(), Some("Alpha Missing Family"));
    super::super::cancel(&mut app);
    assert_eq!(family(&app).as_deref(), Some("Beta Missing Family"));
    super::super::cancel(&mut app);
    assert!(app.ui.dialog.is_none());
    // A document closed before its turn is passed over.
    app.run("file.closeAll", json!({})).unwrap();
    open(&mut app, &a);
    open(&mut app, &b);
    let index = app.session.documents().iter().rposition(|d| d.path.as_deref() == Some(&*a.to_string_lossy())).unwrap();
    app.session.execute("file.close", &json!({"index": index})).unwrap();
    super::super::cancel(&mut app);
    assert_eq!(family(&app).as_deref(), Some("Beta Missing Family"));
}

/// Another dialog that takes the Missing Fonts dialog's place (Import PDF for a PDF dropped
/// with the document) hands the question back once it closes.
#[test]
fn the_question_comes_back_after_a_dialog_that_took_its_place() {
    let root = folder("replaced");
    let mut app = app_for(&root);
    let doc = root.join("a.vectorcraft");
    save_doc(&mut app, &doc, "Alpha Missing Family", false);
    let pdf = || {
        let page = || vectorcraft_testkit::pdf::PdfPage::new(100.0, 100.0, "0 g 0 0 10 10 re f");
        vectorcraft_testkit::pdf::pdf(&[page(), page()], None)
    };
    let opened = |name: &str, path: Option<String>, bytes: Vec<u8>| (crate::place::DropTarget::Open, (name.to_string(), path, bytes));
    let files = vec![opened("a.vectorcraft", Some(doc.to_string_lossy().into_owned()), std::fs::read(&doc).unwrap()), opened("b.pdf", None, pdf())];
    crate::place::drop_files(&mut app, files);
    assert_eq!(kind(&app), Some(super::super::import_pdf::KIND));
    super::super::cancel(&mut app);
    let family = |app: &VectorcraftApp| app.ui.dialog.as_ref().filter(|d| d.kind == KIND).map(|d| d.fields["fonts"][0]["family"].clone());
    assert_eq!(family(&app), Some(json!("Alpha Missing Family")));
    // The same when a frame drew the other dialog before it closed.
    crate::io::open_bytes(&mut app, "c.pdf", &pdf(), None).unwrap();
    assert_eq!(kind(&app), Some(super::super::import_pdf::KIND));
    frame(&mut app);
    super::super::cancel(&mut app);
    assert_eq!(family(&app), Some(json!("Alpha Missing Family")));
    // Closed by Cancel, or by Escape (which empties the dialog slot), it stays closed.
    super::super::cancel(&mut app);
    frame(&mut app);
    assert!(app.ui.dialog.is_none() && app.ui.pending_fonts.is_empty());
    app.run("ui.missingFontsDialog", json!({})).unwrap();
    app.ui.dialog = None;
    frame(&mut app);
    assert!(app.ui.dialog.is_none() && app.ui.pending_fonts.is_empty());
}

/// Type in a CSS generic family (`sans-serif`, the default font of SVG files from some editors)
/// opens without the question.
#[test]
fn generic_families_are_not_asked_about() {
    let mut app = app_for(&folder("generic"));
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text x="10" y="40" font-family="sans-serif">A</text></svg>"#;
    crate::io::open_bytes(&mut app, "generic.svg", svg.as_bytes(), None).unwrap();
    let listed = app.session.execute("text.fonts", &json!({})).unwrap();
    assert!(listed.as_array().unwrap().iter().any(|f| f["family"] == "sans-serif"), "{listed}");
    frame(&mut app);
    assert!(app.ui.dialog.is_none() && app.ui.pending_fonts.is_empty());
}

/// A `searchFolder` whose search doesn't start is dropped from the dialog: OK doesn't try it
/// again.
#[test]
fn a_search_folder_that_fails_is_not_tried_again() {
    let root = folder("retry");
    let mut app = app_for(&root);
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    app.run("text.create", json!({"x": 10, "y": 40, "text": "Gone", "font": "No Such Font Family"})).unwrap();
    app.run("ui.missingFontsDialog", json!({})).unwrap();
    app.ui.dialog.as_mut().unwrap().fields.insert("searchFolder".into(), json!("relative/folder"));
    let e = super::super::confirm(&mut app).unwrap_err();
    assert!(e.contains("absolute"), "{e}");
    assert!(!app.ui.dialog.as_ref().unwrap().fields.contains_key("searchFolder"));
    assert_eq!(super::super::confirm(&mut app).err().as_deref(), Some("choose the font files to add"));
}

/// Opening a file that is already open only brings its tab to the front: Missing Fonts, closed
/// once, is not asked again (#5369).
#[test]
fn reopening_an_open_document_does_not_ask_about_its_fonts_again() {
    let root = folder("reopen");
    let mut app = app_for(&root);
    let doc = root.join("doc.vectorcraft");
    save_doc(&mut app, &doc, "No Such Font Family", false);
    open(&mut app, &doc);
    assert_eq!(kind(&app), Some(KIND));
    super::super::cancel(&mut app);
    app.run("file.new", json!({})).unwrap();
    open(&mut app, &doc);
    frame(&mut app);
    assert_eq!((app.session.documents().len(), app.session.active_index()), (2, Some(0)));
    assert_eq!(kind(&app), None);
}

/// A placed document that Links › Edit Original opens asks about its fonts, as File › Open does.
#[test]
fn edit_original_asks_about_the_placed_documents_fonts() {
    let root = folder("edit-original");
    let mut app = app_for(&root);
    let badge = root.join("badge.vectorcraft");
    save_doc(&mut app, &badge, "Badge Missing Family", false);
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    app.run("file.place", json!({"path": badge.to_string_lossy(), "link": true})).unwrap();
    let tabs = app.session.documents().len();
    app.run("links.editOriginal", json!({})).unwrap();
    assert_eq!(app.session.documents().len(), tabs + 1);
    let d = app.ui.dialog.as_ref().expect("Missing Fonts for the document opened");
    assert_eq!((d.kind.as_str(), d.fields["fonts"][0]["family"].as_str()), (KIND, Some("Badge Missing Family")));
}

/// A search leaves out the fonts that became available: the files it found go with their fonts
/// by name, and a file the user unchecked stays unchecked as the search goes on.
#[test]
fn files_go_with_their_fonts_by_name() {
    let (a, b) = (json!({"family": "A Sans", "style": "Regular"}), json!({"family": "B Sans", "style": "Bold"}));
    let mut d = Dialog::new(KIND, json!({"fonts": [a, b], "chosen": []}));
    update(&mut d, &json!({"state": "searching", "fonts": [{"family": "B Sans", "style": "Bold", "files": ["/f/b.otf"]}]}));
    let found = d.fields["found"].as_array().unwrap().clone();
    assert!(files_for(&found, &a).is_empty());
    assert_eq!(files_for(&found, &b), [json!("/f/b.otf")]);
    assert_eq!(d.fields["chosen"], json!(["/f/b.otf"]));
    d.fields.insert("chosen".into(), json!([]));
    update(&mut d, &json!({"state": "done", "fonts": [{"family": "B Sans", "style": "Bold", "files": ["/f/b.otf", "/g/b.otf"]}]}));
    assert_eq!((d.str("state"), &d.fields["chosen"]), ("done".to_string(), &json!([])));
}

/// A folder search's counts use the forms the language's plural rule picks for each count.
#[test]
fn search_counts_use_each_count_form() {
    let mut app = VectorcraftApp::new(Session::new(), Default::default());
    let mut progress_text = |code: &str, n: u64| {
        crate::i18n::set_current(crate::i18n::Lang::from_code(code).unwrap());
        let d = Dialog::new(KIND, json!({"state": "done", "searched": {"folders": n, "files": n}, "unreadable": n}));
        let text = crate::tests_labels::painted_text(&mut app, |_, ui| progress(ui, &d));
        crate::i18n::set_current(crate::i18n::Lang::EN);
        text
    };
    let text = progress_text("en", 1);
    assert!(text.contains("1 folder and 1 file searched") && text.contains("1 folder or file couldn't be read"), "{text}");
    for (n, searched, unreadable) in [
        (1, "Prohledáno: 1 složka, 1 soubor", "Nepodařilo se přečíst 1 složku nebo soubor"),
        (2, "Prohledáno: 2 složky, 2 soubory", "Nepodařilo se přečíst 2 složky nebo soubory"),
        (5, "Prohledáno: 5 složek, 5 souborů", "Nepodařilo se přečíst 5 složek nebo souborů"),
    ] {
        let text = progress_text("cs", n);
        assert!(text.contains(searched) && text.contains(unreadable), "{n}: {text}");
    }
}

#[test]
fn the_web_says_how_many_fonts_are_missing() {
    let mut app = VectorcraftApp::new(Session::new(), Default::default());
    app.run("file.new", json!({"width": 400, "height": 300})).unwrap();
    app.run("text.create", json!({"x": 10, "y": 40, "text": "Gone", "font": "No Such Font Family"})).unwrap();
    after_open_for(&mut app, &json!({}), true);
    assert_eq!(app.ui.status, "1 font isn't available here: its text shows in another font");
    assert!(app.ui.pending_fonts.is_empty());
    // The open's notes stay on show.
    app.ui.status = "Opened with 1 note: fonts".into();
    after_open_for(&mut app, &json!({"warnings": ["fonts"]}), true);
    assert_eq!(app.ui.status, "Opened with 1 note: fonts");
}

/// A one-page PDF at `root`/`name` with text in Source Sans 9, a font no machine has and that the
/// file carries.
fn missing_font_pdf(root: &Path, name: &str) -> PathBuf {
    use vectorcraft_testkit::pdf::{font_page, missing_font_pdf};
    let path = root.join(name);
    std::fs::write(&path, missing_font_pdf(vec![font_page(300.0, 200.0, "Gagaku")], None)).unwrap();
    path
}

/// How many text objects the active document holds.
fn texts(app: &VectorcraftApp) -> usize {
    let mut n = 0;
    app.session.active().unwrap().doc.walk(|node| n += usize::from(matches!(node.kind, vectorcraft_doc::NodeKind::Text(_))));
    n
}

fn set(app: &mut VectorcraftApp, key: &str, v: Value) {
    app.ui.dialog.as_mut().unwrap().fields.insert(key.into(), v);
}

/// The Missing Fonts dialog's question about curves, as the dialog paints it.
const CURVES_QUESTION: &str = "Missing fonts: open their text as curves? It then prints exactly like the PDF, but can't be edited as text.";

#[test]
fn a_pdf_with_a_missing_font_offers_curves() {
    let root = folder("curves");
    let mut app = app_for(&root);
    let pdf = missing_font_pdf(&root, "missing.pdf");
    open(&mut app, &pdf);
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!((&d.fields["curves"], &d.fields["remember"]), (&json!(true), &json!(false)));
    assert_eq!(d.fields["fonts"][0]["family"], "Source Sans 9");
    let text = frame(&mut app);
    for label in [CURVES_QUESTION, "Open as Curves", "Keep as Text", "Remember my choice", "Source Sans 9"] {
        assert!(text.contains(label), "{label} in {text}");
    }
    assert_eq!(texts(&app), 1);
    let uid = app.session.active().unwrap().uid;
    // Edited since it opened: the reopen is refused, and the dialog stays with its choice.
    let mut id = 0;
    app.session.active().unwrap().doc.walk(|n| {
        if matches!(n.kind, vectorcraft_doc::NodeKind::Text(_)) {
            id = n.id.0;
        }
    });
    app.run("object.move", json!({"ids": [id], "dx": 10, "dy": 0})).unwrap();
    set(&mut app, "answer", json!("curves"));
    let e = super::super::confirm(&mut app).unwrap_err();
    assert!(e.contains("the document changed since it opened"), "{e}");
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("the dialog stays");
    assert_eq!(d.fields["curves"], true);
    assert!(!d.fields.contains_key("answer"), "the answer is not tried again");
    // An answer the dialog doesn't know is refused.
    set(&mut app, "answer", json!("maybe"));
    assert_eq!(super::super::confirm(&mut app).unwrap_err(), "answer must be curves or text");
    app.run("edit.undo", json!({})).unwrap();
    // Open as Curves: the same tab, its missing text now curves, and nothing left to ask about.
    set(&mut app, "answer", json!("curves"));
    super::super::confirm(&mut app).unwrap();
    assert_eq!(texts(&app), 0, "the missing text is curves");
    assert_eq!((app.session.active().unwrap().uid, app.session.documents().len()), (uid, 1));
    assert_eq!(app.ui.status, "Text in 1 missing font is now curves");
    assert!(app.ui.dialog.is_none() && app.ui.pending_fonts.is_empty());
    assert_eq!(app.session.prefs.pdf_missing_fonts, "ask", "not remembered");
}

#[test]
fn keep_as_text_with_remember_stops_asking() {
    let root = folder("keep-text");
    let mut app = app_for(&root);
    let pdf = missing_font_pdf(&root, "missing.pdf");
    open(&mut app, &pdf);
    let before = app.session.active().unwrap().doc.clone();
    set(&mut app, "answer", json!("text"));
    set(&mut app, "remember", json!(true));
    super::super::confirm(&mut app).unwrap();
    assert_eq!(app.run("prefs.get", json!({"key": "pdfMissingFonts"})).unwrap(), "text");
    assert!(std::sync::Arc::ptr_eq(&app.session.active().unwrap().doc, &before), "the document is intact");
    // The fonts are still missing: their list stays, without the choice.
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("the list stays");
    assert_eq!((&d.fields["curves"], &d.fields["fonts"][0]["family"]), (&json!(false), &json!("Source Sans 9")));
    let text = frame(&mut app);
    assert!(!text.contains("Open as Curves") && !text.contains(CURVES_QUESTION), "{text}");
    super::super::cancel(&mut app);
    // Opened again: the list, without the choice.
    app.run("file.close", json!({})).unwrap();
    open(&mut app, &pdf);
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!((&d.fields["curves"], &d.fields["fonts"][0]["family"]), (&json!(false), &json!("Source Sans 9")));
    assert_eq!(texts(&app), 1);
}

#[test]
fn remember_curves_opens_the_next_one_as_curves() {
    let root = folder("remember-curves");
    let mut app = app_for(&root);
    let pdf = missing_font_pdf(&root, "missing.pdf");
    open(&mut app, &pdf);
    set(&mut app, "answer", json!("curves"));
    set(&mut app, "remember", json!(true));
    super::super::confirm(&mut app).unwrap();
    assert_eq!(app.run("prefs.get", json!({"key": "pdfMissingFonts"})).unwrap(), "outlines");
    assert_eq!(texts(&app), 0);
    assert!(app.ui.dialog.is_none());
    // Opened again: curves at once, nothing missing, nothing asked.
    app.run("file.close", json!({})).unwrap();
    open(&mut app, &pdf);
    frame(&mut app);
    assert_eq!(texts(&app), 0);
    assert!(app.ui.dialog.is_none() && app.ui.pending_fonts.is_empty());
}

/// An SVG can't be read again with its fonts as curves: its Missing Fonts dialog has no choice.
#[test]
fn a_document_that_cannot_be_reopened_gets_no_choice() {
    let root = folder("svg-no-choice");
    let mut app = app_for(&root);
    let svg = root.join("art.svg");
    let text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text x="10" y="50" font-family="Source Sans 9">Hi</text></svg>"#;
    std::fs::write(&svg, text).unwrap();
    open(&mut app, &svg);
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!(d.fields["curves"], false);
    let text = frame(&mut app);
    assert!(!text.contains("Open as Curves") && !text.contains(CURVES_QUESTION), "{text}");
}

/// A PDF whose missing font isn't in the file: reopening it would turn nothing into curves, so
/// its Missing Fonts dialog has no choice.
#[test]
fn a_pdf_whose_missing_font_is_not_in_the_file_gets_no_choice() {
    let root = folder("unembedded-no-choice");
    let mut app = app_for(&root);
    let pdf = root.join("plain.pdf");
    let resources = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /NoSuchFontAtAll /Encoding /WinAnsiEncoding >> >>".to_string();
    let page = vectorcraft_testkit::pdf::PdfPage {
        resources,
        ..vectorcraft_testkit::pdf::PdfPage::new(300.0, 200.0, "BT /F1 24 Tf 10 50 Td (Plain) Tj ET")
    };
    std::fs::write(&pdf, vectorcraft_testkit::pdf::pdf(&[page], None)).unwrap();
    open(&mut app, &pdf);
    assert!(app.session.active().unwrap().reopen.is_none());
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!(d.fields["curves"], false);
    let text = frame(&mut app);
    assert!(!text.contains("Open as Curves") && !text.contains(CURVES_QUESTION), "{text}");
}

/// A `.ai` read from its editing copy keeps its type as type: no choice either.
#[test]
fn an_ai_read_from_its_editing_copy_gets_no_choice() {
    let root = folder("ai-no-choice");
    let mut app = app_for(&root);
    let ai = root.join("typed.ai");
    std::fs::write(&ai, vectorcraft_testkit::ai::ai(&vectorcraft_testkit::ai::typed_data_in("ZzMissingFamily-Regular"), "")).unwrap();
    open(&mut app, &ai);
    assert_eq!(texts(&app), 1, "read from its editing copy");
    assert!(app.session.active().unwrap().reopen.is_none());
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!(d.fields["curves"], false);
}

/// A PDF that carries editing data, read from it with its type as type, whose page draws text in
/// a missing font that the file carries, is offered curves: the reopen reads its PDF part.
#[test]
fn a_pdf_read_from_its_editing_copy_with_a_missing_font_it_carries_offers_curves() {
    let root = folder("pdf-editing-choice");
    let mut app = app_for(&root);
    let pdf = root.join("client.pdf");
    let data = vectorcraft_testkit::ai::typed_data_in("ZzMissingFamily-Regular");
    std::fs::write(&pdf, vectorcraft_testkit::ai::pdf_with_font(&data, "Gagaku", "SourceSans9-Regular", &vectorcraft_testkit::pdf::missing_font()))
        .unwrap();
    open(&mut app, &pdf);
    assert_eq!(texts(&app), 1, "read from its editing copy");
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!(d.fields["curves"], true);
    set(&mut app, "answer", json!("curves"));
    super::super::confirm(&mut app).unwrap();
    assert_eq!(texts(&app), 0, "its PDF part, the missing font as curves");
}

/// Opened again after an edit (`ui.missingFontsDialog`, as Find in Folder… does), the dialog no
/// longer offers curves: the reopen would be refused.
#[test]
fn the_dialog_opened_again_after_an_edit_offers_no_curves() {
    let root = folder("edited-no-choice");
    let mut app = app_for(&root);
    let pdf = missing_font_pdf(&root, "missing.pdf");
    open(&mut app, &pdf);
    assert_eq!(app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts").fields["curves"], true);
    super::super::cancel(&mut app);
    let mut id = 0;
    app.session.active().unwrap().doc.walk(|n| {
        if matches!(n.kind, vectorcraft_doc::NodeKind::Text(_)) {
            id = n.id.0;
        }
    });
    app.run("object.move", json!({"ids": [id], "dx": 10, "dy": 0})).unwrap();
    app.run("ui.missingFontsDialog", json!({})).unwrap();
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts");
    assert_eq!(d.fields["curves"], false);
    // Undone: the document is as it opened again, and the choice comes back.
    app.run("edit.undo", json!({})).unwrap();
    super::super::cancel(&mut app);
    app.run("ui.missingFontsDialog", json!({})).unwrap();
    assert_eq!(app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("Missing Fonts").fields["curves"], true);
}

/// A reopen refused for a reason that asking again wouldn't change (the file no longer has text in
/// a missing font it carries) leaves the dialog without the choice, the error said.
#[test]
fn a_refusal_that_would_come_again_stops_offering_curves() {
    let root = folder("refused-no-choice");
    let mut app = app_for(&root);
    let pdf = missing_font_pdf(&root, "missing.pdf");
    open(&mut app, &pdf);
    // Saved again elsewhere, now with a font that is installed here.
    let installed = vectorcraft_testkit::pdf::font_pdf(
        vec![vectorcraft_testkit::pdf::font_page(300.0, 200.0, "Gagaku")],
        None,
        "SourceSans3-Regular",
        &vectorcraft_testkit::pdf::source_sans(),
    );
    std::fs::write(&pdf, installed).unwrap();
    set(&mut app, "answer", json!("curves"));
    let e = super::super::confirm(&mut app).unwrap_err();
    assert!(e.contains("there is no text in a missing font that the file carries to turn into curves"), "{e}");
    let d = app.ui.dialog.as_ref().filter(|d| d.kind == KIND).expect("the list stays");
    assert_eq!((&d.fields["curves"], &d.fields["fonts"][0]["family"]), (&json!(false), &json!("Source Sans 9")));
    assert!(app.ui.status.contains("there is no text in a missing font"), "{}", app.ui.status);
    assert_eq!(texts(&app), 1, "the document is as it opened");
}
