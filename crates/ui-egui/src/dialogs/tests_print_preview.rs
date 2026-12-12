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
    dialog_set(&mut app, "__zoom", json!("10"));
    let ctx = context();
    let page =
        |ctx: &egui::Context| ctx.data(|m| m.get_temp::<egui::Rect>(egui::Id::unique(super::print_preview::PAGE_RECT))).expect("the sheet is drawn");
    let zoom = |app: &mut VectorcraftApp| dialog(app).str("__zoom");
    frame_on(&ctx, &mut app, vec![]);
    frame_on(&ctx, &mut app, vec![]);
    // 10% is the smallest: the sheet sits in the middle of the room.
    let mid = page(&ctx).center();
    // Each notch in shows the sheet larger, through every level, until the largest.
    let mut seen = vec![(zoom(&mut app), page(&ctx).width())];
    for _ in 0..10 {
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
    // And each notch out smaller, back to 10%.
    let top = seen.len();
    for _ in 0..10 {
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
    assert_eq!(zoom(&mut app), "10");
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
    // Gaps are millimetres (to a hundredth) kept in points, 0–50 mm.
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

// ---------- moving and resizing the art without imposition ----------

/// The window with the Selection tool (no imposition), drawn with the app's shortcuts running.
fn place_harness(n: u32) -> Harness {
    let (mut app, _) = app(n);
    app.run("ui.printPreview", json!({})).unwrap();
    assert_eq!(dialog(&mut app).str("__tool"), "select");
    app_harness(app)
}

/// The first sheet's art as `print.preview` puts it (`placed`, whole even off the page):
/// `[x0, y0, x1, y1]` in points on the page.
fn art_box(h: &mut Harness) -> [f64; 4] {
    let trim = preview_of(h)["sheets"][0]["placed"].clone();
    std::array::from_fn(|i| trim[i].as_f64().unwrap())
}

/// Screen points per page point of the sheet drawn.
fn fit_of(h: &mut Harness) -> f32 {
    sheet_page(h).width() / preview_of(h)["sheets"][0]["width"].as_f64().unwrap() as f32
}

/// Where a page point is on the screen.
fn on_screen(h: &mut Harness, x: f64, y: f64) -> egui::Pos2 {
    sheet_page(h).min + egui::vec2(x as f32, y as f32) * fit_of(h)
}

fn field_f64(h: &Harness, path: &str) -> f64 {
    let d = h.state().ui.dialog.as_ref().unwrap();
    super::save_pdf::get(d, path).as_f64().unwrap_or_else(|| panic!("{path} is not a number: {:?}", super::save_pdf::get(d, path)))
}

fn field_str(h: &Harness, path: &str) -> String {
    super::save_pdf::get(h.state().ui.dialog.as_ref().unwrap(), path).as_str().unwrap_or_default().to_string()
}

/// Drag with the primary button from `from` to `to` in a few steps, with Shift held when asked.
fn drag_between(h: &mut Harness, from: egui::Pos2, to: egui::Pos2, shift: bool) {
    if shift {
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    }
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for step in [0.25, 0.5, 0.75, 1.0] {
        h.hover_at(from.lerp(to, step));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(2);
    if shift {
        h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        h.run_steps(1);
    }
}

/// The engine takes the settings the window holds.
fn engine_takes_them(h: &mut Harness) {
    let settings = super::print::settings(dialog(h.state_mut()));
    let checked = h.state_mut().session.execute("print.setup", &json!({ "settings": settings }));
    assert!(checked.is_ok(), "{checked:?}");
}

fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} is not {b}");
}

#[test]
fn dragging_the_art_moves_x_and_y() {
    let mut h = place_harness(3);
    // Keeping the settings (print.setup) is the only thing that touches the document: its art doesn't move.
    let art_of_document = |h: &Harness| serde_json::to_string(&h.state().session.active().unwrap().doc.layers).unwrap();
    let document = art_of_document(&h);
    let before = art_box(&mut h);
    let fit = f64::from(fit_of(&mut h));
    let centre = on_screen(&mut h, (before[0] + before[2]) / 2.0, (before[1] + before[3]) / 2.0);
    drag_between(&mut h, centre, centre + egui::vec2(40.0, 25.0), false);
    let after = art_box(&mut h);
    near(after[0] - before[0], 40.0 / fit, "moved right");
    near(after[1] - before[1], 25.0 / fit, "moved down");
    near(after[2] - after[0], before[2] - before[0], "the width stays");
    near(after[3] - after[1], before[3] - before[1], "the height stays");
    // The Print dialog's own fields, with the origin at the top left now that it was moved by hand.
    assert_eq!(field_str(&h, "placement.origin"), "topLeft");
    assert_eq!(field_str(&h, "scaling"), "none", "moving doesn't change the size");
    let (x, y) = (field_f64(&h, "placement.x"), field_f64(&h, "placement.y"));
    assert!(x.is_finite() && y.is_finite());
    engine_takes_them(&mut h);
    // A drag far past the sheet stops where the engine still takes the settings.
    let centre = on_screen(&mut h, (after[0] + after[2]) / 2.0, (after[1] + after[3]) / 2.0);
    drag_between(&mut h, centre, centre + egui::vec2(2.0e6, -2.0e6), false);
    assert_eq!((field_f64(&h, "placement.x"), field_f64(&h, "placement.y")), (14_400.0, -14_400.0));
    engine_takes_them(&mut h);
    assert!(preview_of(&mut h)["sheets"].as_array().is_some_and(|s| !s.is_empty()), "the sheet is still laid out");
    assert_eq!(art_of_document(&h), document, "the document's art is untouched");
    h.check_accessibility();
}

#[test]
fn a_corner_handle_keeps_the_proportion_and_shift_frees_it() {
    let mut h = place_harness(3);
    let before = art_box(&mut h);
    let ratio = (before[2] - before[0]) / (before[3] - before[1]);
    let corner = on_screen(&mut h, before[2], before[3]);
    drag_between(&mut h, corner, corner + egui::vec2(40.0, 4.0), false);
    let after = art_box(&mut h);
    assert_eq!(field_str(&h, "scaling"), "custom");
    let (sw, sh) = (field_f64(&h, "scale.width"), field_f64(&h, "scale.height"));
    near(sw, sh, "both scales are the same");
    assert!(sw > 100.0, "bigger: {sw}");
    near((after[2] - after[0]) / (after[3] - after[1]), ratio, "the proportion");
    near(after[0], before[0], "the opposite corner stays: x");
    near(after[1], before[1], "the opposite corner stays: y");
    // With Shift it is free.
    let corner = on_screen(&mut h, after[2], after[3]);
    drag_between(&mut h, corner, corner + egui::vec2(40.0, 0.0), true);
    let free = art_box(&mut h);
    assert!(
        (field_f64(&h, "scale.width") - field_f64(&h, "scale.height")).abs() > 1.0,
        "free: {} × {}",
        field_f64(&h, "scale.width"),
        field_f64(&h, "scale.height")
    );
    near(free[3] - free[1], after[3] - after[1], "free: the height stays");
    assert!(free[2] - free[0] > after[2] - after[0] + 1.0);
    // A side handle changes the width only.
    let (w0, h0) = (field_f64(&h, "scale.width"), field_f64(&h, "scale.height"));
    let side = on_screen(&mut h, free[2], (free[1] + free[3]) / 2.0);
    drag_between(&mut h, side, side + egui::vec2(20.0, 30.0), false);
    assert!(field_f64(&h, "scale.width") > w0 + 1.0);
    near(field_f64(&h, "scale.height"), h0, "a side handle leaves the other measure");
    // The top left handle keeps the bottom right corner where it is.
    let now = art_box(&mut h);
    let top_left = on_screen(&mut h, now[0], now[1]);
    drag_between(&mut h, top_left, top_left + egui::vec2(-15.0, -10.0), false);
    let grown = art_box(&mut h);
    near(grown[2], now[2], "bottom right stays: x");
    near(grown[3], now[3], "bottom right stays: y");
    assert!(grown[2] - grown[0] > now[2] - now[0]);
    // Dragged past the opposite corner the art shrinks to the least, never turns inside out.
    let corner = on_screen(&mut h, grown[2], grown[3]);
    drag_between(&mut h, corner, corner - egui::vec2(5000.0, 5000.0), false);
    assert!(field_f64(&h, "scale.width") >= 1.0 && field_f64(&h, "scale.height") >= 1.0);
    engine_takes_them(&mut h);
    h.check_accessibility();
}

#[test]
fn the_property_bar_edits_the_same_fields() {
    let mut h = place_harness(3);
    let mm = |v: f64| v * 72.0 / 25.4;
    type_into(&mut h, "X:", "20");
    type_into(&mut h, "Y:", "30");
    let art = art_box(&mut h);
    near(art[0], mm(20.0), "X in millimetres");
    near(art[1], mm(30.0), "Y in millimetres");
    assert_eq!(field_str(&h, "placement.origin"), "topLeft");
    // Width with the lock on: the height follows.
    let (w, ht) = (art[2] - art[0], art[3] - art[1]);
    type_into(&mut h, "Width:", "60");
    let art = art_box(&mut h);
    near(art[2] - art[0], mm(60.0), "width");
    near((art[3] - art[1]) / (art[2] - art[0]), ht / w, "the proportion is kept");
    near(art[0], mm(20.0), "the corner stays: x");
    near(art[1], mm(30.0), "the corner stays: y");
    assert_eq!(field_str(&h, "scaling"), "custom");
    near(field_f64(&h, "scale.width"), field_f64(&h, "scale.height"), "one scale");
    // The lock off: the height alone.
    let width = art[2] - art[0];
    h.get_by_label("Keep proportions").click();
    h.run_steps(2);
    assert_eq!(h.state().ui.dialog.as_ref().unwrap().fields["__lock"], false);
    type_into(&mut h, "Height:", "10");
    let art = art_box(&mut h);
    near(art[3] - art[1], mm(10.0), "height");
    near(art[2] - art[0], width, "the width stays");
    assert!((field_f64(&h, "scale.width") - field_f64(&h, "scale.height")).abs() > 1.0);
    // Scale in percent, for both.
    type_into(&mut h, "Scale:", "50");
    assert_eq!((field_f64(&h, "scale.width"), field_f64(&h, "scale.height")), (50.0, 50.0));
    // Nonsense stays within what the engine takes.
    for (label, text) in [("Width:", "-5"), ("Height:", "0"), ("Scale:", "99999"), ("X:", "abc"), ("Y:", "1e9")] {
        type_into(&mut h, label, text);
        engine_takes_them(&mut h);
        assert!(preview_of(&mut h)["sheets"][0]["placed"].is_array(), "{label} {text}");
    }
    // Position: fit, centre, as in the document.
    h.get_by_label("Position").click();
    h.run_steps(2);
    h.get_by_label("Fit to page").click();
    h.run_steps(3);
    assert_eq!((field_str(&h, "scaling"), field_str(&h, "placement.origin")), ("fit".into(), "center".into()));
    h.get_by_label("Position").click();
    h.run_steps(2);
    h.get_by_label("Center on page").click();
    h.run_steps(3);
    assert_eq!((field_str(&h, "placement.origin"), field_f64(&h, "placement.x"), field_f64(&h, "placement.y")), ("center".into(), 0.0, 0.0));
    h.get_by_label("Position").click();
    h.run_steps(2);
    h.get_by_label("As in the document").click();
    h.run_steps(3);
    assert_eq!((field_str(&h, "scaling"), field_f64(&h, "scale.width")), ("none".into(), 100.0));
    engine_takes_them(&mut h);
    h.check_accessibility();
    // The spec's names in pt-BR.
    for (en, pt_br) in [
        ("Width:", "Largura:"),
        ("Height:", "Altura:"),
        ("Scale:", "Escala:"),
        ("Position", "Posição"),
        ("Keep proportions", "Manter a proporção"),
        ("As in the document", "Como no documento"),
        ("Center on page", "Centralizar na página"),
        ("Fit to page", "Ajustar à página"),
    ] {
        assert_eq!(crate::i18n::tr(pt(), en), pt_br);
    }
}

#[test]
fn tiling_disables_dragging_with_a_hint() {
    let mut h = place_harness(3);
    dialog_set(h.state_mut(), "scaling", json!("tileFull"));
    h.run_steps(3);
    let hint = h.get_by_label_contains("Tiling places the pages");
    let _ = hint;
    for label in ["X:", "Y:", "Width:", "Height:", "Scale:"] {
        assert!(field_of(&h, label).accesskit_node().is_disabled(), "{label} is off");
    }
    assert!(h.query_by_label("Resize from the bottom right corner").is_none(), "no handles while tiling");
    let fields = |h: &Harness| {
        let d = h.state().ui.dialog.as_ref().unwrap();
        ["placement.origin", "placement.x", "placement.y", "scaling", "scale.width", "scale.height"].map(|p| super::save_pdf::get(d, p).clone())
    };
    let before = fields(&h);
    let page = sheet_page(&h);
    drag_between(&mut h, page.center(), page.center() + egui::vec2(60.0, 40.0), false);
    assert_eq!(fields(&h), before, "nothing was dragged");
    // Turning tiling off brings the bar and the handles back.
    dialog_set(h.state_mut(), "scaling", json!("none"));
    h.run_steps(3);
    assert!(!field_of(&h, "X:").accesskit_node().is_disabled());
    assert!(h.query_by_label("Resize from the bottom right corner").is_some());
    assert!(h.query_by_label_contains("Tiling places the pages").is_none());
}

#[test]
fn close_returns_these_values_to_the_print_dialog() {
    let (mut app, _) = app(3);
    app.run("file.print", json!({})).unwrap();
    super::print_preview::open_from_print(dialog(&mut app));
    let mut h = app_harness(app);
    type_into(&mut h, "X:", "25");
    type_into(&mut h, "Width:", "50");
    let art = art_box(&mut h);
    let (x, y) = (field_f64(&h, "placement.x"), field_f64(&h, "placement.y"));
    let scale = field_f64(&h, "scale.width");
    super::cancel(h.state_mut());
    h.run_steps(2);
    assert_eq!(h.state().ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(super::print::KIND), "back to the Print dialog");
    let d = h.state().ui.dialog.as_ref().unwrap();
    assert_eq!(d.fields["placement"]["origin"], "topLeft");
    assert_eq!((d.fields["placement"]["x"].as_f64(), d.fields["placement"]["y"].as_f64()), (Some(x), Some(y)));
    assert_eq!((d.fields["scaling"].clone(), d.fields["scale"]["width"].as_f64()), (json!("custom"), Some(scale)));
    assert!(!d.fields.contains_key("__lock"), "the window's own fields stay behind");
    // The Print dialog lays the same art out where the window did.
    near(art_box(&mut h)[0], 25.0 * 72.0 / 25.4, "the same place");
    assert!(art[2] > art[0]);
}

#[test]
fn the_art_and_its_handles_work_from_the_keyboard() {
    let mut h = place_harness(3);
    let before = art_box(&mut h);
    h.get_by_label("Move the art").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    near(art_box(&mut h)[0] - before[0], 72.0 / 25.4, "one millimetre right");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
    h.run_steps(3);
    near(art_box(&mut h)[1] - before[1], 10.0 * 72.0 / 25.4, "ten millimetres down");
    let moved = art_box(&mut h);
    h.get_by_label("Resize from the bottom right corner").focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    let grown = art_box(&mut h);
    assert!(grown[2] - grown[0] > moved[2] - moved[0], "the corner grew the art");
    near(grown[0], moved[0], "from its opposite corner");
    h.check_accessibility();
}

#[test]
fn with_all_the_art_a_drag_past_the_page_edge_follows_the_pointer() {
    let mut h = place_harness(3);
    dialog_set(h.state_mut(), "artboards", json!("ignore"));
    h.run_steps(3);
    let before = art_box(&mut h);
    let fit = f64::from(fit_of(&mut h));
    let y = (before[1] + before[3]) / 2.0;
    let from = on_screen(&mut h, (before[0] + before[2]) / 2.0, y);
    // Far enough left that the art crosses the paper's edge.
    let by = -(before[0] * fit + 30.0) as f32;
    drag_between(&mut h, from, from + egui::vec2(by, 0.0), false);
    let after = art_box(&mut h);
    near(after[0] - before[0], f64::from(by) / fit, "the art went as far as the pointer");
    assert!(after[0] < 0.0, "part of it is off the page: {after:?}");
    near(field_f64(&h, "placement.x"), before[0] + f64::from(by) / fit, "placement.x is the pointer's delta");
    // Dragged again from where it is, by a little: it moves by that little, not by a runaway.
    let from = on_screen(&mut h, (after[0] + after[2]) / 2.0, y);
    drag_between(&mut h, from, from + egui::vec2(-20.0, 0.0), false);
    let again = art_box(&mut h);
    near(again[0] - after[0], -20.0 / fit, "a small drag moves a little");
    // The bar shows the whole art, so a width typed keeps the ratio of the real one.
    let w = again[2] - again[0];
    type_into(&mut h, "Width:", "40");
    near(art_box(&mut h)[2] - art_box(&mut h)[0], 40.0 * 72.0 / 25.4, "width");
    assert!(w > 0.0);
}

#[test]
fn with_transverse_the_side_handles_change_the_axis_they_show() {
    let mut h = place_harness(3);
    dialog_set(h.state_mut(), "transverse", json!(true));
    h.run_steps(3);
    let before = art_box(&mut h);
    let side = on_screen(&mut h, before[2], (before[1] + before[3]) / 2.0);
    drag_between(&mut h, side, side + egui::vec2(20.0, 0.0), false);
    let after = art_box(&mut h);
    assert!(after[2] - after[0] > before[2] - before[0] + 1.0, "wider on the page: {before:?} {after:?}");
    near(after[3] - after[1], before[3] - before[1], "not taller");
    assert!(field_f64(&h, "scale.height") > 101.0, "the page's width is the art's height: {}", field_f64(&h, "scale.height"));
    near(field_f64(&h, "scale.width"), 100.0, "scale.width is untouched");
    engine_takes_them(&mut h);
    // The bar's unlocked Width does the same.
    h.get_by_label("Keep proportions").click();
    h.run_steps(2);
    let (sw, sh) = (field_f64(&h, "scale.width"), field_f64(&h, "scale.height"));
    type_into(&mut h, "Width:", "80");
    near(field_f64(&h, "scale.width"), sw, "Width leaves scale.width");
    assert!((field_f64(&h, "scale.height") - sh).abs() > 1.0, "and changes scale.height");
}

// ---------- the whole-branch review's fixes ----------

/// A print preset's settings replace the window's whole: one without imposition turns a 2 × 5 grid
/// off (the summary says 1 per sheet), and Ctrl+Z brings the grid back, as it does any change to
/// the imposition. The Print dialog loads it the same way.
#[test]
fn a_preset_without_imposition_turns_the_grid_off_and_ctrl_z_brings_it_back() {
    let (mut h, _) = pick_harness(3, json!({"columns": 2, "rows": 5}));
    h.state_mut().run("print.presets.save", json!({"name": "Cards", "settings": {"imposition": {"columns": 2, "rows": 4}}})).unwrap();
    // [Default] picked from the list (which loads it again whatever was loaded before).
    dialog_set(h.state_mut(), "__loaded", json!(""));
    dialog_set(h.state_mut(), "preset", json!("[Default]"));
    h.run_steps(3);
    assert!(!dialog(h.state_mut()).fields.contains_key("imposition"), "{:?}", imposition(&h));
    let pv = preview_of(&mut h);
    assert!(pv["imposition"].is_null() && pv["sheets"][0]["cells"].is_null(), "one per sheet: {}", pv["sheets"][0]);
    let (line, _) = super::print_summary::line(&pv, "Proofer", 1);
    assert!(line.contains("· 1 per sheet ·"), "{line}");
    assert_eq!(undo_len(&h), 1, "the grid it replaced is kept for Undo");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(imposition(&h), json!({"columns": 2, "rows": 5}), "Ctrl+Z brings the 2 × 5 back");
    // A saved preset named by ui.dialog.set: its grid comes in, and Undo takes it out again.
    dialog_set(h.state_mut(), "preset", json!("Cards"));
    h.run_steps(3);
    assert_eq!((imposition(&h)["columns"].clone(), imposition(&h)["rows"].clone()), (json!(2), json!(4)));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(imposition(&h), json!({"columns": 2, "rows": 5}));
    // The window's own fields stay.
    let d = dialog(h.state_mut());
    assert_eq!((d.str("__from"), d.str("__tool"), d.str("printer")), ("menu".into(), "impose".into(), "Proofer".into()));
    // The Print dialog too: [Default] there turns the grid off.
    let (mut app, _) = app(3);
    app.run("file.print", json!({})).unwrap();
    dialog_set(&mut app, "imposition", json!({"columns": 2, "rows": 5}));
    dialog_set(&mut app, "__loaded", json!(""));
    dialog_set(&mut app, "preset", json!("[Default]"));
    frame_on(&context(), &mut app, vec![]);
    assert!(!dialog(&mut app).fields.contains_key("imposition"));
    assert_eq!(dialog(&mut app).str("__section"), "General", "and keeps its own fields");
}

/// The Grid row's Cut marks checkbox turns `imposition.cutMarks` off and on, the sheet's marks
/// with it, through Undo; it is off with a 1 × 1 grid and reads in Portuguese.
#[test]
fn the_cut_marks_checkbox_turns_the_grid_marks_off_and_on() {
    use egui::accesskit::{Role, Toggled};
    let (mut h, _) = pick_harness(3, json!({"columns": 2, "rows": 2}));
    let marks = |h: &mut Harness| preview_of(h)["sheets"][0]["marks"].as_array().map_or(0, Vec::len);
    let on = |h: &Harness| h.get_by_role_and_label(Role::CheckBox, "Cut marks").accesskit_node().toggled() == Some(Toggled::True);
    assert!(on(&h) && marks(&mut h) > 0, "on unless turned off, the grid's marks on the sheet");
    h.get_by_role_and_label(Role::CheckBox, "Cut marks").click();
    h.run_steps(3);
    assert_eq!(imposition(&h)["cutMarks"], false);
    assert!(!on(&h));
    assert_eq!(marks(&mut h), 0, "the sheet's cut marks are gone");
    assert_eq!(undo_len(&h), 1, "one entry for Undo");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(imposition(&h), json!({"columns": 2, "rows": 2}), "Ctrl+Z turns them back on");
    assert!(on(&h) && marks(&mut h) > 0);
    // Off, then on again by the checkbox.
    for want in [false, true] {
        h.get_by_role_and_label(Role::CheckBox, "Cut marks").click();
        h.run_steps(3);
        assert_eq!(imposition(&h)["cutMarks"], want);
        assert_eq!(marks(&mut h) > 0, want);
    }
    crate::i18n::set_current(pt());
    h.run_steps(2);
    let named = h.query_by_role_and_label(Role::CheckBox, "Marcas de corte").is_some();
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert!(named, "named in Portuguese");
    // No imposition to mark with a 1 × 1 grid: the box waits for a grid.
    dialog_set(h.state_mut(), "imposition", json!({"columns": 1, "rows": 1}));
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::CheckBox, "Cut marks").accesskit_node().is_disabled());
    h.check_accessibility();
}

/// Without imposition the sheet draws the trim marks it prints (the engine lists them); the
/// printer's marks it doesn't draw are named in a note beside the summary line.
#[test]
fn trim_marks_are_drawn_and_the_marks_not_drawn_are_named() {
    let (mut app, _) = app(1);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "marks.trim", json!(true));
    let mut h = harness(app);
    assert_eq!(preview_of(&mut h)["sheets"][0]["marks"].as_array().map_or(0, Vec::len), 8, "the trim marks, on the sheet");
    assert!(h.query_by_label_contains("not drawn here").is_none(), "trim marks are drawn: no note");
    dialog_set(h.state_mut(), "marks.registration", json!(true));
    dialog_set(h.state_mut(), "marks.colorBars", json!(true));
    h.run_steps(3);
    let _ = h.get_by_label("Printed, not drawn here: Registration marks, Color bars");
    dialog_set(h.state_mut(), "marks.pageInfo", json!(true));
    crate::i18n::set_current(pt());
    h.run_steps(3);
    let named = h.query_by_label("Impressas, mas não desenhadas aqui: Marcas de registro, Barras de cores, Informações da página").is_some();
    crate::i18n::set_current(crate::i18n::Lang::EN);
    assert!(named, "named in Portuguese");
    h.check_accessibility();
}

/// `ui.dialog.cancel` on a Print Preview whose Close refuses (settings that can't print) fails with
/// Close's own error and the window stays; once the settings print it closes, ok.
#[test]
fn ui_dialog_cancel_fails_when_close_refuses() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "copies", json!(0));
    let close = super::print_preview::close(&mut app).expect_err("Close refuses settings that can't print");
    assert_eq!(kind(&app), Some(KIND));
    let ctx = egui::Context::default();
    let cancel = |app: &mut VectorcraftApp| {
        let (req, _) = crate::control::ControlRequest::new("ui.dialog.cancel", json!({}));
        let crate::control::Outcome::Done(r) = crate::control::handle(app, &ctx, &req) else { panic!("not done") };
        r
    };
    let r = cancel(&mut app);
    assert_eq!((r["ok"].clone(), r["error"].clone()), (json!(false), json!(close)), "{r}");
    assert_eq!(kind(&app), Some(KIND), "the window is still open");
    dialog_set(&mut app, "copies", json!(2));
    let r = cancel(&mut app);
    assert_eq!(r["ok"], true, "{r}");
    assert!(app.ui.dialog.is_none());
}

/// Opening Print Preview from the menu on a document never set up and closing it unchanged leaves
/// the document as it was: no print settings, no Undo step, not dirty. A change is kept.
#[test]
fn closing_without_changes_leaves_the_document_alone() {
    let mut app = VectorcraftApp::new(Session::new(), Services::default());
    app.run("file.new", json!({"width": 120, "height": 90})).unwrap();
    let state = |app: &VectorcraftApp| {
        let st = app.session.active().unwrap();
        (st.is_dirty(), st.history.undo.len(), st.doc.print_setup.is_some())
    };
    let before = state(&app);
    assert_eq!(before, (false, 0, false), "a fresh document");
    app.run("ui.printPreview", json!({})).unwrap();
    let ctx = context();
    frame_on(&ctx, &mut app, vec![]);
    frame_on(&ctx, &mut app, vec![key(egui::Key::Escape)]);
    assert!(app.ui.dialog.is_none(), "Escape closes it");
    assert_eq!(state(&app), before, "only looking changed nothing");
    // The Print dialog's Done likewise; a change is kept, as one step.
    app.run("file.print", json!({})).unwrap();
    dialog_set(&mut app, "discard", json!(true));
    super::confirm(&mut app).unwrap();
    assert_eq!(state(&app), before);
    app.run("ui.printPreview", json!({})).unwrap();
    dialog_set(&mut app, "copies", json!(2));
    super::cancel(&mut app);
    assert_eq!(state(&app), (true, 1, true));
    // Kept, then looked at again and closed: still one step.
    app.run("ui.printPreview", json!({})).unwrap();
    super::cancel(&mut app);
    assert_eq!(state(&app), (true, 1, true));
}

/// The gap fields show a gap to a hundredth of a millimetre (trailing zeros dropped), so what
/// they show is what prints, and take what is typed to a hundredth.
#[test]
fn the_gap_fields_show_the_gap_without_rounding_it_to_whole_millimetres() {
    let mm = |v: f64| v * 72.0 / 25.4;
    let (mut h, _) = bar_harness(3, json!({"columns": 2, "rows": 2, "gapX": mm(2.4)}));
    assert_eq!(field_of(&h, "H gap:").value().as_deref(), Some("2.4"));
    assert_eq!(field_of(&h, "V gap:").value().as_deref(), Some("0"));
    assert!((imposition(&h)["gapX"].as_f64().unwrap() - mm(2.4)).abs() < 1e-9, "showing it changes nothing");
    assert_eq!(undo_len(&h), 0);
    type_into(&mut h, "V gap:", "1.25");
    assert!((imposition(&h)["gapY"].as_f64().unwrap() - mm(1.25)).abs() < 1e-9, "{}", imposition(&h));
    assert_eq!(field_of(&h, "V gap:").value().as_deref(), Some("1.25"));
    type_into(&mut h, "V gap:", "3.456");
    assert!((imposition(&h)["gapY"].as_f64().unwrap() - mm(3.46)).abs() < 1e-9, "{}", imposition(&h));
    assert_eq!(field_of(&h, "V gap:").value().as_deref(), Some("3.46"));
    assert!((imposition(&h)["gapX"].as_f64().unwrap() - mm(2.4)).abs() < 1e-9, "the other gap is untouched");
}

#[test]
fn the_top_bar_names_the_print_style_as_the_print_dialog_does() {
    let (mut app, _) = app(3);
    app.run("ui.printPreview", json!({})).unwrap();
    let h = harness(app);
    for label in ["Print style:", "Save As…"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label}");
    }
    for label in ["Print Preset:", "Save Preset…"] {
        assert!(h.query_all_by_label(label).next().is_none(), "{label} is the old name");
    }
}
