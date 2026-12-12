//! Print Preview: the large window opened from the Print dialog and from File › Print Preview…,
//! what Close and Escape do, each slot's art, page and problems, the sheet tabs and keys, the
//! summary line and the fields `ui.dialog.set` reaches.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use vectorcraft_engine::Session;

use super::print_preview::KIND;
use crate::print::{PrintJob, PrintService, Printer};
use crate::state::Dialog;
use crate::{Services, VectorcraftApp, theme};

/// What the mock service was sent: (printer, PDF).
type Jobs = Rc<RefCell<Vec<(Option<String>, Vec<u8>)>>>;

struct MockPrint(Jobs);

impl PrintService for MockPrint {
    fn printers(&mut self) -> Vec<Printer> {
        vec![Printer { name: "Office".into(), default: false }, Printer { name: "Proofer".into(), default: true }]
    }

    fn print(&mut self, job: &PrintJob) -> Result<String, String> {
        self.0.borrow_mut().push((job.printer.map(str::to_string), job.pdf.to_vec()));
        Ok(format!("Sent to {}", job.printer.unwrap_or("the default printer")))
    }
}

/// An app with `n` 120 × 90 artboards and a rectangle, printing through the mock.
fn app(n: u32) -> (VectorcraftApp, Jobs) {
    sized_app(n, 120, 90)
}

/// An app with `n` artboards `width` × `height` pt and a rectangle, printing through the mock.
fn sized_app(n: u32, width: u32, height: u32) -> (VectorcraftApp, Jobs) {
    let jobs = Jobs::default();
    let services = Services { print: Some(Box::new(MockPrint(jobs.clone()))), ..Default::default() };
    let mut app = VectorcraftApp::new(Session::new(), services);
    app.run("file.new", json!({"width": width, "height": height, "artboards": n})).unwrap();
    app.run("shape.rectangle", json!({"x": 10, "y": 10, "width": 50, "height": 40})).unwrap();
    (app, jobs)
}

const SCREEN: egui::Vec2 = egui::vec2(1400.0, 900.0);

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    ctx
}

/// One frame of the dialogs (after the app's keys, as the app runs them) with `events`.
fn frame_on(ctx: &egui::Context, app: &mut VectorcraftApp, events: Vec<egui::Event>) {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        crate::shortcuts::handle(app, ui.ctx());
        super::show(app, ui.ctx());
    });
    out.textures_delta.clear();
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

fn dialog(app: &mut VectorcraftApp) -> &mut Dialog {
    app.ui.dialog.as_mut().expect("a dialog is open")
}

fn kind(app: &VectorcraftApp) -> Option<&str> {
    app.ui.dialog.as_ref().map(|d| d.kind.as_str())
}

/// `ui.dialog.set` as the control channel runs it.
fn dialog_set(app: &mut VectorcraftApp, field: &str, value: Value) {
    let ctx = egui::Context::default();
    let (req, _) = crate::control::ControlRequest::new("ui.dialog.set", json!({"field": field, "value": value}));
    let crate::control::Outcome::Done(r) = crate::control::handle(app, &ctx, &req) else { panic!("not done") };
    assert_eq!(r["ok"], true, "ui.dialog.set {field}: {r}");
}

/// A kittest harness over the dialog layer, the size of [`SCREEN`].
fn harness(app: VectorcraftApp) -> egui_kittest::Harness<'static, VectorcraftApp> {
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(SCREEN).build_ui_state(
        move |ui, app: &mut VectorcraftApp| {
            if !std::mem::replace(&mut fonts, true) {
                theme::install_fonts(ui.ctx());
                return;
            }
            super::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(3);
    h
}

#[test]
fn preview_opens_large_from_the_print_dialog_and_esc_returns_the_fields() {
    let (mut app, _) = app(3);
    app.run("file.print", json!({})).unwrap();
    super::print_preview::open_from_print(dialog(&mut app));
    assert_eq!(kind(&app), Some(KIND));
    assert_eq!(super::DialogKind::of(KIND), Some(super::DialogKind::PrintPreview));
    let d = dialog(&mut app);
    assert_eq!((d.str("__from"), d.str("__tool"), d.str("__zoom")), ("print".into(), "select".into(), "page".into()), "no imposition: Selection");
    assert_eq!((d.fields["__selected"].clone(), d.fields["__undo"].clone()), (json!([]), json!([])));
    let ctx = context();
    frame_on(&ctx, &mut app, vec![]);
    let window = ctx.memory(|m| m.area_rect(egui::Id::unique("dialog-print-preview"))).expect("the window is shown");
    assert!(window.width() >= SCREEN.x - 2.0 * 24.0 - 1.0 && window.height() >= SCREEN.y - 2.0 * 24.0 - 1.0, "almost the whole app: {window:?}");
    dialog_set(&mut app, "imposition.columns", json!(2));
    frame_on(&ctx, &mut app, vec![]);
    frame_on(&ctx, &mut app, vec![key(egui::Key::Escape)]);
    assert_eq!(kind(&app), Some(super::print::KIND), "Escape goes back to the Print dialog");
    let d = dialog(&mut app);
    assert_eq!(d.fields["imposition"]["columns"], 2, "with the fields as the window left them");
    assert!(["__from", "__tool", "__zoom", "__selected", "__undo"].iter().all(|k| !d.fields.contains_key(*k)), "the window's own fields stay behind");
    assert!(app.session.active().unwrap().doc.print_setup.is_none(), "nothing is kept with the document yet");
    // The Print dialog's button opens it again, its tool now Imposition.
    super::print_preview::open_from_print(dialog(&mut app));
    assert_eq!(dialog(&mut app).str("__tool"), "impose");
}

#[test]
fn from_the_menu_close_saves_to_the_document() {
    let (mut app, jobs) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    assert_eq!(kind(&app), Some(KIND), "File › Print Preview… opens the window");
    assert_eq!((dialog(&mut app).str("__from"), dialog(&mut app).str("printer")), ("menu".into(), "Proofer".into()));
    dialog_set(&mut app, "copies", json!(3));
    let ctx = context();
    frame_on(&ctx, &mut app, vec![]);
    super::cancel(&mut app);
    assert!(app.ui.dialog.is_none(), "Close closes it");
    assert_eq!(app.session.active().unwrap().doc.print_setup.as_ref().unwrap()["copies"], 3, "and keeps the settings with the document");
    assert!(jobs.borrow().is_empty(), "without printing");
    // Print keeps them and prints, as the Print dialog does.
    app.run("ui.printPreview", json!({})).unwrap();
    assert_eq!(dialog(&mut app).fields["copies"], 3);
    dialog_set(&mut app, "printer", json!("Office"));
    let r = super::confirm(&mut app).unwrap();
    assert!(app.ui.dialog.is_none());
    assert_eq!((r["printed"].clone(), r["pages"].clone()), (json!(true), json!(9)));
    assert_eq!(jobs.borrow()[0].0.as_deref(), Some("Office"));
    assert_eq!(app.session.prefs.last_printer, "Office");
}

#[test]
fn each_slot_shows_its_page_and_missing_ones_say_so() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "imposition", json!({"columns": 2, "rows": 2, "fill": "custom", "pages": [1, 9, 2, 1]}));
    dialog_set(&mut app, "__tool", json!("impose"));
    crate::i18n::set_current(crate::i18n::Lang::from_code("pt-br").unwrap());
    let mut h = harness(app);
    let _ = h.get_by_label("Casa 1, página 1");
    let _ = h.get_by_label("Casa 2, página 9, erro: página não existe");
    let _ = h.get_by_label("Casa 3, página 2");
    // Selected slots say so.
    dialog(h.state_mut()).fields.insert("__selected".into(), json!([3]));
    h.run_steps(2);
    let _ = h.get_by_label("Casa 4, página 1, selecionada");
    h.check_accessibility();
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert_eq!(super::print_preview::slot_label(2, Some(9), true, false), "Slot 2, page 9, error: page doesn't exist");
    assert_eq!(super::print_preview::slot_label(5, None, false, false), "Slot 5, empty");
}

#[test]
fn art_textures_are_one_per_artboard_not_per_slot() {
    let art = |ctx: &egui::Context| ctx.tex_manager().read().allocated().filter(|(_, m)| m.name == super::print_preview::ART_TEXTURE).count();
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "imposition", json!({"columns": 2, "rows": 5}));
    let ctx = context();
    frame_on(&ctx, &mut app, vec![]);
    let settings = super::print::settings(dialog(&mut app));
    let pv = app.session.execute("print.preview", &json!({ "settings": settings })).unwrap();
    assert_eq!(pv["sheets"][0]["cells"].as_array().unwrap().len(), 10);
    assert_eq!(art(&ctx), 1, "10 slots of page 1: one texture");
    frame_on(&ctx, &mut app, vec![]);
    assert_eq!(art(&ctx), 1, "kept, not made again");
    // Pages 1 and 2 over the slots: one each; page 9 doesn't exist and draws none.
    dialog_set(&mut app, "imposition", json!({"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 2, 1, 2, 9]}));
    frame_on(&ctx, &mut app, vec![]);
    assert_eq!(art(&ctx), 2);
    // Settings that can't print show no sheet, and the window stays.
    dialog_set(&mut app, "copies", json!(0));
    frame_on(&ctx, &mut app, vec![]);
    assert_eq!(kind(&app), Some(KIND));
}

#[test]
fn sheet_tabs_and_page_keys_switch_sheets() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    let mut h = harness(app);
    let sheet = |h: &egui_kittest::Harness<'static, VectorcraftApp>| h.state().ui.dialog.as_ref().unwrap().fields["__sheet"].clone();
    assert_eq!(sheet(&h), 0);
    for (k, at) in [(egui::Key::PageDown, 1), (egui::Key::PageDown, 2), (egui::Key::PageDown, 2), (egui::Key::PageUp, 1)] {
        h.key_press(k);
        h.run_steps(2);
        assert_eq!(sheet(&h), at, "{k:?}");
    }
    h.get_by_label("Sheet 3").click();
    h.run_steps(2);
    assert_eq!(sheet(&h), 2, "the tab");
    h.get_by_label("Sheet 1").click();
    h.run_steps(2);
    assert_eq!(sheet(&h), 0);
    // The tool keys.
    h.key_press(egui::Key::I);
    h.run_steps(2);
    assert_eq!(h.state().ui.dialog.as_ref().unwrap().str("__tool"), "impose");
    let _ = h.get_by_label("Printer: Proofer");
}

#[test]
fn the_summary_line_counts_sheets_times_copies() {
    let (mut app, _) = app(3);
    let preview = |app: &mut VectorcraftApp, settings: Value| app.session.execute("print.preview", &json!({ "settings": settings })).unwrap();
    let pv = preview(&mut app, json!({"copies": 2, "media": "a4", "imposition": {"columns": 2, "rows": 2}}));
    let (text, problem) = super::print_summary::line(&pv, "Office", 2);
    assert_eq!(text, "6 sheets A4 · Office · 4 per sheet, one sheet for each page · cut marks: yes");
    assert!(!problem);
    crate::i18n::set_current(crate::i18n::Lang::from_code("pt-br").unwrap());
    let (pt, _) = super::print_summary::line(&pv, "Office", 2);
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert_eq!(pt, "6 folhas A4 · Office · 4 por folha, uma folha para cada página · marcas de corte: sim");
    let pv = preview(&mut app, json!({"imposition": {"columns": 2, "rows": 2, "fill": "custom", "pages": [1, 1, 2, 9], "cutMarks": false}}));
    let (text, problem) = super::print_summary::line(&pv, "Office", 1);
    assert!(text.starts_with("1 sheet ") && text.ends_with("p.1 ×2, p.2 ×1, empty slots: 1 · cut marks: no"), "{text}");
    assert!(problem, "slot 4 asks for a page that doesn't exist");
    let pv = preview(&mut app, json!({"imposition": {"columns": 2, "rows": 1, "fill": "sequence"}}));
    assert!(
        super::print_summary::line(&pv, "Office", 1).0.contains("2 sheets")
            && super::print_summary::line(&pv, "Office", 1).0.contains("pages 1–3 in sequence")
    );
    let pv = preview(&mut app, json!({"marks": {"trim": true}}));
    assert!(super::print_summary::line(&pv, "Office", 1).0.ends_with("· 1 per sheet · cut marks: yes"));
}

#[test]
fn ui_dialog_set_reaches_the_preview_fields() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    for (field, value) in [
        ("imposition.columns", json!(2)),
        ("imposition.rows", json!(5)),
        ("imposition.gapX", json!(6)),
        ("imposition.fill", json!("sequence")),
        ("marks.trim", json!(true)),
        ("copies", json!(2)),
        ("__tool", json!("zoom")),
        ("__zoom", json!("200")),
        ("__sheet", json!(1)),
    ] {
        dialog_set(&mut app, field, value);
    }
    let d = dialog(&mut app);
    assert_eq!(d.fields["imposition"], json!({"columns": 2, "rows": 5, "gapX": 6, "fill": "sequence"}));
    assert_eq!((d.fields["marks"]["trim"].clone(), d.fields["marks"]["weight"].clone()), (json!(true), json!(0.25)), "the rest of a section stays");
    let set = super::print::settings(d);
    assert_eq!((set["imposition"]["rows"].clone(), set["copies"].clone()), (json!(5), json!(2)));
    assert_eq!((d.str("__tool"), d.str("__zoom")), ("zoom".into(), "200".into()));
    let ctx = context();
    frame_on(&ctx, &mut app, vec![]);
    assert_eq!(kind(&app), Some(KIND));
    // Unknown settings are refused, on the Print dialog too.
    let ctx = egui::Context::default();
    let (req, _) = crate::control::ControlRequest::new("ui.dialog.set", json!({"field": "imposition.colums", "value": 2}));
    let crate::control::Outcome::Done(r) = crate::control::handle(&mut app, &ctx, &req) else { panic!("not done") };
    assert_eq!(r["ok"], false);
    app.run("file.print", json!({})).unwrap();
    dialog_set(&mut app, "imposition.columns", json!(3));
    assert_eq!(dialog(&mut app).fields["imposition"]["columns"], 3);
}

/// The mouse wheel turned a notch over `at` (up: zoom in).
fn wheel(at: egui::Pos2, up: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(at),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, if up { 1.0 } else { -1.0 }),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Default::default(),
        },
    ]
}

#[test]
fn sheet_zoom_steps_are_monotonic() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "media", json!("a4"));
    dialog_set(&mut app, "__zoom", json!("50"));
    let ctx = context();
    let page =
        |ctx: &egui::Context| ctx.data(|m| m.get_temp::<egui::Rect>(egui::Id::unique(super::print_preview::PAGE_RECT))).expect("the sheet is drawn");
    let zoom = |app: &mut VectorcraftApp| dialog(app).str("__zoom");
    frame_on(&ctx, &mut app, vec![]);
    frame_on(&ctx, &mut app, vec![]);
    // 50% is the smallest here: the sheet sits in the middle of the room.
    let mid = page(&ctx).center();
    // Each notch in shows the sheet larger, through every level, until the largest.
    let mut seen = vec![(zoom(&mut app), page(&ctx).width())];
    for _ in 0..6 {
        frame_on(&ctx, &mut app, wheel(mid, true));
        frame_on(&ctx, &mut app, vec![]);
        let now = (zoom(&mut app), page(&ctx).width());
        if now.0 == seen.last().unwrap().0 {
            break;
        }
        assert!(now.1 > seen.last().unwrap().1, "a step in shrank the sheet: {seen:?} then {now:?}");
        seen.push(now);
    }
    assert!(seen.len() >= 4, "the levels: {seen:?}");
    // And each notch out smaller, back to 50%.
    let top = seen.len();
    for _ in 0..6 {
        frame_on(&ctx, &mut app, wheel(mid, false));
        frame_on(&ctx, &mut app, vec![]);
        let now = (zoom(&mut app), page(&ctx).width());
        if now.0 == seen.last().unwrap().0 {
            break;
        }
        assert!(now.1 < seen.last().unwrap().1, "a step out grew the sheet: {seen:?} then {now:?}");
        seen.push(now);
    }
    assert_eq!(seen.len(), 2 * top - 1, "down through the same levels: {seen:?}");
    assert_eq!(zoom(&mut app), "50");
    // The Zoom tool's click zooms in from Full Page.
    dialog_set(&mut app, "__zoom", json!("page"));
    dialog_set(&mut app, "__tool", json!("zoom"));
    frame_on(&ctx, &mut app, vec![]);
    let before = page(&ctx).width();
    let button = |pressed| egui::Event::PointerButton { pos: mid, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame_on(&ctx, &mut app, vec![egui::Event::PointerMoved(mid), button(true)]);
    frame_on(&ctx, &mut app, vec![button(false)]);
    frame_on(&ctx, &mut app, vec![]);
    assert!(page(&ctx).width() > before, "Full Page {before} → {} ({})", page(&ctx).width(), zoom(&mut app));
}

#[test]
fn a_sheet_of_200_pages_makes_its_art_a_few_textures_a_frame() {
    let art = |ctx: &egui::Context| ctx.tex_manager().read().allocated().filter(|(_, m)| m.name == super::print_preview::ART_TEXTURE).count();
    let cap = super::print_preview::NEW_PER_FRAME;
    let pages: Vec<u32> = (0..500).map(|i| i % 200 + 1).collect();
    for imposition in [json!({"columns": 20, "rows": 25, "fill": "sequence"}), json!({"columns": 20, "rows": 25, "fill": "custom", "pages": pages})] {
        // Artboards small enough for a 20 × 25 grid on Letter.
        let (mut app, _) = sized_app(200, 24, 24);
        app.run("ui.printPreview", json!({})).unwrap();
        dialog_set(&mut app, "imposition", imposition.clone());
        dialog_set(&mut app, "__tool", json!("impose"));
        let ctx = context();
        let (mut had, mut frames) = (0, 0);
        while had < 200 {
            frame_on(&ctx, &mut app, vec![]);
            frames += 1;
            let now = art(&ctx);
            assert!(now > had && now - had <= cap, "frame {frames}: {had} → {now} textures ({imposition})");
            assert!(frames <= 200usize.div_ceil(cap), "all 200 pages within {} frames ({imposition})", 200usize.div_ceil(cap));
            had = now;
        }
        assert_eq!(had, 200);
        frame_on(&ctx, &mut app, vec![]);
        assert_eq!(art(&ctx), 200, "then kept, none made again");
    }
}

// ---------- the Imposition bar ----------

type Harness = egui_kittest::Harness<'static, VectorcraftApp>;

fn pt() -> crate::i18n::Lang {
    crate::i18n::Lang::from_code("pt-br").unwrap()
}

/// The window with the Imposition tool and `imposition` in the fields, drawn.
fn bar_harness(n: u32, imposition: Value) -> (Harness, Jobs) {
    let (mut app, jobs) = app(n);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "imposition", imposition);
    dialog_set(&mut app, "__tool", json!("impose"));
    (harness(app), jobs)
}

fn field_of<'a>(h: &'a Harness, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, label)
}

/// Types `text` into the field named `label` and commits it with Enter.
fn type_into(h: &mut Harness, label: &str, text: &str) {
    field_of(h, label).click();
    h.run_steps(2);
    field_of(h, label).type_text(text);
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
}

fn imposition(h: &Harness) -> Value {
    h.state().ui.dialog.as_ref().unwrap().fields.get("imposition").cloned().unwrap_or(Value::Null)
}

fn undo_len(h: &Harness) -> usize {
    h.state().ui.dialog.as_ref().unwrap().fields["__undo"].as_array().unwrap().len()
}

fn preview_of(h: &mut Harness) -> Value {
    let settings = super::print::settings(dialog(h.state_mut()));
    h.state_mut().session.execute("print.preview", &json!({ "settings": settings })).unwrap()
}

#[test]
fn grid_fields_clamp_and_update_the_sheet() {
    let (mut h, _) = bar_harness(3, json!({"columns": 2, "rows": 2}));
    // A valid number updates the sheet at once, and keeps the imposition it replaces for Undo.
    type_into(&mut h, "Columns:", "3");
    assert_eq!(imposition(&h)["columns"], 3);
    assert_eq!(preview_of(&mut h)["sheets"][0]["cells"].as_array().unwrap().len(), 6, "3 × 2 slots");
    assert_eq!(undo_len(&h), 1);
    // Out of range or not a number: the field stays within 1–50, stable from frame to frame.
    for (text, columns) in [("999", 50), ("0", 1), ("-3", 1), ("abc", 1)] {
        type_into(&mut h, "Columns:", text);
        let seen: Vec<Value> = (0..3)
            .map(|_| {
                h.run_steps(1);
                imposition(&h)["columns"].clone()
            })
            .collect();
        assert_eq!(seen, vec![json!(columns); 3], "{text:?} must not flicker");
        assert_eq!(field_of(&h, "Columns:").value().as_deref(), Some(columns.to_string().as_str()), "{text:?} is what the field shows");
    }
    type_into(&mut h, "Rows:", "99");
    assert_eq!(imposition(&h)["rows"], 50);
    // Gaps are whole millimetres kept in points, 0–50 mm.
    type_into(&mut h, "H gap:", "5");
    let gap = imposition(&h)["gapX"].as_f64().unwrap();
    assert!((gap - 5.0 * 72.0 / 25.4).abs() < 1e-9, "5 mm is {gap} pt");
    type_into(&mut h, "V gap:", "500");
    let gap = imposition(&h)["gapY"].as_f64().unwrap();
    assert!(gap <= vectorcraft_pdf::MAX_GAP && gap > 141.0, "50 mm at most, {gap} pt");
    type_into(&mut h, "H gap:", "-4");
    assert_eq!(imposition(&h)["gapX"], 0.0);
    // The engine takes what the bar produces.
    let settings = super::print::settings(dialog(h.state_mut()));
    let checked = h.state_mut().session.execute("print.setup", &json!({ "settings": settings }));
    assert!(checked.is_ok(), "{checked:?}");
    h.check_accessibility();
}

#[test]
fn most_that_fits_shows_its_size_and_applies_it() {
    // 90 × 50 mm cards on A4 hold 2 × 5.
    let (mut app, _) = sized_app(1, 255, 142);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "media", json!("a4"));
    dialog_set(&mut app, "imposition", json!({"columns": 2, "rows": 2}));
    dialog_set(&mut app, "__tool", json!("impose"));
    let settings = super::print::settings(dialog(&mut app));
    let most = app.session.execute("print.imposition.most", &json!({ "settings": settings })).unwrap();
    let (c, r) = (most["columns"].as_u64().unwrap(), most["rows"].as_u64().unwrap());
    assert_eq!((c, r), (2, 5), "the engine's answer");
    let mut h = harness(app);
    h.get_by_label("Most that fits (2 × 5)").click();
    h.run_steps(3);
    assert_eq!((imposition(&h)["columns"].clone(), imposition(&h)["rows"].clone()), (json!(2), json!(5)));
    assert_eq!(undo_len(&h), 1);
    assert_eq!(preview_of(&mut h)["sheets"][0]["cells"].as_array().unwrap().len(), 10);
    // In Portuguese (read from the catalog: the language is global and other tests switch it).
    assert_eq!(crate::i18n::tr(pt(), "Most that fits ({columns} × {rows})"), "Máximo que cabe ({columns} × {rows})");
}

#[test]
fn a_grid_that_does_not_fit_shows_the_band_and_blocks_print() {
    let (mut h, jobs) = bar_harness(3, json!({"columns": 2, "rows": 2}));
    let _ = h.get_all_by_label("Print");
    // Columns to a value the paper can't hold.
    type_into(&mut h, "Columns:", "20");
    type_into(&mut h, "Rows:", "20");
    let settings = super::print::settings(dialog(h.state_mut()));
    let most = h.state_mut().session.execute("print.imposition.most", &json!({ "settings": settings })).unwrap();
    let (mc, mr) = (most["columns"].as_u64().unwrap(), most["rows"].as_u64().unwrap());
    let band = format!("The 20 × 20 grid doesn't fit: this sheet holds at most {mc} × {mr}");
    let _ = h.get_by_label(&band);
    let _ = h.get_by_label(&format!("Use {mc} × {mr}"));
    assert_eq!(h.get_all_by_label("Doesn't fit the sheet").count(), 2, "Print in the top bar and the footer");
    assert_eq!(h.query_all_by_label("Print").count(), 0, "no Print button that works");
    assert!(h.get_all_by_label("Doesn't fit the sheet").all(|n| n.accesskit_node().is_disabled()));
    // The band sits above the sheet and the slots aren't drawn.
    assert!(h.query_by_label_contains("Slot 1,").is_none(), "no slots drawn outside the sheet");
    // Pressing Print, or the confirmation the automation sends, prints nothing.
    for n in h.get_all_by_label("Doesn't fit the sheet") {
        n.click();
    }
    h.run_steps(3);
    assert!(super::confirm(h.state_mut()).is_err());
    assert!(jobs.borrow().is_empty(), "nothing is sent");
    // Use C × R fits it again; Undo goes back to the grid that didn't.
    h.get_by_label(&format!("Use {mc} × {mr}")).click();
    h.run_steps(3);
    assert_eq!((imposition(&h)["columns"].clone(), imposition(&h)["rows"].clone()), (json!(mc), json!(mr)));
    assert!(h.query_by_label(&band).is_none(), "the band is gone");
    assert_eq!(h.get_all_by_label("Print").count(), 2);
    h.get_by_label("Undo").click();
    h.run_steps(3);
    assert_eq!((imposition(&h)["columns"].clone(), imposition(&h)["rows"].clone()), (json!(20), json!(20)));
    let _ = h.get_by_label(&band);
    h.check_accessibility();
    // In Portuguese, as the spec words it.
    let band_pt = crate::i18n::fmt(
        crate::i18n::tr(pt(), "The {columns} × {rows} grid doesn't fit: this sheet holds at most {most_columns} × {most_rows}"),
        &[("columns", "3"), ("rows", "6"), ("most_columns", "2"), ("most_rows", "5")],
    );
    assert_eq!(band_pt, "A grade 3 × 6 não cabe: nesta folha cabem no máximo 2 × 5");
    assert_eq!(crate::i18n::fmt(crate::i18n::tr(pt(), "Use {columns} × {rows}"), &[("columns", "2"), ("rows", "5")]), "Usar 2 × 5");
    assert_eq!(crate::i18n::tr(pt(), "Doesn't fit the sheet"), "Não cabe na folha");
}

#[test]
fn a_missing_page_makes_print_say_print_anyway() {
    let (mut h, jobs) = bar_harness(3, json!({"columns": 2, "rows": 2, "fill": "custom", "pages": [1, 9, 2, 1]}));
    assert_eq!(h.get_all_by_label("Print anyway (1 problem)").count(), 2);
    assert_eq!(h.query_all_by_label("Print").count(), 0);
    let one = crate::i18n::trn(pt(), 1, "Print anyway ({n} problem)", "Print anyway ({n} problems)");
    assert_eq!(one, "Imprimir mesmo assim (1 problema)");
    // It still prints, the empty slot empty.
    h.get_all_by_label("Print anyway (1 problem)").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(jobs.borrow().len(), 1, "printed anyway");
    // Without the problem, Print is plain.
    let (h, _) = bar_harness(3, json!({"columns": 2, "rows": 2}));
    assert_eq!(h.get_all_by_label("Print").count(), 2);
}

#[test]
fn one_by_one_turns_imposition_off() {
    let (mut h, _) = bar_harness(3, json!({"columns": 2, "rows": 1}));
    assert!(imposition(&h).is_object());
    type_into(&mut h, "Columns:", "1");
    assert!(
        !h.state().ui.dialog.as_ref().unwrap().fields.contains_key("imposition"),
        "1 × 1 removes the imposition: {:?}",
        h.state().ui.dialog.as_ref().unwrap().fields.get("imposition")
    );
    let pv = preview_of(&mut h);
    assert!(pv.get("imposition").is_none_or(Value::is_null), "the sheet prints as without imposition");
    assert_eq!(undo_len(&h), 1);
    // Undo brings the grid back.
    h.get_by_label("Undo").click();
    h.run_steps(3);
    assert_eq!(imposition(&h)["columns"], 2);
    assert_eq!(undo_len(&h), 0);
}

#[test]
fn the_sequence_hint_counts_empty_slots() {
    // 3 pages over 2 × 2 in sequence: one sheet, one slot empty.
    let (mut h, _) = bar_harness(3, json!({"columns": 2, "rows": 2, "fill": "sequence"}));
    let pv = preview_of(&mut h);
    let empty = pv["imposition"]["emptySlots"].as_u64().unwrap();
    assert_eq!(empty, 1, "the engine's count of the last sheet");
    let _ = h.get_by_label("1 empty slot on the last sheet");
    // One sheet per page says how many sheets.
    h.get_by_label("One sheet per page").click();
    h.run_steps(3);
    let _ = h.get_by_label("Each sheet is all one page: 3 sheets");
    assert_eq!(imposition(&h)["fill"], "perPage");
    assert_eq!(undo_len(&h), 1);
    h.get_by_label("In sequence").click();
    h.run_steps(3);
    let _ = h.get_by_label("1 empty slot on the last sheet");
    assert_eq!(crate::i18n::trn(pt(), 1, "{n} empty slot on the last sheet", "{n} empty slots on the last sheet"), "1 casa vazia na última folha");
    assert_eq!(
        crate::i18n::trn(pt(), 3, "Each sheet is all one page: {n} sheet", "Each sheet is all one page: {n} sheets"),
        "Cada folha sai toda com uma página: 3 folhas"
    );
    assert_eq!(crate::i18n::tr(pt(), "One sheet per page"), "Uma folha por página");
    assert_eq!(crate::i18n::tr(pt(), "Choose per slot"), "Escolher por casa");
    assert_eq!(crate::i18n::tr(pt(), "In sequence"), "Em sequência");
}

#[test]
fn undo_keeps_the_last_hundred_changes() {
    let (mut app, _) = app(1);
    app.run("ui.printPreview", json!({})).unwrap();
    let d = dialog(&mut app);
    for i in 0..130 {
        super::print_preview::push_undo(d);
        d.fields.insert("imposition".into(), json!({"columns": 2, "rows": 1 + i % 5}));
    }
    assert_eq!(d.fields["__undo"].as_array().unwrap().len(), 100);
    assert!(super::print_preview::undo(d));
    assert_eq!(d.fields["__undo"].as_array().unwrap().len(), 99);
}

// ---------- picking each slot's page, the keys and Undo ----------

/// [`harness`] that also runs the app's shortcuts before the dialogs, as the app does each frame.
fn app_harness(app: VectorcraftApp) -> Harness {
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(SCREEN).build_ui_state(
        move |ui, app: &mut VectorcraftApp| {
            if !std::mem::replace(&mut fonts, true) {
                theme::install_fonts(ui.ctx());
                return;
            }
            crate::shortcuts::handle(app, ui.ctx());
            super::show(app, ui.ctx());
        },
        app,
    );
    h.run_steps(3);
    h
}

/// The window with the Imposition tool and `imposition`, drawn with the app's shortcuts running.
fn pick_harness(n: u32, imposition: Value) -> (Harness, Jobs) {
    let (mut app, jobs) = app(n);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "imposition", imposition);
    dialog_set(&mut app, "__tool", json!("impose"));
    (app_harness(app), jobs)
}

fn picked(h: &Harness) -> Value {
    h.state().ui.dialog.as_ref().unwrap().fields["__selected"].clone()
}

fn pages_of(h: &Harness) -> Value {
    imposition(h).get("pages").cloned().unwrap_or(json!([]))
}

fn slot_node<'a>(h: &'a Harness, n: u32) -> egui_kittest::Node<'a> {
    h.get_by_label_contains(Box::leak(format!("Slot {n},").into_boxed_str()))
}

fn sheet_page(h: &Harness) -> egui::Rect {
    h.ctx.data(|m| m.get_temp::<egui::Rect>(egui::Id::unique(super::print_preview::PAGE_RECT))).expect("the sheet is drawn")
}

/// A fingerprint of the active document: its revision and everything it holds.
fn document_of(h: &Harness) -> (u64, String) {
    let st = h.state().session.active().unwrap();
    (st.revision, serde_json::to_string(&*st.doc).unwrap())
}

#[test]
fn click_shift_ctrl_and_box_select_slots() {
    let (mut h, _) = pick_harness(3, json!({"columns": 3, "rows": 3, "fill": "custom"}));
    // A click picks one; Shift-click the rectangle from it; Ctrl-click adds and takes away.
    slot_node(&h, 1).click();
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0]));
    slot_node(&h, 5).click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 1, 3, 4]), "the rectangle from slot 1 to slot 5");
    slot_node(&h, 9).click_modifiers(egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 1, 3, 4, 8]));
    slot_node(&h, 1).click_modifiers(egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(picked(&h), json!([1, 3, 4, 8]), "Ctrl-click takes one away");
    let _ = h.get_by_label("Slot 2, page 1, selected");
    // A drag from the paper's corner over the top row draws a box and picks what it touches.
    let (from, to) = (sheet_page(&h).min + egui::vec2(3.0, 3.0), slot_node(&h, 3).rect().center());
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for step in [0.3, 0.6, 1.0] {
        h.hover_at(from.lerp(to, step));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 1, 2]), "the box touched the top row");
    // Select All picks the lot; none of this changes a page.
    h.get_by_label("Select all").click();
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 1, 2, 3, 4, 5, 6, 7, 8]));
    assert_eq!(undo_len(&h), 0, "picking slots changes no page");
    h.check_accessibility();
}

#[test]
fn column_and_row_headers_select_a_whole_line() {
    let (mut h, _) = pick_harness(3, json!({"columns": 3, "rows": 2, "fill": "custom"}));
    h.get_by_label("C2").click();
    h.run_steps(2);
    assert_eq!(picked(&h), json!([1, 4]), "column 2");
    h.get_by_label("L2").click();
    h.run_steps(2);
    assert_eq!(picked(&h), json!([3, 4, 5]), "row 2");
    h.get_by_label("C1").click_modifiers(egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 3, 4, 5]), "Ctrl adds the column to the row");
    h.get_by_label("L1").click();
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 1, 2]));
    // Only with Choose per slot.
    let (h, _) = pick_harness(3, json!({"columns": 3, "rows": 2, "fill": "sequence"}));
    assert!(h.query_by_label("C2").is_none() && h.query_by_label("L1").is_none(), "no headers in another fill");
    // The page buttons name the pages by number and artboard.
    let (mut h, _) = pick_harness(3, json!({"columns": 3, "rows": 2, "fill": "custom"}));
    let name = h.state().session.active().unwrap().doc.artboards[1].name.clone();
    h.get_by_label("C1").click();
    h.run_steps(2);
    h.get_by_label(&format!("2 · {name}")).click();
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([2, 1, 1, 2]), "page 2 in column 1: slots 1 and 4 (slots 2 and 3 filled with 1)");
    assert_eq!(undo_len(&h), 1);
    for (i, ab) in h.state().session.active().unwrap().doc.artboards.iter().enumerate() {
        let _ = h.get_by_label(&format!("{} · {}", i + 1, ab.name));
    }
    assert_eq!(crate::i18n::tr(pt(), "Select all"), "Selecionar todas");
    assert_eq!(crate::i18n::tr(pt(), "Slots"), "Casas");
}

#[test]
fn number_keys_put_that_page_and_refuse_one_that_does_not_exist() {
    let (mut h, _) = pick_harness(3, json!({"columns": 2, "rows": 2, "fill": "custom"}));
    slot_node(&h, 2).click();
    h.run_steps(2);
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([1, 3]), "page 3 in slot 2, slot 1 before it filled with 1");
    assert_eq!(undo_len(&h), 1);
    let cells = preview_of(&mut h)["sheets"][0]["cells"].clone();
    assert_eq!((cells[0]["page"].clone(), cells[1]["page"].clone(), cells[2]["page"].clone()), (json!(1), json!(3), json!(1)));
    // A page the document doesn't have changes nothing, and says so where a screen reader hears it.
    h.key_press(egui::Key::Num4);
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([1, 3]));
    assert_eq!(undo_len(&h), 1, "a refused number keeps nothing for Undo");
    let notice = h.get_by_label("Page 4 doesn't exist: the document has 3 pages");
    assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Assertive, "announced as it appears");
    assert_eq!(h.state().ui.status, "Page 4 doesn't exist: the document has 3 pages", "and in the status bar");
    h.key_press(egui::Key::Num9);
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([1, 3]));
    // The next accepted key clears the notice; the same page again changes nothing.
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    assert!(h.query_by_label_contains("doesn't exist: the document").is_none());
    assert_eq!(undo_len(&h), 1, "slot 2 already prints page 3");
    // Ctrl+A picks every slot, then 2 puts page 2 in all.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    assert_eq!(picked(&h), json!([0, 1, 2, 3]));
    h.key_press(egui::Key::Num2);
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([2, 2, 2, 2]));
    assert_eq!(undo_len(&h), 2);
    // Nothing picked, but the keyboard on slot 2: the key acts on that slot.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__selected".into(), json!([]));
    h.run_steps(2);
    h.key_press(egui::Key::Num1);
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([2, 1, 2, 2]));
    // Nothing picked and the keyboard on no slot: it says to pick first.
    let (mut h, _) = pick_harness(3, json!({"columns": 2, "rows": 2, "fill": "custom"}));
    h.key_press(egui::Key::Num2);
    h.run_steps(2);
    let _ = h.get_by_label("Pick the slots first");
    assert_eq!(pages_of(&h), json!([]));
    assert_eq!(crate::i18n::tr(pt(), "Pick the slots first"), "Escolha as casas primeiro");
    let one =
        crate::i18n::trn(pt(), 1, "Page {page} doesn't exist: the document has {n} page", "Page {page} doesn't exist: the document has {n} pages");
    assert_eq!(crate::i18n::fmt(&one, &[("page", "4")]), "A página 4 não existe: o documento tem 1 página");
}

#[test]
fn ctrl_z_undoes_imposition_changes_one_at_a_time_and_not_the_document() {
    let (mut h, _) = pick_harness(3, json!({"columns": 2, "rows": 2}));
    let document = document_of(&h);
    let mut states = vec![imposition(&h)];
    type_into(&mut h, "Columns:", "3");
    states.push(imposition(&h));
    h.get_by_label("Choose per slot").click();
    h.run_steps(3);
    states.push(imposition(&h));
    slot_node(&h, 2).click();
    h.run_steps(2);
    h.key_press(egui::Key::Num2);
    h.run_steps(2);
    states.push(imposition(&h));
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    states.push(imposition(&h));
    assert_eq!(states.iter().map(|s| s["columns"].clone()).collect::<Vec<_>>(), [2, 3, 3, 3, 3], "{states:?}");
    assert_eq!(undo_len(&h), 4, "each change kept its own entry");
    // Ctrl+Z takes them back one at a time, the last first.
    for want in states.iter().rev().skip(1) {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(3);
        assert_eq!(&imposition(&h), want);
    }
    assert_eq!(undo_len(&h), 0);
    // With nothing left to undo it does nothing, and the document is as it was all along.
    for _ in 0..3 {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(3);
    }
    assert_eq!(imposition(&h), states[0]);
    assert_eq!(document_of(&h), document, "the document's own Undo never ran");
    assert_eq!(h.state().ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND), "and the window is still open");
}

#[test]
fn everything_works_from_the_keyboard() {
    let (mut h, jobs) = pick_harness(3, json!({"columns": 2, "rows": 2, "fill": "custom"}));
    // Tab reaches the slots.
    let mut found = false;
    for _ in 0..120 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        if h.query_all_by_label_contains("Slot 1,").any(|n| n.is_focused()) {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reaches slot 1");
    // An arrow walks to slot 2 and picks it; 2 puts page 2 there.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(picked(&h), json!([1]));
    assert!(slot_node(&h, 2).is_focused(), "the focus went with it");
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(picked(&h), json!([3]), "down from slot 2 is slot 4");
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(picked(&h), json!([3]), "the walk stops at the edge");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
    h.run_steps(3);
    assert_eq!(picked(&h), json!([2, 3]), "Shift extends");
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(3);
    assert_eq!(picked(&h), json!([0]), "up from slot 3 is slot 1");
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    h.key_press(egui::Key::Num2);
    h.run_steps(2);
    assert_eq!(pages_of(&h), json!([1, 2]));
    h.check_accessibility();
    // Ctrl+P prints the sheet with the slot changed, and nothing else in the app took the key.
    assert!(jobs.borrow().is_empty());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
    h.run_steps(3);
    assert_eq!(jobs.borrow().len(), 1, "printed once");
    assert!(h.state().ui.dialog.is_none(), "and the window closed");
    let saved = &h.state().session.active().unwrap().doc.print_setup.clone().expect("the settings are kept with the document");
    assert_eq!(saved["imposition"]["pages"], json!([1, 2]));
}

#[test]
fn the_gaps_wait_for_a_grid_instead_of_taking_a_value_that_is_lost() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "__tool", json!("impose"));
    let mut h = harness(app);
    // With a 1 × 1 grid the gaps are off, as the fill buttons are: nothing to type a value into.
    for gap in ["H gap:", "V gap:"] {
        assert!(field_of(&h, gap).accesskit_node().is_disabled(), "{gap} is off on a 1 × 1 grid");
    }
    assert_eq!((undo_len(&h), imposition(&h)), (0, Value::Null));
    // A grid turns them on, and a gap then keeps an entry for Undo.
    type_into(&mut h, "Columns:", "2");
    assert!(!field_of(&h, "H gap:").accesskit_node().is_disabled());
    type_into(&mut h, "H gap:", "5");
    assert_eq!(undo_len(&h), 2);
    h.get_by_label("Undo").click();
    h.run_steps(3);
    assert_eq!(imposition(&h)["gapX"], 0.0, "Undo takes the gap back");
}

#[test]
fn scrubbing_a_number_is_one_undo_entry() {
    let (mut h, _) = bar_harness(3, json!({"columns": 2, "rows": 2}));
    let at = h.get_by_role_and_label(egui::accesskit::Role::Label, "Rows:").rect().center();
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    let mut seen = vec![];
    for k in 1..=10 {
        h.hover_at(at + egui::vec2(8.0 * k as f32, 0.0));
        h.run_steps(1);
        seen.push(imposition(&h)["rows"].as_u64().unwrap());
    }
    h.drop_at(at + egui::vec2(80.0, 0.0));
    h.run_steps(3);
    let rows = imposition(&h)["rows"].as_u64().unwrap();
    assert!(rows >= 5, "the drag stepped it up: {seen:?}");
    assert!(seen.windows(2).filter(|w| w[0] != w[1]).count() >= 3, "through several values on the way: {seen:?}");
    assert_eq!(undo_len(&h), 1, "one entry for the whole drag");
    h.get_all_by_label("Undo").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(imposition(&h)["rows"], 2, "one Undo takes the whole drag back");
    assert_eq!(undo_len(&h), 0);
}

#[test]
fn escape_during_a_scrub_takes_it_back_without_a_wrong_undo_entry() {
    let (mut h, _) = pick_harness(3, json!({"columns": 2, "rows": 2}));
    let at = h.get_by_role_and_label(egui::accesskit::Role::Label, "Rows:").rect().center();
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    for k in 1..=6 {
        h.hover_at(at + egui::vec2(8.0 * k as f32, 0.0));
        h.run_steps(1);
    }
    assert!(imposition(&h)["rows"].as_u64().unwrap() > 2, "the drag stepped it");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.drop_at(at + egui::vec2(48.0, 0.0));
    h.run_steps(3);
    assert_eq!(imposition(&h)["rows"], 2, "Escape put the value back");
    assert_eq!(undo_len(&h), 0, "and Ctrl+Z has nothing of the cancelled drag to bring back");
    assert_eq!(h.state().ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND), "the Escape ended the scrub, it didn't close the window");
}

#[test]
fn chords_with_shift_are_not_the_plain_ones() {
    let (mut h, jobs) = pick_harness(3, json!({"columns": 2, "rows": 2, "fill": "custom"}));
    slot_node(&h, 2).click();
    h.run_steps(2);
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    let (before, undo_before) = (imposition(&h), undo_len(&h));
    assert_eq!(undo_before, 1);
    let shift = egui::Modifiers::SHIFT;
    let ctrl_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    // Ctrl+Shift+Z is Redo: it leaves the stack and the imposition alone.
    h.key_press_modifiers(ctrl_shift, egui::Key::Z);
    h.run_steps(3);
    assert_eq!((imposition(&h), undo_len(&h)), (before.clone(), undo_before));
    // Shift+2 isn't "2"; Ctrl+Shift+A isn't Select All; Ctrl+Shift+P doesn't print.
    h.key_press_modifiers(shift, egui::Key::Num2);
    h.run_steps(2);
    h.key_press_modifiers(ctrl_shift, egui::Key::A);
    h.run_steps(2);
    h.key_press_modifiers(ctrl_shift, egui::Key::P);
    h.run_steps(3);
    assert_eq!((imposition(&h), picked(&h)), (before, json!([1])));
    assert!(jobs.borrow().is_empty() && h.state().ui.dialog.is_some());
    // The plain Ctrl+Z still undoes.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(undo_len(&h), 0);
}
