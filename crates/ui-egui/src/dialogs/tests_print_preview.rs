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
