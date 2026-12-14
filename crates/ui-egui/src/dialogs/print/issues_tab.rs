//! The Print dialog's Issues tab: the problems first, each saying in words whether it is an Error
//! (the job can't print) or a Warning (it prints, but not as it should), with its fix when there is
//! one: Go to slot N (Print Preview opens on that slot, which asks for a page that doesn't print)
//! and Use the most that fits (the grid becomes the most slots the paper holds,
//! `print.imposition.most`; when not even one slot fits, the status bar says so). Then the pages and
//! the options changed from the defaults.
//!
//! The problems are the ones the tab's label counts ([`list`]): `print.preview`'s warnings, or the
//! reason the settings can't print. Nothing here is computed by the dialog: it reads the engine.
//! What the dialog knows, it says in the UI's language from the engine's numbers: a slot without
//! its page (`imposition.missing`, and the page the slot asks for) and a grid that doesn't fit (as
//! Print Preview's band says it). Any other warning or error is the engine's text, without the
//! technical prefix of the command that refused it.

use serde_json::Value;

use super::super::print_preview::{self, impose_bar};
use super::super::save_pdf::{heading, note, option_rows};
use super::{DEFAULTS, labelled, option_label, section_of, settings};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};

/// What a problem's button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fix {
    /// Open Print Preview on this slot (1-based).
    Slot(usize),
    /// Make the grid the most that fits the paper.
    MostThatFits,
}

/// What a problem is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum What {
    /// Slot `slot` (1-based) asks for page `page`, which doesn't print: it is left empty.
    Missing { slot: usize, page: u64 },
    /// The grid doesn't fit the paper.
    DoesntFit,
    /// What the engine says.
    Engine(String),
}

/// One problem of the job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Issue {
    /// An Error (the job can't print), else a Warning.
    pub error: bool,
    pub what: What,
    pub fix: Option<Fix>,
}

/// The problems of the job `pv` (`print.preview`'s result) lays out: each slot that asks for a page
/// that doesn't print (with the way to it), then the preview's other warnings; or the reason it
/// can't print (a grid that doesn't fit offers the most that fits). None for a preset edited
/// without a document, which has no pages to lay out.
pub(super) fn list(pv: &Result<Value, String>, has_doc: bool) -> Vec<Issue> {
    match pv {
        Ok(v) => {
            // The page each slot asks for (`imposition.pages`, across then down; 1 when unset).
            let asked = |slot: usize| v["settings"]["imposition"]["pages"].get(slot.wrapping_sub(1)).and_then(Value::as_u64).unwrap_or(1);
            let missing: Vec<(usize, u64)> = v["imposition"]["missing"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .filter_map(|n| usize::try_from(n).ok())
                .map(|slot| (slot, asked(slot)))
                .collect();
            // The engine's own warnings about those slots: the dialog says them itself.
            let theirs: Vec<String> =
                missing.iter().map(|(slot, page)| format!("slot {slot} asks for page {page}, which doesn't print: it is left empty")).collect();
            let slots = missing.iter().map(|&(slot, page)| Issue { error: false, what: What::Missing { slot, page }, fix: Some(Fix::Slot(slot)) });
            let others =
                v["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|w| !theirs.iter().any(|t| t == w)).map(|w| Issue {
                    error: false,
                    what: What::Engine(w.to_string()),
                    fix: None,
                });
            slots.chain(others).collect()
        }
        Err(_) if !has_doc => vec![],
        Err(e) if impose_bar::doesnt_fit(e) => vec![Issue { error: true, what: What::DoesntFit, fix: Some(Fix::MostThatFits) }],
        Err(e) => vec![Issue { error: true, what: What::Engine(reason(e)), fix: None }],
    }
}

/// Why settings can't print, as the engine says it, without the prefix of the command that refused
/// them (`invalid parameters for `print.preview`: invalid PDF setting: `), in the UI's language
/// where the catalogs have it.
pub(in crate::dialogs) fn reason(e: &str) -> String {
    let e = e.strip_prefix("invalid parameters for `print.preview`: ").unwrap_or(e);
    crate::i18n::msg(e.strip_prefix("invalid PDF setting: ").unwrap_or(e))
}

/// What problem `what` says, in the UI's language where the dialog knows it; `most` is the grid
/// that fits, for a grid that doesn't.
fn text_of(what: &What, d: &Dialog, most: Option<(u32, u32)>) -> String {
    match what {
        What::Missing { slot, page } => crate::i18n::fmt(
            tl!("Slot {n} asks for page {page}, which doesn't print: it is left empty"),
            &[("n", &slot.to_string()), ("page", &page.to_string())],
        ),
        What::DoesntFit => impose_bar::doesnt_fit_text(&impose_bar::current(d), most),
        What::Engine(text) => text.clone(),
    }
}

/// The line an imposed job adds under Pages (`None` without imposition): the grid and the sheets.
pub(in crate::dialogs) fn imposition_note(pv: &Value) -> Option<String> {
    let i = pv.get("imposition").filter(|i| i.is_object())?;
    let n = |k: &str| i[k].as_u64().unwrap_or(0).to_string();
    Some(crate::i18n::fmt(
        tl!("Imposition {columns} × {rows}, {sheets} sheets"),
        &[("columns", &n("columns")), ("rows", &n("rows")), ("sheets", &n("sheets"))],
    ))
}

/// Issues: the problems with their fixes, the pages, and the options changed.
pub(super) fn show(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, pv: &Result<Value, String>, has_doc: bool) {
    let t = Tokens::get(ui.ctx());
    heading(ui, tl!("Problems"));
    let issues = list(pv, has_doc);
    if issues.is_empty() {
        note(ui, tl!("None."));
    }
    let most = issues.iter().any(|i| i.what == What::DoesntFit).then(|| impose_bar::most_of(app, ui.ctx(), &settings(d))).flatten();
    let mut fix = None;
    for issue in &issues {
        ui.horizontal_wrapped(|ui| {
            let color = if issue.error { t.error } else { t.warning };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            super::super::print_summary::paint_alert(ui.painter(), rect, color);
            // Error or Warning in words: the colour alone doesn't say it.
            let text = if issue.error { tl!("Error: {text}") } else { tl!("Warning: {text}") };
            ui.label(egui::RichText::new(crate::i18n::fmt(text, &[("text", &text_of(&issue.what, d, most))])).color(t.text));
            let pressed = match issue.fix {
                Some(Fix::Slot(n)) => {
                    let name = crate::i18n::fmt(tl!("Go to slot {n}"), &[("n", &n.to_string())]);
                    widgets::flat_button_fit(ui, &name, 72.0).on_hover_text(tl!("Opens Print Preview with this slot picked")).clicked()
                }
                Some(Fix::MostThatFits) => widgets::flat_button_fit(ui, tl!("Use the most that fits"), 72.0)
                    .on_hover_text(tl!("Fills the sheet with the most slots that fit"))
                    .clicked(),
                None => false,
            };
            if pressed {
                fix = issue.fix;
            }
        });
    }
    if let Ok(v) = pv {
        heading(ui, tl!("Pages"));
        let per_copy = v["sheets"].as_array().map_or(0, Vec::len);
        ui.label(
            egui::RichText::new(crate::i18n::fmt(
                tl!("{pages} in all, {count} per copy"),
                &[("pages", &v["pages"].to_string()), ("count", &per_copy.to_string())],
            ))
            .color(t.text),
        );
        if let Some(line) = imposition_note(v) {
            ui.label(egui::RichText::new(line).color(t.text));
        }
    }
    heading(ui, tl!("Options"));
    let mut changed = vec![];
    vectorcraft_engine::cmd::fileio::pdf::changed("", &settings(d), &DEFAULTS, &mut changed);
    changed.sort_by_key(|c| section_of(c["option"].as_str().unwrap_or_default()).0);
    labelled(&mut changed);
    if changed.is_empty() {
        note(ui, tl!("Every option is at its default."));
    }
    option_rows(ui, &changed, option_label);
    match fix {
        Some(Fix::Slot(n)) => print_preview::open_slot_from_print(d, n),
        Some(Fix::MostThatFits) => match impose_bar::most_of(app, ui.ctx(), &settings(d)) {
            Some((columns, rows)) => {
                impose_bar::edit(ui.ctx(), d, |i| {
                    i.columns = columns;
                    i.rows = rows;
                });
            }
            // Not even one slot fits the paper (or the engine can't say): nothing to apply, so say so.
            None => app.status(tl!("No grid of slots fits this sheet")),
        },
        None => {}
    }
}
