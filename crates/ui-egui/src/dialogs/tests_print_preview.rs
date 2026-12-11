//! Print Preview: the large window opened from the Print dialog and from File › Print Preview…,
//! what Close and Escape do, each slot's art, page and problems, the sheet tabs and keys, the
//! summary line and the fields `ui.dialog.set` reaches.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::kittest::Queryable;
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
