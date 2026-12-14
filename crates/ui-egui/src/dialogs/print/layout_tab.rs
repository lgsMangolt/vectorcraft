//! The Print dialog's Layout tab: the artboards as pages, the paper, its orientation, the layers
//! that print, where and how large the art prints (placement, scaling, tiling) and the Imposition
//! group (a grid of slots on each sheet).
//!
//! The Imposition group edits the same `imposition` settings as Print Preview's Imposition bar, by
//! the same code ([`impose_bar::edit`]): columns and rows from 1 to 50, the gaps in millimetres to
//! a hundredth, Cut marks (`imposition.cutMarks`), the page mode (`fill`), and a grid of 1 × 1 turns
//! the imposition off. The page of each slot is chosen only in Print Preview, which Edit in Print
//! Preview… opens on its Imposition tool. With imposition on, each slot is an artboard's size, so
//! Placement and Scale don't apply.
//! Ignore Artboards turned off gives back the range General chose ([`general_tab::restored`]).

use serde_json::json;
use vectorcraft_doc::Unit;
use vectorcraft_pdf::{Choice, Imposition, ImpositionFill, MAX_GAP, MAX_GRID, Media, Orientation, Origin, PrintArtboards, PrintLayers, PrintScaling};

use super::super::print_preview::{self, impose_bar};
use super::super::save_pdf::{choice, flag, get, heading, length, note, number, pick, row, set, text};
use super::{PLACED, general_tab};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};

/// Layout: the artboards as pages, the paper, its orientation, the layers that print, where and
/// how large the art prints, and the Imposition group.
pub(super) fn show(app: &VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let unit = app.session.general_unit();
    let artboards = choice::<PrintArtboards>(d, "artboards").unwrap_or(PrintArtboards::All);
    let ignore = artboards == PrintArtboards::Ignore;
    // Off again, the range General chose comes back (every artboard when it chose none).
    if widgets::check(ui, tl!("Ignore Artboards (all the art as one page)"), ignore, true) {
        let to = if ignore { general_tab::restored(d) } else { PrintArtboards::Ignore };
        set(d, "artboards", json!(to.id()));
    }
    flag(ui, d, "skipBlank", tl!("Skip Blank Artboards"), !ignore);
    heading(ui, tl!("Media"));
    row(ui, tl!("Size:"), |ui| {
        pick::<Media>(ui, d, "media", 160.0, |_| true);
    });
    // A paper size shows its size; Custom takes one.
    let media = choice::<Media>(d, "media").unwrap_or_default();
    row(ui, tl!("Width:"), |ui| match media.size() {
        Some((w, h)) => {
            ui.add_enabled_ui(false, |ui| widgets::num_field(ui, "print-media-w", Some(w), unit, 80.0));
            ui.label(tl!("Height:"));
            ui.add_enabled_ui(false, |ui| widgets::num_field(ui, "print-media-h", Some(h), unit, 80.0));
        }
        None => {
            length(ui, d, "width", unit, true);
            ui.label(tl!("Height:"));
            length(ui, d, "height", unit, true);
        }
    });
    heading(ui, tl!("Orientation"));
    flag(ui, d, "autoRotate", tl!("Auto-Rotate (turn the paper to each artboard)"), true);
    let auto = get(d, "autoRotate").as_bool() == Some(true);
    row(ui, tl!("Orientation:"), |ui| {
        ui.add_enabled_ui(!auto, |ui| pick::<Orientation>(ui, d, "orientation", 160.0, |_| true));
    });
    flag(ui, d, "transverse", tl!("Transverse (the page a quarter turn on the paper)"), true);
    heading(ui, tl!("Options"));
    row(ui, tl!("Print Layers:"), |ui| {
        pick::<PrintLayers>(ui, d, "printLayers", 220.0, |_| true);
    });
    let scaling = choice::<PrintScaling>(d, "scaling").unwrap_or(PrintScaling::None);
    let tiles = scaling.tiles();
    let placed = get(d, PLACED).as_bool() == Some(true);
    // With imposition each slot is an artboard's size: the placement and the scale don't apply.
    let imposed = impose_bar::current(d).active();
    row(ui, tl!("Placement:"), |ui| {
        ui.add_enabled_ui(!tiles && !placed && !imposed, |ui| {
            let origin = choice::<Origin>(d, "placement.origin").unwrap_or_default();
            let current = Origin::ALL.iter().position(|o| *o == origin).unwrap_or(4);
            if let Some(o) = widgets::reference_point(ui, current).and_then(|i| Origin::ALL.get(i)) {
                set(d, "placement.origin", json!(o.id()));
            }
            ui.label("X:");
            length(ui, d, "placement.x", unit, true);
            ui.label("Y:");
            length(ui, d, "placement.y", unit, true);
        });
    });
    if placed {
        row(ui, "", |ui| {
            note(ui, tl!("The Print Tiling tool placed the pages."));
            if widgets::flat_button(ui, tl!("Reset"), 56.0).on_hover_text(tl!("Place the pages with the placement again")).clicked() {
                set(d, PLACED, json!(false));
            }
        });
    }
    row(ui, tl!("Scaling:"), |ui| {
        ui.add_enabled_ui(!imposed, |ui| pick::<PrintScaling>(ui, d, "scaling", 180.0, |_| true));
    });
    row(ui, tl!("Scale:"), |ui| {
        let on = (scaling == PrintScaling::Custom || tiles) && !imposed;
        ui.label(tl!("W:"));
        number(ui, d, "scale.width", "%", on);
        ui.label(tl!("H:"));
        number(ui, d, "scale.height", "%", on);
    });
    if imposed {
        note(ui, tl!("With imposition, each slot is the size of the artboard"));
    }
    row(ui, tl!("Overlap:"), |ui| length(ui, d, "overlap", unit, tiles));
    row(ui, tl!("Tile Range:"), |ui| text(ui, d, "tileRange", tiles));
    if tiles {
        note(ui, tl!("Tiles are numbered across, then down; leave the range empty for every tile."));
    }
    ui.add_space(8.0);
    general_tab::group(ui, tl!("Imposition"), |ui| imposition(ui, d));
}

/// The Imposition group: the grid, the gaps, the cut marks, the page mode and the way to Print
/// Preview.
fn imposition(ui: &mut egui::Ui, d: &mut Dialog) {
    let now = impose_bar::current(d);
    ui.horizontal(|ui| {
        for (label, id, value, apply) in [
            (tl!("Columns:"), "columns", now.columns, (|i: &mut Imposition, v: u32| i.columns = v) as fn(&mut Imposition, u32)),
            (tl!("Rows:"), "rows", now.rows, |i, v| i.rows = v),
        ] {
            widgets::field_label(ui, label);
            // Typed, stepped or scrubbed, it stays within 1–50 (what the engine takes).
            if let Some(v) = widgets::range_field(ui, ("print-layout-grid", id), f64::from(value), 1.0..=f64::from(MAX_GRID), "", 0, 52.0)
                && v.is_finite()
            {
                impose_bar::edit(ui.ctx(), d, |i| apply(i, v.round().clamp(1.0, f64::from(MAX_GRID)) as u32));
            }
            ui.add_space(6.0);
        }
    });
    // Off with a 1 × 1 grid: no imposition to put a gap in.
    ui.add_enabled_ui(now.active(), |ui| {
        ui.horizontal(|ui| {
            for (label, id, pt, apply) in [
                (tl!("H gap:"), "gapX", now.gap_x, (|i: &mut Imposition, v: f64| i.gap_x = v) as fn(&mut Imposition, f64)),
                (tl!("V gap:"), "gapY", now.gap_y, |i, v| i.gap_y = v),
            ] {
                widgets::field_label(ui, label);
                let shown = impose_bar::gap_mm(pt);
                let max = Unit::Millimeters.from_pt(MAX_GAP).round();
                if let Some(mm) = widgets::range_field(ui, ("print-layout-grid", id), shown, 0.0..=max, "", impose_bar::GAP_DECIMALS, 52.0)
                    && mm.is_finite()
                    && mm != shown
                {
                    // Millimetres to a hundredth, kept in points, never past what the engine takes.
                    impose_bar::edit(ui.ctx(), d, |i| apply(i, Unit::Millimeters.to_pt(mm).clamp(0.0, MAX_GAP)));
                }
                ui.label(egui::RichText::new("mm").color(Tokens::get(ui.ctx()).text_dim));
                ui.add_space(6.0);
            }
        });
    });
    // The grid's cut marks, as Print Preview's Grid row has them (off with a 1 × 1 grid).
    impose_bar::cut_marks(ui, d);
    // How the pages fill the slots; with a 1 × 1 grid there is nothing to fill.
    let labels: Vec<&str> = ImpositionFill::LABELS.iter().map(|l| tl!(l)).collect();
    let at = ImpositionFill::ALL.iter().position(|f| *f == now.fill).unwrap_or(0);
    row(ui, tl!("Pages:"), |ui| {
        let picked = ui
            .add_enabled_ui(now.active(), |ui| {
                widgets::dropdown_names(ui, "print-layout-fill", labels.get(at).copied().unwrap_or_default(), &labels, 180.0)
            })
            .inner;
        if let Some(fill) = picked.and_then(|i| ImpositionFill::ALL.get(i)) {
            impose_bar::edit(ui.ctx(), d, |i| i.fill = *fill);
        }
    });
    note(ui, tl!("Same settings as Print Preview"));
    note(ui, tl!("The page of each slot is chosen in Print Preview."));
    if d.kind == super::KIND
        && widgets::flat_button(ui, tl!("Edit in Print Preview…"), 190.0).on_hover_text(tl!("Opens Print Preview with the Imposition tool")).clicked()
    {
        print_preview::open_imposition_from_print(d);
    }
}
