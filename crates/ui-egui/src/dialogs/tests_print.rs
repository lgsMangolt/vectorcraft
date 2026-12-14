//! File → Print: the Print dialog (every tab draws, the arrows walk the tabs, the old section names
//! still lead to their tab, Print and Done, the preview's drag), the print service it prints
//! through (a mock here) and the PDF it saves without one.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use vectorcraft_engine::Session;

use super::print::{KIND, TABS};
use crate::print::{PrintJob, PrintService, Printer};
use crate::state::Dialog;
use crate::{Services, VectorcraftApp, theme};

/// What the mock service was sent: (printer, title, PDF).
type Jobs = Rc<RefCell<Vec<(Option<String>, String, Vec<u8>)>>>;

/// What the app wrote: (path, bytes).
type Written = Rc<RefCell<Vec<(String, Vec<u8>)>>>;

struct MockPrint(Jobs);

impl PrintService for MockPrint {
    fn printers(&mut self) -> Vec<Printer> {
        vec![Printer { name: "Office".into(), default: false }, Printer { name: "Proofer".into(), default: true }]
    }

    fn print(&mut self, job: &PrintJob) -> Result<String, String> {
        self.0.borrow_mut().push((job.printer.map(str::to_string), job.title.to_string(), job.pdf.to_vec()));
        Ok(format!("Sent to {}", job.printer.unwrap_or("the default printer")))
    }
}

/// An app with three 120 × 90 artboards and a rectangle, printing through the mock.
fn app() -> (VectorcraftApp, Jobs) {
    let jobs = Jobs::default();
    let services = Services { print: Some(Box::new(MockPrint(jobs.clone()))), ..Default::default() };
    let mut app = VectorcraftApp::new(Session::new(), services);
    app.run("file.new", json!({"width": 120, "height": 90, "artboards": 3})).unwrap();
    app.run("shape.rectangle", json!({"x": 10, "y": 10, "width": 50, "height": 40})).unwrap();
    (app, jobs)
}

fn frame(app: &mut VectorcraftApp) {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| super::show(app, ui.ctx()));
    out.textures_delta.clear();
}

fn dialog(app: &mut VectorcraftApp) -> &mut Dialog {
    app.ui.dialog.as_mut().expect("a dialog is open")
}

fn set(app: &mut VectorcraftApp, field: &str, value: Value) {
    dialog(app).fields.insert(field.into(), value);
}

fn pages(pdf: &[u8]) -> usize {
    vectorcraft_pdf::info(pdf, None).unwrap().pages.len()
}

#[test]
fn every_tab_draws() {
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    assert_eq!(app.ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND));
    assert_eq!(super::DialogKind::of(KIND), Some(super::DialogKind::Print));
    let d = dialog(&mut app);
    assert_eq!((d.str("printer"), d.bool("toFile")), ("Proofer".to_string(), false), "the system's default printer");
    assert_eq!(d.fields["copies"], 1, "the document's settings, defaults when never set up");
    assert_eq!(super::print::current_tab(d), "General", "it opens on General");
    assert_eq!(TABS, ["General", "Color", "Composite", "Layout", "Prepress", "Issues"], "CorelDRAW's order");
    for (tab, mode) in TABS.iter().flat_map(|s| [(s, "composite"), (s, "separations")]) {
        set(&mut app, "__section", json!(tab));
        set(&mut app, "output", json!({"mode": mode}));
        frame(&mut app);
        assert!(app.ui.dialog.is_some(), "{tab} closed the dialog");
        assert_eq!(super::print::current_tab(dialog(&mut app)), *tab);
    }
    // Tiling, a custom paper and settings that can't print draw too.
    set(&mut app, "scaling", json!("tileImageable"));
    set(&mut app, "media", json!("custom"));
    set(&mut app, "__sheet", json!(99));
    frame(&mut app);
    set(&mut app, "copies", json!(0));
    set(&mut app, "__section", json!("Issues"));
    frame(&mut app);
    assert!(app.ui.dialog.is_some());
    let mut changed = vec![json!({"option": "scaling", "value": "tileImageable"}), json!({"option": "copies", "value": 0})];
    super::print::labelled(&mut changed);
    assert_eq!((changed[0]["value"].clone(), changed[1]["value"].clone()), (json!("Tile Imageable Areas"), json!(0)));
    // The Issues tab names the options by the tab they are set in.
    let label = super::print::option_label;
    assert_eq!(
        [label("copies"), label("placement.x"), label("color.intent"), label("output.mode"), label("marks.trim"), label("margin")],
        ["General › Copies", "Layout › Placement › X", "Color › Intent", "Composite › Output › Mode", "Prepress › Marks › Trim", "Prepress › Margin"]
    );
    // The menu item and its shortcut.
    assert!(crate::menus::menu_entries(&app).iter().any(|e| e.command.as_deref() == Some("file.print") && e.enabled));
    assert_eq!(crate::shortcut_editor::default_command_shortcut("file.print"), Some("Cmd+P"));
}

/// A kittest harness over the dialog layer.
fn harness(app: VectorcraftApp) -> egui_kittest::Harness<'static, VectorcraftApp> {
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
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

/// The tab the dialog in `h` shows.
fn tab_of(h: &egui_kittest::Harness<'static, VectorcraftApp>) -> &'static str {
    super::print::current_tab(h.state().ui.dialog.as_ref().expect("a dialog is open"))
}

/// What screen readers call the chosen tab `name`, the `n`th of six.
fn chosen(name: &str, n: usize) -> String {
    format!("Tab {name}, {n} of 6, selected")
}

#[test]
fn arrow_keys_move_between_tabs() {
    use egui::accesskit::Role;
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    // Six tabs; only the chosen one says so, and is a stop of Tab.
    assert_eq!(h.get_all_by_role(Role::Tab).count(), 6);
    assert!(h.query_by_role_and_label(Role::Tab, "Tab Color, 2 of 6").is_some(), "the others say where they are");
    h.get_by_role_and_label(Role::Tab, &chosen("General", 1)).focus();
    h.run_steps(2);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(tab_of(&h), "Color");
    assert!(h.get_by_role_and_label(Role::Tab, &chosen("Color", 2)).is_focused(), "the focus goes with the tab");
    // ← walks back, and past the first tab to the last.
    for want in ["General", "Issues", "Prepress"] {
        h.key_press(egui::Key::ArrowLeft);
        h.run_steps(3);
        assert_eq!(tab_of(&h), want);
    }
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(tab_of(&h), "Issues");
    // Home and End reach the ends.
    h.key_press(egui::Key::Home);
    h.run_steps(3);
    assert_eq!(tab_of(&h), "General");
    h.key_press(egui::Key::End);
    h.run_steps(3);
    assert_eq!(tab_of(&h), "Issues");
    // The chosen tab's name, here with nothing to warn about.
    assert!(h.get_by_role_and_label(Role::Tab, &chosen("Issues: no problems", 6)).is_focused());
    // Tab leaves the tabs for the tab's content.
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert!(h.get_all_by_role(Role::Tab).all(|n| !n.is_focused()), "Tab went into the content");
    assert!(h.ctx.memory(|m| m.focused()).is_some());
    assert_eq!(tab_of(&h), "Issues", "and the tab stays");
    // A click picks a tab too; the chosen tab of Layout, and its name in Brazilian Portuguese.
    h.get_by_role_and_label(Role::Tab, "Tab Layout, 4 of 6").click();
    h.run_steps(3);
    assert_eq!(tab_of(&h), "Layout");
    assert!(h.query_by_role_and_label(Role::Tab, &chosen("Layout", 4)).is_some());
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "Tab {name}, {n} of {count}, selected"), "Aba {name}, {n} de {count}, selecionada");
    assert_eq!(crate::i18n::tr(pt, "Prepress"), "Pré-impressão");
    assert_eq!(crate::i18n::trn(pt, 2, "{n} problem", "{n} problems"), "2 problemas");
    assert_eq!(crate::i18n::tr(pt, "No problems"), "Sem problemas");
    assert_eq!(crate::i18n::tr(pt, "Issues: no problems"), "Problemas: sem problemas");
    assert_eq!(crate::i18n::trn(pt, 2, "Issues: {n} problem", "Issues: {n} problems"), "Problemas: 2 problemas");
}

#[test]
fn old_section_names_still_select_their_tab() {
    use egui::accesskit::Role;
    for (section, tab) in [
        ("General", "General"),
        ("Marks and Bleed", "Prepress"),
        ("Output", "Composite"),
        ("Graphics", "Composite"),
        ("Color Management", "Color"),
        ("Advanced", "Composite"),
        ("Summary", "Issues"),
        ("Layout", "Layout"),
        ("Nothing like it", "General"),
    ] {
        assert_eq!(super::print::tab_of(section), tab, "{section}");
    }
    // A script of the control channel that shows Marks and Bleed and sets a mark lands on Prepress,
    // with the mark's checkbox there.
    let (mut app, _) = app();
    let ctx = egui::Context::default();
    let call = |app: &mut VectorcraftApp, method: &str, params: Value| {
        let (req, _) = crate::control::ControlRequest::new(method, params);
        let crate::control::Outcome::Done(r) = crate::control::handle(app, &ctx, &req) else { panic!("not done") };
        assert_eq!(r["ok"], true, "{method}: {r}");
    };
    call(&mut app, "engine.execute", json!({"command": "file.print"}));
    call(&mut app, "ui.dialog.set", json!({"field": "__section", "value": "Marks and Bleed"}));
    call(&mut app, "ui.dialog.set", json!({"field": "marks.trim", "value": true}));
    let mut h = harness(app);
    assert_eq!(tab_of(&h), "Prepress");
    assert!(h.query_by_role_and_label(Role::Tab, &chosen("Prepress", 5)).is_some());
    let on = |h: &egui_kittest::Harness<'static, VectorcraftApp>, label: &str| {
        h.get_by_role_and_label(Role::CheckBox, label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    assert!(on(&h, "Trim marks"));
    // The Advanced options went by subject: the unprintable margin to Prepress, the rest to
    // Composite.
    assert!(h.query_all_by_label("Unprintable margin:").next().is_some());
    assert!(h.query_all_by_label("Print as Bitmap").next().is_none());
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Advanced"));
    h.run_steps(3);
    assert_eq!(tab_of(&h), "Composite");
    for label in ["Print as Bitmap", "Overprints:", "Mode:", "Flatness:"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} is on Composite");
    }
    assert!(h.query_all_by_label("Unprintable margin:").next().is_none());
    // The paper and the placement are on Layout, the copies and the range on General.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Layout"));
    h.run_steps(3);
    for label in ["Size:", "Placement:", "Scaling:", "Print Layers:"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} is on Layout");
    }
    assert!(h.query_all_by_label("Number of Copies:").next().is_none());
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("General"));
    h.run_steps(3);
    assert!(h.query_all_by_label("Number of Copies:").next().is_some());
    assert!(h.query_all_by_label("Size:").next().is_none());
    // And Done keeps the mark the script set.
    let app = h.state_mut();
    let d = app.ui.dialog.as_mut().unwrap();
    d.fields.insert("discard".into(), json!(true));
    super::confirm(app).unwrap();
    assert_eq!(app.session.active().unwrap().doc.print_setup.as_ref().unwrap()["marks"]["trim"], true);
}

#[test]
fn the_issues_tab_counts_the_problems_on_its_label() {
    use egui::accesskit::Role;
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    // Art bigger than the imageable area, twice: two warnings.
    set(&mut app, "scaling", json!("custom"));
    set(&mut app, "scale", json!({"width": 1000, "height": 1000}));
    set(&mut app, "artboards", json!("range"));
    set(&mut app, "range", json!("1-2"));
    let mut h = harness(app);
    let label = |h: &egui_kittest::Harness<'static, VectorcraftApp>| {
        h.get_all_by_role(Role::Tab).last().and_then(|n| n.accesskit_node().label()).unwrap_or_default()
    };
    assert_eq!(label(&h), "Tab Issues: 2 problems, 6 of 6");
    // Settings that can't print are one problem.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("copies".into(), json!(0));
    h.run_steps(3);
    assert_eq!(label(&h), "Tab Issues: 1 problem, 6 of 6");
    // The sign before the count is a glyph the interface's fonts draw.
    let has = h.ctx.fonts_mut(|f| f.characters(&egui::FontFamily::Proportional).contains_key(&'⚠'));
    assert!(has, "the fonts draw ⚠");
}

#[test]
fn print_sends_every_page_to_the_chosen_printer_and_keeps_the_settings() {
    let (mut app, jobs) = app();
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "printer", json!("Office"));
    set(&mut app, "copies", json!(2));
    set(&mut app, "marks", json!({"trim": true}));
    let undo = app.session.active().unwrap().history.undo.len();
    let r = super::confirm(&mut app).unwrap();
    assert!(app.ui.dialog.is_none(), "Print closes the dialog");
    assert_eq!((r["pages"].clone(), r["printed"].clone(), r["printer"].clone()), (json!(6), json!(true), json!("Office")));
    let jobs = jobs.borrow();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].0.as_deref(), Some("Office"));
    assert_eq!(pages(&jobs[0].2), 6, "3 artboards × 2 copies");
    assert_eq!(app.ui.status, "Sent to Office");
    // The settings are kept with the document as one undo step.
    let st = app.session.active().unwrap();
    assert_eq!(st.history.undo.len(), undo + 1);
    let saved = st.doc.print_setup.as_ref().unwrap();
    assert_eq!((saved["copies"].clone(), saved["marks"]["trim"].clone(), saved["marks"]["weight"].clone()), (json!(2), json!(true), json!(0.25)));
    // The next Print starts from them.
    app.run("file.print", json!({})).unwrap();
    assert_eq!(dialog(&mut app).fields["copies"], 2);
}

#[test]
fn the_dialog_opens_on_the_printer_used_last() {
    let (mut app, _jobs) = app();
    app.run("file.print", json!({})).unwrap();
    assert_eq!(dialog(&mut app).str("printer"), "Proofer", "nothing remembered yet: the system's default");
    set(&mut app, "printer", json!("Office"));
    super::confirm(&mut app).unwrap();
    assert_eq!(app.session.prefs.last_printer, "Office");
    app.run("file.print", json!({})).unwrap();
    assert_eq!(dialog(&mut app).str("printer"), "Office");
}

#[test]
fn a_printer_that_is_gone_falls_back_to_the_default() {
    let (mut app, _jobs) = app();
    app.run("prefs.set", json!({"key": "lastPrinter", "value": "Gone"})).unwrap();
    app.run("file.print", json!({})).unwrap();
    assert_eq!(dialog(&mut app).str("printer"), "Proofer");
    assert!(!dialog(&mut app).bool("toFile"));
}

#[test]
fn printing_to_a_pdf_file_does_not_change_the_remembered_printer() {
    let written: Written = Rc::default();
    let w = written.clone();
    let jobs = Jobs::default();
    let services = Services {
        print: Some(Box::new(MockPrint(jobs.clone()))),
        pick_save: Some(Box::new(|pick: &crate::FilePick| Some(format!("/tmp/{}", pick.name)))),
        write: Some(Box::new(move |p: &str, b: &[u8]| {
            w.borrow_mut().push((p.to_string(), b.to_vec()));
            Ok(())
        })),
        ..Default::default()
    };
    let mut app = VectorcraftApp::new(Session::new(), services);
    app.run("file.new", json!({"width": 100, "height": 80})).unwrap();
    app.run("prefs.set", json!({"key": "lastPrinter", "value": "Office"})).unwrap();
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "printer", json!("Proofer"));
    set(&mut app, "toFile", json!(true));
    let r = super::confirm(&mut app).unwrap();
    assert_eq!(r["printed"], json!(false));
    assert_eq!(written.borrow().len(), 1, "saved as a PDF");
    assert!(jobs.borrow().is_empty(), "nothing went to a printer");
    assert_eq!(app.session.prefs.last_printer, "Office");
}

#[test]
fn done_keeps_the_settings_without_printing_and_bad_settings_keep_the_dialog() {
    let (mut app, jobs) = app();
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "artboards", json!("range"));
    set(&mut app, "range", json!("7"));
    set(&mut app, "discard", json!(true));
    assert!(super::confirm(&mut app).is_err(), "artboard 7 doesn't exist");
    assert!(app.session.active().unwrap().doc.print_setup.is_none(), "nothing kept");
    assert!(!dialog(&mut app).fields.contains_key("discard"), "Done's press doesn't stick to the dialog");
    set(&mut app, "range", json!("2-3"));
    set(&mut app, "discard", json!(true));
    super::confirm(&mut app).unwrap();
    assert!(app.ui.dialog.is_none());
    assert!(jobs.borrow().is_empty(), "Done doesn't print");
    let saved = app.session.active().unwrap().doc.print_setup.clone().unwrap();
    assert_eq!((saved["artboards"].clone(), saved["range"].clone()), (json!("range"), json!("2-3")));
    // Agents print without the dialog; the default printer when none is named.
    let r = app.run("file.print", json!({"settings": {"copies": 3}})).unwrap();
    assert_eq!(r["pages"], 6);
    assert_eq!(jobs.borrow()[0].0, None);
    assert_eq!(pages(&jobs.borrow()[0].2), 6, "artboards 2-3 × 3 copies");
    let p = app.run("print.printers", json!({})).unwrap();
    assert_eq!(
        (p["printers"][1]["name"].clone(), p["printers"][1]["default"].clone(), p["service"].clone()),
        (json!("Proofer"), json!(true), json!(true))
    );
    assert!(!crate::menus::enabled(&app, "print.printerSetup"), "the mock has no settings to open");
}

/// A print queue that puts each page on the paper as it is, as `lp` does.
struct UprightQueue(Jobs);

impl PrintService for UprightQueue {
    fn printers(&mut self) -> Vec<Printer> {
        vec![]
    }

    fn print(&mut self, job: &PrintJob) -> Result<String, String> {
        MockPrint(self.0.clone()).print(job)
    }

    fn turns_landscape(&self) -> bool {
        false
    }
}

#[test]
fn a_landscape_job_goes_upright_to_a_queue_that_does_not_turn_it() {
    let sizes = |pdf: &[u8]| vectorcraft_pdf::info(pdf, None).unwrap().pages.iter().map(|p| (p.width, p.height)).collect::<Vec<_>>();
    let landscape = json!({"settings": {"autoRotate": false, "orientation": "landscape", "artboards": "range", "range": "1"}});
    // The desktop's queue: Letter upright, the art turned on it.
    let jobs = Jobs::default();
    let services = Services { print: Some(Box::new(UprightQueue(jobs.clone()))), ..Default::default() };
    let mut desktop = VectorcraftApp::new(Session::new(), services);
    desktop.run("file.new", json!({"width": 120, "height": 90})).unwrap();
    desktop.run("file.print", landscape.clone()).unwrap();
    assert_eq!(sizes(&jobs.borrow()[0].2), [(612.0, 792.0)]);
    // A service that turns pages itself (the browser's dialog) gets the landscape page.
    let (mut app, jobs) = app();
    app.run("file.print", landscape).unwrap();
    assert_eq!(sizes(&jobs.borrow()[0].2), [(792.0, 612.0)]);
}

#[test]
fn without_a_print_service_print_saves_a_pdf() {
    let written: Written = Rc::default();
    let w = written.clone();
    let services = Services {
        pick_save: Some(Box::new(|pick: &crate::FilePick| Some(format!("/tmp/{}", pick.name)))),
        write: Some(Box::new(move |p: &str, b: &[u8]| {
            w.borrow_mut().push((p.to_string(), b.to_vec()));
            Ok(())
        })),
        ..Default::default()
    };
    let mut app = VectorcraftApp::new(Session::new(), services);
    app.run("file.new", json!({"width": 100, "height": 80})).unwrap();
    app.run("file.print", json!({})).unwrap();
    let d = dialog(&mut app);
    assert!(d.bool("toFile"), "no printers here: PDF File");
    frame(&mut app);
    let r = super::confirm(&mut app).unwrap();
    assert_eq!((r["printed"].clone(), r["pages"].clone()), (json!(false), json!(1)));
    let w = written.borrow();
    assert_eq!(w.len(), 1);
    assert!(w[0].0.ends_with(".pdf"), "{}", w[0].0);
    assert_eq!(pages(&w[0].1), 1);
    assert!(app.ui.status.starts_with("Saved /tmp/"), "{}", app.ui.status);
    // Printing straight to a path writes it through the app too.
    drop(w);
    let r = app.run("file.print", json!({"path": "/tmp/job.pdf", "settings": {"copies": 2}})).unwrap();
    assert_eq!((r["path"].clone(), r["pages"].clone()), (json!("/tmp/job.pdf"), json!(2)));
    assert_eq!(written.borrow()[1].0, "/tmp/job.pdf");
    assert!(app.run("print.printerSetup", json!({})).is_err());
    assert_eq!(app.run("print.printers", json!({})).unwrap(), json!({"printers": [], "service": false, "setup": false}));
    // The job goes to a file whatever `toFile` says: Print to File shows it, checked and disabled,
    // and the destination reads PDF File.
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "toFile", json!(false));
    let h = harness(app);
    let to_file = h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Print to File");
    assert_eq!(to_file.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    assert!(to_file.accesskit_node().is_disabled());
    assert_eq!(value_of(&h, "Printer:"), "PDF File");
}

#[test]
fn dragging_the_preview_moves_the_placement_on_the_paper() {
    let (mut app, _) = app();
    // The page as the preview shows it, for each way the paper can be turned.
    for (settings, page_move) in [
        (json!({}), (10.0, 5.0)),
        (json!({"autoRotate": false, "orientation": "portraitFlipped"}), (10.0, 5.0)),
        (json!({"output": {"emulsion": "down"}, "transverse": true}), (-4.0, 7.0)),
        (json!({"scaling": "custom", "scale": {"width": 50, "height": 200}}), (6.0, -8.0)),
    ] {
        let before = app.session.execute("print.preview", &json!({ "settings": settings })).unwrap();
        let sheet = &before["sheets"][0];
        let mut d = Dialog::new(KIND, settings.clone());
        super::print::move_placement(&mut d, sheet, page_move);
        let moved = super::print::settings(&d);
        let after = app.session.execute("print.preview", &json!({ "settings": moved })).unwrap();
        let (t0, t1) = (&before["sheets"][0]["trim"], &after["sheets"][0]["trim"]);
        let delta = (t1[0].as_f64().unwrap() - t0[0].as_f64().unwrap(), t1[1].as_f64().unwrap() - t0[1].as_f64().unwrap());
        assert!((delta.0 - page_move.0).abs() < 0.02 && (delta.1 - page_move.1).abs() < 0.02, "{settings}: moved {delta:?}, dragged {page_move:?}");
    }
}

#[test]
fn the_control_channel_still_fills_and_confirms_the_dialog() {
    let (mut app, jobs) = app();
    let ctx = egui::Context::default();
    let call = |app: &mut VectorcraftApp, method: &str, params: Value| {
        let (req, _) = crate::control::ControlRequest::new(method, params);
        let crate::control::Outcome::Done(r) = crate::control::handle(app, &ctx, &req) else { panic!("not done") };
        assert_eq!(r["ok"], true, "{method}: {r}");
        r["result"].clone()
    };
    call(&mut app, "engine.execute", json!({"command": "file.print"}));
    call(&mut app, "ui.dialog.set", json!({"field": "copies", "value": 3}));
    call(&mut app, "ui.dialog.set", json!({"field": "artboards", "value": "ignore"}));
    let r = call(&mut app, "ui.dialog.confirm", json!({}));
    assert_eq!(r["pages"], 3);
    assert_eq!(pages(&jobs.borrow()[0].2), 3);
    // Done through the channel, and Cancel.
    call(&mut app, "engine.execute", json!({"command": "file.print"}));
    call(&mut app, "ui.dialog.set", json!({"field": "copies", "value": 4}));
    call(&mut app, "ui.dialog.cancel", json!({}));
    assert_eq!(app.session.active().unwrap().doc.print_setup.as_ref().unwrap()["copies"], 3, "Cancel keeps nothing");
    call(&mut app, "engine.execute", json!({"command": "file.print"}));
    call(&mut app, "ui.dialog.set", json!({"field": "discard", "value": true}));
    call(&mut app, "ui.dialog.set", json!({"field": "copies", "value": 5}));
    call(&mut app, "ui.dialog.confirm", json!({}));
    assert_eq!(app.session.active().unwrap().doc.print_setup.as_ref().unwrap()["copies"], 5);
    assert!(app.ui.dialog.is_none(), "discard: true is still Done: it keeps the settings and closes");
    assert_eq!(jobs.borrow().len(), 1);
    // Apply (`apply: true`, then confirm) keeps the settings and leaves the dialog open; confirm
    // alone is still Print.
    call(&mut app, "engine.execute", json!({"command": "file.print"}));
    assert!(super::field_names(dialog(&mut app)).contains(&"apply".to_string()), "agents find Apply's field");
    call(&mut app, "ui.dialog.set", json!({"field": "apply", "value": true}));
    call(&mut app, "ui.dialog.set", json!({"field": "copies", "value": 6}));
    call(&mut app, "ui.dialog.confirm", json!({}));
    assert_eq!(app.session.active().unwrap().doc.print_setup.as_ref().unwrap()["copies"], 6);
    assert_eq!(app.ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND), "Apply doesn't close");
    assert!(!dialog(&mut app).fields.contains_key("apply"), "Apply's press doesn't stick to the dialog");
    assert_eq!(jobs.borrow().len(), 1, "Apply doesn't print");
    call(&mut app, "ui.dialog.confirm", json!({}));
    assert!(app.ui.dialog.is_none());
    assert_eq!(jobs.borrow().len(), 2, "confirm prints");
}

#[test]
fn an_imposed_sheet_is_summed_up_without_a_slot_one_note_and_cannot_be_dragged() {
    let (mut app, _) = app();
    let plain = app.session.execute("print.preview", &json!({})).unwrap();
    assert_eq!(super::print::imposition_note(&plain), None);
    assert!(super::print::draggable(&plain["sheets"][0]));
    let imposed = app.session.execute("print.preview", &json!({"settings": {"imposition": {"columns": 2, "rows": 2}}})).unwrap();
    // The thumbnail draws every slot now: no note that it shows slot 1 only.
    assert_eq!(super::print::imposition_note(&imposed).as_deref(), Some("Imposition 2 × 2, 3 sheets"));
    assert!(!super::print::draggable(&imposed["sheets"][0]), "dragging would edit the placement, which imposition ignores");
    // The Issues tab and the thumbnail draw with it.
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "imposition", json!({"columns": 2, "rows": 2}));
    set(&mut app, "__section", json!("Issues"));
    frame(&mut app);
    assert!(app.ui.dialog.is_some());
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "Imposition {columns} × {rows}, {sheets} sheets"), "Imposição {columns} × {rows}, {sheets} folha(s)");
}

// ---------- the General tab ----------

/// The text of the node labelled `label`, as a combo box shows it.
fn value_of(h: &egui_kittest::Harness<'static, VectorcraftApp>, label: &str) -> String {
    h.query_all_by_label(label).filter_map(|n| n.accesskit_node().value()).next().unwrap_or_default()
}

/// A mock whose printers have system settings to open.
struct WithSetup(Jobs);

impl PrintService for WithSetup {
    fn printers(&mut self) -> Vec<Printer> {
        MockPrint(self.0.clone()).printers()
    }

    fn print(&mut self, job: &PrintJob) -> Result<String, String> {
        MockPrint(self.0.clone()).print(job)
    }

    fn has_setup(&self) -> bool {
        true
    }
}

fn has(h: &egui_kittest::Harness<'static, VectorcraftApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

#[test]
fn general_shows_destination_range_copies_and_style() {
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    for label in [
        "Destination",
        "Printer:",
        "Orientation:",
        "Print to File",
        "Print Range",
        "Current Document",
        "Current Page",
        "Pages:",
        "Copies",
        "Number of Copies:",
        "Collate",
        "Reverse Order",
        "Print style:",
        "Save As…",
    ] {
        assert!(has(&h, label), "General has {label}");
    }
    // What the engine can't tell is left out; so is the old preset row's name, and the gear when
    // there is nothing to open.
    for label in ["Status:", "Location:", "Comment:", "Print Preset:", "Save Preset…", "Printer settings"] {
        assert!(!has(&h, label), "{label} is not on General");
    }
    assert_eq!(value_of(&h, "Printer:"), "Proofer", "the system's default printer");
    assert_eq!(value_of(&h, "Print style:"), "[Default]");
    // The settings differ from the style: Custom (not saved).
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("copies".into(), json!(4));
    h.run_steps(3);
    assert_eq!(value_of(&h, "Print style:"), "Custom (not saved)");
    // Print to File shows PDF File as the destination.
    h.get_by_label("Print to File").click();
    h.run_steps(3);
    assert!(h.state().ui.dialog.as_ref().unwrap().bool("toFile"));
    assert_eq!(value_of(&h, "Printer:"), "PDF File");
    // The printer and the style are General's only: another tab has neither.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Layout"));
    h.run_steps(3);
    for label in ["Printer:", "Print style:", "Number of Copies:"] {
        assert!(!has(&h, label), "{label} is not on Layout");
    }
    // The gear shows with printer settings to open, and opens them.
    let jobs = Jobs::default();
    let services = Services { print: Some(Box::new(WithSetup(jobs))), ..Default::default() };
    let mut app = VectorcraftApp::new(Session::new(), services);
    app.run("file.new", json!({"width": 120, "height": 90})).unwrap();
    app.run("file.print", json!({})).unwrap();
    let h = harness(app);
    assert!(has(&h, "Printer settings"), "the gear");
    // Brazilian Portuguese.
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    for (en, br) in [
        ("Print style:", "Estilo de impressão:"),
        ("Save As…", "Salvar como…"),
        ("Custom (not saved)", "Personalizado (não salvo)"),
        ("Destination", "Destino"),
        ("Print Range", "Intervalo de impressão"),
        ("Current Document", "Documento atual"),
        ("Current Page", "Página atual"),
        ("Pages:", "Páginas:"),
        ("Number of Copies:", "Número de cópias:"),
        ("Print to File", "Imprimir em arquivo"),
        ("Printer settings", "Configurações da impressora"),
    ] {
        assert_eq!(crate::i18n::tr(pt, en), br);
    }
}

#[test]
fn current_page_prints_the_active_artboard() {
    let (mut app, jobs) = app();
    crate::panels::artboards::select(&mut app, 1);
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    let field = |h: &egui_kittest::Harness<'static, VectorcraftApp>, k: &str| h.state().ui.dialog.as_ref().unwrap().fields[k].clone();
    let radio = |h: &egui_kittest::Harness<'static, VectorcraftApp>, label: &str| {
        h.get_by_role_and_label(egui::accesskit::Role::RadioButton, label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    assert!(radio(&h, "Current Document"), "it opens on All");
    assert_eq!(field(&h, "artboards"), "all");
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Current Page").click();
    h.run_steps(3);
    assert_eq!((field(&h, "artboards"), field(&h, "range")), (json!("range"), json!("2")), "the active artboard, 1-based");
    assert!(radio(&h, "Current Page"));
    // Pages takes a range of its own.
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Pages:").click();
    h.run_steps(3);
    assert!(radio(&h, "Pages:"), "Pages stays chosen though its text is the active page");
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("range".into(), json!("1, 3"));
    h.run_steps(3);
    assert!(radio(&h, "Pages:"));
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Current Page").click();
    h.run_steps(3);
    assert_eq!(field(&h, "range"), "2");
    // Print sends that one artboard.
    let app = h.state_mut();
    super::confirm(app).unwrap();
    assert_eq!(pages(&jobs.borrow()[0].2), 1);
    assert_eq!(app.session.active().unwrap().doc.print_setup.as_ref().unwrap()["range"], "2");
}

/// The widths of the pages in a job.
fn page_shapes(pdf: &[u8]) -> Vec<bool> {
    vectorcraft_pdf::info(pdf, None).unwrap().pages.iter().map(|p| p.width > p.height).collect()
}

#[test]
fn collate_changes_the_drawing_and_the_order() {
    let (mut app, jobs) = app();
    // Artboard 2 is portrait: the order shows in which pages are turned.
    app.run("artboard.setProps", json!({"index": 1, "width": 90, "height": 120})).unwrap();
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "copies", json!(2));
    let mut h = harness(app);
    let drawing = |h: &egui_kittest::Harness<'static, VectorcraftApp>| {
        let labels = h.get_all_by_role(egui::accesskit::Role::Image).filter_map(|n| n.accesskit_node().label());
        labels.filter(|l| l.starts_with("Copies")).collect::<Vec<_>>()
    };
    // Collate is on by default: 1 2 3, 1 2 3.
    assert_eq!(drawing(&h), ["Copies print as 1 2 3, 1 2 3"]);
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("collate".into(), json!(false));
    h.run_steps(3);
    assert_eq!(drawing(&h), ["Copies print as 1 1, 2 2, 3 3"], "the drawing follows Collate");
    // The order the printer gets: landscape, portrait, landscape per copy.
    let app = h.state_mut();
    super::confirm(app).unwrap();
    assert_eq!(page_shapes(&jobs.borrow()[0].2), [true, true, false, false, true, true], "1 1, 2 2, 3 3");
    app.run("file.print", json!({})).unwrap();
    set(app, "copies", json!(2));
    set(app, "collate", json!(true));
    super::confirm(app).unwrap();
    assert_eq!(page_shapes(&jobs.borrow()[1].2), [true, false, true, true, false, true], "1 2 3, 1 2 3");
}

#[test]
fn orientation_says_printer_default_with_auto_rotate() {
    fn fields<'a>(h: &'a mut egui_kittest::Harness<'static, VectorcraftApp>) -> &'a mut Dialog {
        h.state_mut().ui.dialog.as_mut().unwrap()
    }
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    // Auto-Rotate is on: the printer's default, and the page's way.
    assert_eq!(fields(&mut h).fields["autoRotate"], true);
    assert_eq!(value_of(&h, "Orientation:"), "Printer default (Landscape)");
    // Off, it says the orientation set.
    fields(&mut h).fields.insert("autoRotate".into(), json!(false));
    fields(&mut h).fields.insert("orientation".into(), json!("landscape"));
    h.run_steps(3);
    assert_eq!(value_of(&h, "Orientation:"), "Landscape");
    fields(&mut h).fields.insert("orientation".into(), json!("portrait"));
    h.run_steps(3);
    assert_eq!(value_of(&h, "Orientation:"), "Portrait");
    // Picking Printer default turns Auto-Rotate on again.
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Orientation:").click();
    h.run_steps(3);
    h.get_by_label_contains("Printer default").click();
    h.run_steps(3);
    assert_eq!(fields(&mut h).fields["autoRotate"], true);
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "Printer default ({orientation})"), "Padrão da impressora ({orientation})");
}

#[test]
fn ignore_artboards_keeps_the_range_and_general_says_so() {
    let (mut app, _) = app();
    crate::panels::artboards::select(&mut app, 2);
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "artboards", json!("range"));
    set(&mut app, "range", json!("1, 3"));
    let mut h = harness(app);
    let field = |h: &egui_kittest::Harness<'static, VectorcraftApp>, k: &str| h.state().ui.dialog.as_ref().unwrap().fields[k].clone();
    let radios = |h: &egui_kittest::Harness<'static, VectorcraftApp>| {
        h.get_all_by_role(egui::accesskit::Role::RadioButton)
            .map(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
            .collect::<Vec<_>>()
    };
    assert_eq!(radios(&h), [false, false, true], "Pages");
    // Ignore Artboards (Layout) on...
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Layout"));
    h.run_steps(3);
    h.get_by_label("Ignore Artboards (all the art as one page)").click();
    h.run_steps(3);
    assert_eq!(field(&h, "artboards"), "ignore");
    // ...General doesn't take a range: the radios say so instead of all standing unselected.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("General"));
    h.run_steps(3);
    assert!(has(&h, "Ignore Artboards is on (Layout tab)"));
    for n in h.get_all_by_role(egui::accesskit::Role::RadioButton) {
        assert!(n.accesskit_node().is_disabled(), "the range doesn't apply");
    }
    // ...off again, the range comes back as it was.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Layout"));
    h.run_steps(3);
    h.get_by_label("Ignore Artboards (all the art as one page)").click();
    h.run_steps(3);
    assert_eq!((field(&h, "artboards"), field(&h, "range")), (json!("range"), json!("1, 3")));
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("General"));
    h.run_steps(3);
    assert!(!has(&h, "Ignore Artboards is on (Layout tab)"));
    assert_eq!(radios(&h), [false, false, true]);
    // From All it goes back to All.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("artboards".into(), json!("all"));
    h.run_steps(3);
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("artboards".into(), json!("ignore"));
    h.run_steps(3);
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Layout"));
    h.run_steps(3);
    h.get_by_label("Ignore Artboards (all the art as one page)").click();
    h.run_steps(3);
    assert_eq!(field(&h, "artboards"), "all");
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "Ignore Artboards is on (Layout tab)"), "Ignorar pranchetas está ligado (aba Layout)");
}

#[test]
fn a_click_on_a_tab_moves_the_focus_to_it() {
    use egui::accesskit::Role;
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    h.get_by_role_and_label(Role::Tab, "Tab Layout, 4 of 6").click();
    h.run_steps(4);
    assert_eq!(tab_of(&h), "Layout");
    assert!(h.get_by_role_and_label(Role::Tab, &chosen("Layout", 4)).is_focused(), "the click focused the tab");
    // So the arrows work right after the click.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(tab_of(&h), "Prepress");
    assert!(h.get_by_role_and_label(Role::Tab, &chosen("Prepress", 5)).is_focused());
}

// ---------- the Layout tab ----------

type PrintHarness = egui_kittest::Harness<'static, VectorcraftApp>;

/// The Print dialog on the Layout tab, with `imposition` in its fields when it isn't null.
fn layout_harness(imposition: Value) -> PrintHarness {
    let (mut app, _) = app();
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "__section", json!("Layout"));
    if !imposition.is_null() {
        set(&mut app, "imposition", imposition);
    }
    harness(app)
}

fn print_field(h: &PrintHarness, k: &str) -> Value {
    h.state().ui.dialog.as_ref().unwrap().fields.get(k).cloned().unwrap_or(Value::Null)
}

/// Scrolls the tab to the node `label` and clicks it.
fn click_scrolled(h: &mut PrintHarness, role: egui::accesskit::Role, label: &str) {
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(role, label).click();
    h.run_steps(3);
}

/// Types `text` into the number field `label` and commits it by leaving the field (Enter would
/// press the dialog's Print).
fn type_in(h: &mut PrintHarness, label: &str, text: &str) {
    click_scrolled(h, egui::accesskit::Role::TextInput, label);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, label).type_text(text);
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
}

#[test]
fn layout_sets_the_same_imposition_fields_as_the_preview() {
    use egui::accesskit::Role;
    let mut h = layout_harness(Value::Null);
    for label in ["Imposition", "Columns:", "Rows:", "H gap:", "V gap:", "Pages:", "Edit in Print Preview…", "Same settings as Print Preview"] {
        assert!(has(&h, label), "Layout has {label}");
    }
    // A 1 × 1 grid is no imposition: no field, and the gaps wait for a grid.
    assert_eq!(print_field(&h, "imposition"), Value::Null);
    assert!(h.get_by_role_and_label(Role::TextInput, "H gap:").accesskit_node().is_disabled());
    // The grid, like the preview's bar: whole numbers within 1–50.
    type_in(&mut h, "Columns:", "3");
    type_in(&mut h, "Rows:", "2");
    let i = print_field(&h, "imposition");
    assert_eq!((i["columns"].clone(), i["rows"].clone()), (json!(3), json!(2)));
    type_in(&mut h, "Rows:", "99");
    assert_eq!(print_field(&h, "imposition")["rows"], 50);
    type_in(&mut h, "Rows:", "2");
    // The gaps are millimetres to a hundredth kept in points, 0–50 mm.
    type_in(&mut h, "H gap:", "2.5");
    let pt = print_field(&h, "imposition")["gapX"].as_f64().unwrap();
    assert!((pt - vectorcraft_doc::Unit::Millimeters.to_pt(2.5)).abs() < 1e-9, "{pt}");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "H gap:").value().as_deref(), Some("2.5"));
    type_in(&mut h, "V gap:", "80");
    assert!((print_field(&h, "imposition")["gapY"].as_f64().unwrap() - vectorcraft_pdf::MAX_GAP).abs() < 1e-9);
    // The page mode is the fill.
    assert_eq!(value_of(&h, "Pages:"), "One sheet per page");
    click_scrolled(&mut h, Role::ComboBox, "Pages:");
    h.get_by_label_contains("In sequence").click();
    h.run_steps(3);
    assert_eq!(print_field(&h, "imposition")["fill"], "sequence");
    assert_eq!(value_of(&h, "Pages:"), "In sequence");
    // The preview reads the same settings.
    let before = print_field(&h, "imposition");
    click_scrolled(&mut h, Role::Button, "Edit in Print Preview…");
    assert_eq!(h.state().ui.dialog.as_ref().unwrap().kind, "printPreview");
    assert_eq!(print_field(&h, "imposition"), before);
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Columns:").value().as_deref(), Some("3"));
    // 1 × 1 turns the imposition off, as in the preview.
    let mut h = layout_harness(json!({"columns": 2, "rows": 1}));
    type_in(&mut h, "Columns:", "1");
    assert_eq!(print_field(&h, "imposition"), Value::Null);
    // Brazilian Portuguese.
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    for (en, br) in [
        ("Imposition", "Imposição"),
        ("Edit in Print Preview…", "Editar na Visualizar impressão…"),
        ("Same settings as Print Preview", "É a mesma configuração da Visualizar impressão"),
        ("One sheet per page", "Uma folha por página"),
        ("Choose per slot", "Escolher por casa"),
        ("In sequence", "Em sequência"),
    ] {
        assert_eq!(crate::i18n::tr(pt, en), br);
    }
}

#[test]
fn edit_in_print_preview_opens_it_on_the_imposition_tool() {
    // Imposition off: the preview opens on Selection by itself, the button asks for Imposition.
    let mut h = layout_harness(Value::Null);
    click_scrolled(&mut h, egui::accesskit::Role::Button, "Edit in Print Preview…");
    let d = h.state().ui.dialog.as_ref().unwrap();
    assert_eq!((d.kind.as_str(), d.str("__tool")), ("printPreview", "impose".to_string()));
    assert_eq!(d.str("__from"), "print", "Close comes back to the Print dialog");
    // The Print dialog's settings carry over.
    let mut h = layout_harness(json!({"columns": 2, "rows": 2, "fill": "custom"}));
    click_scrolled(&mut h, egui::accesskit::Role::Button, "Edit in Print Preview…");
    assert_eq!(print_field(&h, "imposition")["fill"], "custom");
    assert_eq!(print_field(&h, "__tool"), "impose");
}

#[test]
fn imposition_disables_position_and_scale_with_a_hint() {
    use egui::accesskit::Role;
    const HINT: &str = "With imposition, each slot is the size of the artboard";
    let disabled = |h: &PrintHarness| {
        (
            h.get_by_role_and_label(Role::ComboBox, "Scaling:").accesskit_node().is_disabled(),
            h.get_all_by_role_and_label(Role::TextInput, "Scale:").all(|n| n.accesskit_node().is_disabled()),
        )
    };
    let h = layout_harness(Value::Null);
    assert!(!has(&h, HINT));
    assert_eq!(disabled(&h), (false, true), "the scale waits for Custom scaling");
    let mut h = layout_harness(json!({"columns": 2, "rows": 1}));
    assert!(has(&h, HINT));
    assert_eq!(disabled(&h), (true, true));
    // Placement's X and Y are disabled too, and Custom scaling doesn't enable the scale.
    let x = |h: &PrintHarness| h.get_all_by_role_and_label(Role::TextInput, "Placement:").all(|n| n.accesskit_node().is_disabled());
    assert!(x(&h));
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("scaling".into(), json!("custom"));
    h.run_steps(3);
    assert!(h.get_all_by_role_and_label(Role::TextInput, "Scale:").all(|n| n.accesskit_node().is_disabled()));
    // Off again, they come back.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.remove("imposition");
    h.run_steps(3);
    assert!(!has(&h, HINT));
    assert!(!x(&h));
    assert!(h.get_all_by_role_and_label(Role::TextInput, "Scale:").all(|n| !n.accesskit_node().is_disabled()));
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, HINT), "Com a imposição, cada casa tem o tamanho da prancheta");
}

// ---------- the Issues tab, the summary and the buttons ----------

/// An app with `n` artboards `width` × `height` pt and a rectangle, printing through the mock.
fn sized_app(n: u32, width: u32, height: u32) -> (VectorcraftApp, Jobs) {
    let jobs = Jobs::default();
    let services = Services { print: Some(Box::new(MockPrint(jobs.clone()))), ..Default::default() };
    let mut app = VectorcraftApp::new(Session::new(), services);
    app.run("file.new", json!({"width": width, "height": height, "artboards": n})).unwrap();
    app.run("shape.rectangle", json!({"x": 10, "y": 10, "width": 50, "height": 40})).unwrap();
    (app, jobs)
}

/// The Print dialog of `app` on tab `tab` with `fields` set.
fn print_harness(mut app: VectorcraftApp, tab: &str, fields: Value) -> PrintHarness {
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "__section", json!(tab));
    for (k, v) in fields.as_object().into_iter().flatten() {
        set(&mut app, k, v.clone());
    }
    harness(app)
}

/// What screen readers call the Issues tab.
fn issues_label(h: &PrintHarness) -> String {
    h.get_all_by_role(egui::accesskit::Role::Tab).last().and_then(|n| n.accesskit_node().label()).unwrap_or_default()
}

#[test]
fn issues_tab_counts_and_offers_fixes() {
    use egui::accesskit::Role;
    // A slot asking for page 9 of three: a warning, said in words, with the way to that slot.
    let (app, _) = app();
    let mut h = print_harness(app, "Issues", json!({"imposition": {"columns": 2, "rows": 3, "fill": "custom", "pages": [1, 1, 1, 1, 1, 9]}}));
    assert_eq!(issues_label(&h), "Tab Issues: 1 problem, 6 of 6, selected");
    assert!(has(&h, "Warning: Slot 6 asks for page 9, which doesn't print: it is left empty"), "Warning in words, not colour alone");
    // In Brazilian Portuguese, all of it: the slot's text is the dialog's, not the engine's.
    crate::i18n::set_current(crate::i18n::lang_from_tag("pt-BR").unwrap());
    h.run_steps(3);
    let slot_br = has(&h, "Aviso: A casa 6 pede a página 9, que não é impressa: ela fica vazia");
    let button_br = h.query_by_role_and_label(Role::Button, "Ir para a casa 6").is_some();
    crate::i18n::set_current(crate::i18n::Lang::EN);
    h.run_steps(3);
    assert!(slot_br && button_br, "the warning and its fix in pt-BR");
    click_scrolled(&mut h, Role::Button, "Go to slot 6");
    let d = h.state().ui.dialog.as_ref().unwrap();
    assert_eq!(d.kind, "printPreview", "Print Preview opens");
    assert_eq!((d.fields["__selected"].clone(), d.str("__tool"), d.str("__from")), (json!([5]), "impose".into(), "print".into()), "on that slot");
    // A grid the paper can't hold: an error, and the most that fits.
    let (app, _) = sized_app(1, 255, 142);
    let mut h = print_harness(app, "Issues", json!({"media": "a4", "imposition": {"columns": 3, "rows": 6}}));
    assert_eq!(issues_label(&h), "Tab Issues: 1 problem, 6 of 6, selected");
    assert!(has(&h, "Error: The 3 × 6 grid doesn't fit: this sheet holds at most 2 × 5"), "Error in words, not colour alone");
    crate::i18n::set_current(crate::i18n::lang_from_tag("pt-BR").unwrap());
    h.run_steps(3);
    let fit_br = has(&h, "Erro: A grade 3 × 6 não cabe: nesta folha cabem no máximo 2 × 5");
    crate::i18n::set_current(crate::i18n::Lang::EN);
    h.run_steps(3);
    assert!(fit_br, "Print Preview's band, translated");
    click_scrolled(&mut h, Role::Button, "Use the most that fits");
    let i = print_field(&h, "imposition");
    assert_eq!((i["columns"].clone(), i["rows"].clone()), (json!(2), json!(5)), "90 × 50 mm cards on A4");
    assert_eq!(h.state().ui.dialog.as_ref().unwrap().kind, KIND, "the dialog stays");
    assert_eq!(issues_label(&h), "Tab Issues: no problems, 6 of 6, selected");
    // An error the dialog can't put in words of its own: the engine's, without the command's prefix.
    let (seven, _) = self::app();
    let h = print_harness(seven, "Issues", json!({"artboards": "range", "range": "7"}));
    assert!(h.query_by_label_contains("Error: ").is_some());
    assert!(h.query_by_label_contains("invalid parameters").is_none() && h.query_by_label_contains("invalid PDF setting").is_none());
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    for (en, br) in [
        ("Go to slot {n}", "Ir para a casa {n}"),
        ("Use the most that fits", "Usar o máximo que cabe"),
        ("Error: {text}", "Erro: {text}"),
        ("Warning: {text}", "Aviso: {text}"),
        (
            "Slot {n} asks for page {page}, which doesn't print: it is left empty",
            "A casa {n} pede a página {page}, que não é impressa: ela fica vazia",
        ),
    ] {
        assert_eq!(crate::i18n::tr(pt, en), br);
    }
}

#[test]
fn apply_saves_without_closing_and_cancel_discards_the_rest() {
    use egui::accesskit::Role;
    let (mut app, jobs) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    let undo = |h: &PrintHarness| h.state().session.active().unwrap().history.undo.len();
    let saved = |h: &PrintHarness| h.state().session.active().unwrap().doc.print_setup.clone();
    let open = |h: &PrintHarness| h.state().ui.dialog.as_ref().map(|d| d.kind.clone());
    let (before, revision) = (undo(&h), h.state().session.active().unwrap().revision);
    // Apply with nothing changed keeps nothing: the document isn't touched.
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(3);
    assert_eq!(open(&h).as_deref(), Some(KIND), "Apply doesn't close");
    assert_eq!((saved(&h), undo(&h), h.state().session.active().unwrap().revision), (None, before, revision));
    // A change applied is kept with the document as one undo step; the dialog stays.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("copies".into(), json!(2));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(3);
    assert_eq!(open(&h).as_deref(), Some(KIND));
    assert_eq!((saved(&h).unwrap()["copies"].clone(), undo(&h)), (json!(2), before + 1));
    // Applied again unchanged: no second step.
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(3);
    assert_eq!(undo(&h), before + 1);
    // Cancel closes and drops what changed after the last Apply.
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("copies".into(), json!(3));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    assert_eq!(open(&h), None);
    assert_eq!(saved(&h).unwrap()["copies"], 2);
    assert!(jobs.borrow().is_empty(), "nothing printed");
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "Apply"), "Aplicar");
}

#[test]
fn the_summary_sits_above_the_buttons_and_turns_alert() {
    use egui::accesskit::Role;
    let (first, _) = app();
    let h = print_harness(first, "General", json!({}));
    let summary = h.get_by_label("3 sheets Letter · Proofer · 1 per sheet · cut marks: no").rect();
    let button = |label: &str| h.get_by_role_and_label(Role::Button, label).rect();
    // The buttons in a row under the summary: ?, Print Preview…, the thumbnail's toggle, then
    // Print, Cancel and Apply.
    let row = ["Print help", "Print Preview…", "Sheet thumbnail", "Print", "Cancel", "Apply"];
    for pair in row.windows(2) {
        assert!(button(pair[0]).center().x < button(pair[1]).center().x, "{} before {}", pair[0], pair[1]);
    }
    for label in row {
        assert!(summary.bottom() <= button(label).top(), "the summary is above {label}");
    }
    assert!(h.get_by_role_and_label(Role::Button, "Print help").accesskit_node().is_disabled(), "no print help page to open");
    // In the alert colour when there is a problem: a slot without its page, art past the paper's
    // edge, or settings that can't print.
    let (mut lines, _) = app();
    let d = |settings: Value| Dialog::new(KIND, settings);
    let line = |app: &mut VectorcraftApp, settings: Value| {
        let pv = app.session.execute("print.preview", &json!({ "settings": settings })).map_err(|e| e.to_string());
        super::print::summary_line(&d(settings), &pv, true)
    };
    assert!(!line(&mut lines, json!({})).1);
    assert!(line(&mut lines, json!({"imposition": {"columns": 2, "rows": 2, "fill": "custom", "pages": [1, 9]}})).1);
    assert!(line(&mut lines, json!({"scaling": "custom", "scale": {"width": 1000, "height": 1000}})).1);
    assert!(line(&mut lines, json!({"artboards": "range", "range": "7"})).1);
    // Print says why, as in Print Preview.
    let (missing, _) = app();
    let h = print_harness(missing, "General", json!({"imposition": {"columns": 2, "rows": 2, "fill": "custom", "pages": [1, 9]}}));
    assert!(h.query_by_role_and_label(Role::Button, "Print anyway (1 problem)").is_some());
    let (cards, _) = sized_app(1, 255, 142);
    let h = print_harness(cards, "General", json!({"media": "a4", "imposition": {"columns": 3, "rows": 6}}));
    assert!(h.get_by_role_and_label(Role::Button, "Doesn't fit the sheet").accesskit_node().is_disabled());
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    for (en, br) in [("Print help", "Ajuda de impressão"), ("Sheet thumbnail", "Miniatura da folha")] {
        assert_eq!(crate::i18n::tr(pt, en), br);
    }
}

#[test]
fn the_thumbnail_toggle_shows_and_hides_the_sheet() {
    use egui::accesskit::Role;
    let art = |h: &PrintHarness| h.ctx.tex_manager().read().allocated().filter(|(_, m)| m.name == super::print_preview::ART_TEXTURE).count();
    let (app, _) = app();
    let mut h = print_harness(app, "General", json!({"imposition": {"columns": 2, "rows": 2, "fill": "sequence"}}));
    h.run_steps(3);
    // Beside the tabs, the sheet as it prints: the art of every slot (pages 1, 2 and 3), as Print
    // Preview draws it.
    assert!(has(&h, "The sheet as it prints"));
    assert_eq!(art(&h), 3, "one texture per page on the sheet, not slot 1's only");
    let toggle = |h: &PrintHarness| h.get_by_role_and_label(Role::Button, "Sheet thumbnail").accesskit_node().toggled();
    assert_eq!(toggle(&h), Some(egui::accesskit::Toggled::True));
    h.get_by_role_and_label(Role::Button, "Sheet thumbnail").click();
    h.run_steps(3);
    assert!(!has(&h, "The sheet as it prints"), "hidden");
    assert!(!has(&h, "Next page"));
    assert_eq!(toggle(&h), Some(egui::accesskit::Toggled::False));
    assert_eq!(print_field(&h, "__thumbnail"), false);
    h.get_by_role_and_label(Role::Button, "Sheet thumbnail").click();
    h.run_steps(3);
    assert!(has(&h, "The sheet as it prints"), "shown again");
}

#[test]
fn tab_goes_from_the_tabs_into_the_content_then_the_buttons() {
    use egui::accesskit::Role;
    let (app, _) = app();
    let mut h = print_harness(app, "General", json!({}));
    h.get_by_role_and_label(Role::Tab, &chosen("General", 1)).focus();
    h.run_steps(2);
    // Where each of these first gets the focus, pressing Tab from the tab.
    let stops = [(Role::ComboBox, "Printer:"), (Role::Button, "Print Preview…"), (Role::Button, "Apply"), (Role::Button, "Next page")];
    let mut first = [None; 4];
    for step in 0..80 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        for (k, (role, label)) in stops.iter().enumerate() {
            if first[k].is_none() && h.query_by_role_and_label(*role, label).is_some_and(|n| n.is_focused()) {
                first[k] = Some(step);
            }
        }
    }
    assert_eq!(first[0], Some(0), "the tab's content first, not the sheet beside it: {first:?}");
    let order: Vec<usize> = first.iter().map(|s| s.expect("every stop is reached")).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "content, buttons, then the sheet: {order:?}");
}

#[test]
fn enter_in_a_field_commits_it_without_printing() {
    use egui::accesskit::Role;
    let (app, jobs) = app();
    let mut h = print_harness(app, "General", json!({}));
    click_scrolled(&mut h, Role::TextInput, "Number of Copies:");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Number of Copies:").type_text("4");
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND), "Enter in a field doesn't print");
    assert_eq!(print_field(&h, "copies"), 4, "it takes the value");
    assert!(jobs.borrow().is_empty());
}

#[test]
fn enter_prints_from_a_freshly_opened_print_dialog() {
    // Ctrl+P, then Enter: no field has the keyboard, so Enter is Print.
    let (mut app, jobs) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    assert!(h.ctx.memory(|m| m.focused()).is_none(), "opening the dialog focuses no field");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().ui.dialog.is_none(), "the dialog closes");
    assert_eq!(jobs.borrow().len(), 1, "the job is printed");
    // Print disabled (the grid doesn't fit the sheet): Enter does nothing.
    let (mut app, jobs) = sized_app(1, 255, 142);
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "media", json!("a4"));
    set(&mut app, "imposition", json!({"columns": 3, "rows": 6}));
    let mut h = harness(app);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND), "the dialog stays");
    assert!(jobs.borrow().is_empty(), "nothing prints");
}

// ---------- the final review's fixes ----------

/// Whether the radio `label` is chosen.
fn radio_on(h: &PrintHarness, label: &str) -> bool {
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn current_page_follows_the_active_artboard_when_the_dialog_opens_again() {
    use egui::accesskit::Role;
    let (mut app, jobs) = app();
    // Artboard 2 is portrait: the shape of the page printed says which artboard it is.
    app.run("artboard.setProps", json!({"index": 1, "width": 90, "height": 120})).unwrap();
    crate::panels::artboards::select(&mut app, 0);
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    h.get_by_role_and_label(Role::RadioButton, "Current Page").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Print").click();
    h.run_steps(3);
    assert!(h.state().ui.dialog.is_none());
    assert_eq!(page_shapes(&jobs.borrow()[0].2), [true], "artboard 1");
    // On artboard 2, Ctrl+P then Enter prints artboard 2: Current Page is the page you are on.
    crate::panels::artboards::select(h.state_mut(), 1);
    h.state_mut().run("file.print", json!({})).unwrap();
    h.run_steps(3);
    assert!(radio_on(&h, "Current Page"), "Current Page, not Pages: 1");
    assert_eq!(print_field(&h, "range"), "2");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().ui.dialog.is_none());
    assert_eq!(page_shapes(&jobs.borrow()[1].2), [false], "artboard 2");
    // Pages typed stay the pages typed, even when they are the page you are on.
    crate::panels::artboards::select(h.state_mut(), 2);
    h.state_mut().run("file.print", json!({})).unwrap();
    h.run_steps(3);
    assert!(radio_on(&h, "Current Page"));
    h.get_by_role_and_label(Role::RadioButton, "Pages:").click();
    h.run_steps(3);
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("range".into(), json!("1"));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Print").click();
    h.run_steps(3);
    crate::panels::artboards::select(h.state_mut(), 0);
    h.state_mut().run("file.print", json!({})).unwrap();
    h.run_steps(3);
    assert!(radio_on(&h, "Pages:"), "Pages: 1 on artboard 1 is still Pages");
    assert_eq!(print_field(&h, "range"), "1");
}

#[test]
fn a_preset_saved_with_current_page_keeps_no_page_number() {
    use egui::accesskit::Role;
    let (mut printing, _) = app();
    crate::panels::artboards::select(&mut printing, 1);
    printing.run("file.print", json!({})).unwrap();
    let mut h = harness(printing);
    h.get_by_role_and_label(Role::RadioButton, "Current Page").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Save As…").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Save").click();
    h.run_steps(3);
    let preset = &h.state().session.prefs.print_presets[0];
    assert_eq!(preset.settings.artboards, vectorcraft_pdf::PrintArtboards::All, "no fixed page in the preset");
    // The dialog still prints the page you are on, and says it is that preset.
    assert!(radio_on(&h, "Current Page"));
    assert_eq!(value_of(&h, "Print style:"), "Print Preset 1");
    // A preset's own range is pages typed, even when it is the page you are on.
    h.state_mut().run("print.presets.save", json!({"name": "Second", "settings": {"artboards": "range", "range": "2"}})).unwrap();
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("preset".into(), json!("Second"));
    h.run_steps(3);
    assert!(radio_on(&h, "Pages:"));
    assert_eq!(value_of(&h, "Print style:"), "Second");
    // The preset editor saves Current Page the same way.
    let (mut editor, _) = app();
    editor.run("ui.printPresetDialog", json!({"preset": "[Default]"})).unwrap();
    let mut h = harness(editor);
    h.get_by_role_and_label(Role::RadioButton, "Current Page").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Save Preset").click();
    h.run_steps(3);
    assert_eq!(h.state().session.prefs.print_presets[0].settings.artboards, vectorcraft_pdf::PrintArtboards::All);
}

#[test]
fn enter_after_a_click_on_a_tab_prints() {
    use egui::accesskit::Role;
    let (mut app, jobs) = app();
    app.run("file.print", json!({})).unwrap();
    let mut h = harness(app);
    h.get_by_role_and_label(Role::Tab, "Tab Layout, 4 of 6").click();
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Tab, &chosen("Layout", 4)).is_focused());
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().ui.dialog.is_none(), "Enter on a tab is Print");
    assert_eq!(jobs.borrow().len(), 1);
    // Print blocked: Enter on a tab does nothing.
    let (app, jobs) = sized_app(1, 255, 142);
    let mut h = print_harness(app, "General", json!({"media": "a4", "imposition": {"columns": 3, "rows": 6}}));
    h.get_by_role_and_label(Role::Tab, "Tab Layout, 4 of 6").click();
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_ref().map(|d| d.kind.as_str()), Some(KIND));
    assert!(jobs.borrow().is_empty());
}

#[test]
fn print_as_bitmap_is_on_general_and_composite() {
    use egui::accesskit::Role;
    let (app, _) = app();
    let mut h = print_harness(app, "General", json!({}));
    let on = |h: &PrintHarness| h.get_by_role_and_label(Role::CheckBox, "Print as Bitmap").accesskit_node().toggled();
    assert_eq!(on(&h), Some(egui::accesskit::Toggled::False));
    click_scrolled(&mut h, Role::CheckBox, "Print as Bitmap");
    assert_eq!(print_field(&h, "advanced")["printAsBitmap"], true, "the same setting as Composite's");
    h.state_mut().ui.dialog.as_mut().unwrap().fields.insert("__section".into(), json!("Composite"));
    h.run_steps(3);
    assert_eq!(on(&h), Some(egui::accesskit::Toggled::True), "Composite shows it on");
}

#[test]
fn layout_has_the_grid_cut_marks() {
    use egui::accesskit::Role;
    // A 1 × 1 grid: no cut lines to mark, as in Print Preview.
    let h = layout_harness(Value::Null);
    assert!(h.get_by_role_and_label(Role::CheckBox, "Cut marks").accesskit_node().is_disabled());
    let mut h = layout_harness(json!({"columns": 2, "rows": 1}));
    let on = |h: &PrintHarness| h.get_by_role_and_label(Role::CheckBox, "Cut marks").accesskit_node().toggled();
    assert_eq!(on(&h), Some(egui::accesskit::Toggled::True), "on unless turned off");
    click_scrolled(&mut h, Role::CheckBox, "Cut marks");
    assert_eq!(print_field(&h, "imposition")["cutMarks"], false);
    assert_eq!(on(&h), Some(egui::accesskit::Toggled::False));
    assert_eq!(print_field(&h, "__undo").as_array().map(Vec::len), Some(1), "an Undo step, as the preview's");
}

#[test]
fn the_pages_field_is_named() {
    use egui::accesskit::Role;
    let (app, _) = app();
    let h = print_harness(app, "General", json!({}));
    assert!(h.query_by_role_and_label(Role::TextInput, "Pages").is_some(), "named Pages, not by its placeholder");
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "Pages"), "Páginas");
}

#[test]
fn ctrl_z_after_a_preset_switch_brings_back_no_imposition_from_before_it() {
    // The imposition 4 × 4, then 2 × 2 (Layout), then the preset Plain (two copies, no imposition).
    let (mut app, _) = app();
    app.run("print.presets.save", json!({"name": "Plain", "settings": {"copies": 2}})).unwrap();
    app.run("file.print", json!({})).unwrap();
    set(&mut app, "imposition", json!({"columns": 4, "rows": 4}));
    let mut d = app.ui.dialog.take().unwrap();
    let ctx = egui::Context::default();
    super::print_preview::impose_bar::edit(&ctx, &mut d, |i| {
        i.columns = 2;
        i.rows = 2;
    });
    app.ui.dialog = Some(d);
    set(&mut app, "preset", json!("Plain"));
    frame(&mut app);
    assert_eq!(dialog(&mut app).fields["copies"], 2, "Plain is loaded");
    assert!(dialog(&mut app).fields.get("imposition").is_none_or(Value::is_null), "Plain has no imposition");
    // Print Preview's Ctrl+Z: at most the imposition the switch replaced, never the one before.
    super::print_preview::open_from_print(dialog(&mut app));
    let back = super::print_preview::undo(dialog(&mut app));
    let now = dialog(&mut app).fields.get("imposition").cloned().unwrap_or(Value::Null);
    assert!(!back || now["columns"] == 2, "Undo brought back {now}");
}

#[test]
fn use_the_most_that_fits_says_when_nothing_fits() {
    use egui::accesskit::Role;
    // An artboard larger than A4: not even one slot fits.
    let (app, _) = sized_app(1, 1000, 1000);
    let mut h = print_harness(app, "Issues", json!({"media": "a4", "imposition": {"columns": 2, "rows": 1}}));
    assert!(has(&h, "Error: The 2 × 1 grid doesn't fit this sheet"));
    click_scrolled(&mut h, Role::Button, "Use the most that fits");
    let i = print_field(&h, "imposition");
    assert_eq!((i["columns"].clone(), i["rows"].clone()), (json!(2), json!(1)), "unchanged");
    assert_eq!(h.state().ui.status, "No grid of slots fits this sheet");
    let pt = crate::i18n::lang_from_tag("pt-BR").unwrap();
    assert_eq!(crate::i18n::tr(pt, "No grid of slots fits this sheet"), "Nenhuma grade de casas cabe nesta folha");
}
