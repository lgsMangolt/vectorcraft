//! The Print dialog's Issues tab: the problems first, each saying in words whether it is an Error
//! (the job can't print) or a Warning (it prints, but not as it should), with its fix when there is
//! one: Go to slot N (Print Preview opens on that slot, which asks for a page that doesn't print)
//! and Use the most that fits (the grid becomes the most slots the paper holds,
//! `print.imposition.most`). Then the pages and the options changed from the defaults.
//!
//! The problems are the ones the tab's label counts ([`list`]): `print.preview`'s warnings, or the
//! reason the settings can't print. Nothing here is computed by the dialog: it reads the engine.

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

/// One problem of the job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Issue {
    /// An Error (the job can't print), else a Warning.
    pub error: bool,
    /// What the engine says.
    pub text: String,
    pub fix: Option<Fix>,
}

/// The problems of the job `pv` (`print.preview`'s result) lays out: each of its warnings (a slot
/// that asks for a page that doesn't print offers to go to it), or the reason it can't print (a
/// grid that doesn't fit offers the most that fits). None for a preset edited without a document,
/// which has no pages to lay out.
pub(super) fn list(pv: &Result<Value, String>, has_doc: bool) -> Vec<Issue> {
    match pv {
        Ok(v) => {
            let missing: Vec<usize> = v["imposition"]["missing"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .filter_map(|n| usize::try_from(n).ok())
                .collect();
            v["warnings"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| {
                    let text = w.as_str().unwrap_or_default().to_string();
                    // The engine names the slot: "slot 6 asks for page 9, …".
                    let fix = missing.iter().find(|n| text.starts_with(&format!("slot {n} asks for page "))).map(|n| Fix::Slot(*n));
                    Issue { error: false, text, fix }
                })
                .collect()
        }
        Err(_) if !has_doc => vec![],
        Err(e) => vec![Issue { error: true, text: crate::i18n::msg(e), fix: impose_bar::doesnt_fit(e).then_some(Fix::MostThatFits) }],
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
    let mut fix = None;
    for issue in &issues {
        ui.horizontal_wrapped(|ui| {
            let color = if issue.error { t.error } else { t.warning };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            super::super::print_summary::paint_alert(ui.painter(), rect, color);
            // Error or Warning in words: the colour alone doesn't say it.
            let text = if issue.error { tl!("Error: {text}") } else { tl!("Warning: {text}") };
            ui.label(egui::RichText::new(crate::i18n::fmt(text, &[("text", &issue.text)])).color(t.text));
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
        Some(Fix::MostThatFits) => {
            let most = impose_bar::most_of(app, ui.ctx(), &settings(d));
            if let Some((columns, rows)) = most {
                impose_bar::edit(ui.ctx(), d, |i| {
                    i.columns = columns;
                    i.rows = rows;
                });
            }
        }
        None => {}
    }
}
