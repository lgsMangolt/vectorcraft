//! File → Print as a print-ready PDF: each page is a sheet of the chosen paper with the art laid
//! out on it as the [`PrintSettings`] say.
//!
//! - General: copies (collated or not), reverse order, the artboards (all, a range or ignored:
//!   all the art as one page), blank artboards skipped, the paper and its orientation (or turned
//!   to each artboard's), transverse, which layers print (template layers never do), the
//!   placement on the imageable area (or where the Print Tiling tool put the pages,
//!   [`TileOrigin`]), and the scale: none, fit, custom, or tiles of the paper or of its imageable
//!   area, overlapping, a range of them.
//! - Marks and bleed as PDF export draws them ([`crate::MarkSettings`], [`crate::BleedSettings`]),
//!   around the artboard on the paper, at the paper's scale.
//! - Output: composite, or separations, one page per ink that prints ([`print_inks`]) in the
//!   grey of its coverage (overprints honoured, spot colours as process if asked), emulsion down
//!   (mirrored), negative (inverted).
//! - Colour management: the printer profile composite colours are converted to (and
//!   separations separate with), the rendering intent, and whether CMYK colours keep their
//!   numbers.
//! - Advanced: overprints in composite output preserved, discarded or simulated (as Overprint
//!   Preview shows them). Print as Bitmap and the flattener preset need the renderer and the
//!   flattener: the app applies them to the document before printing it.
//!
//! Halftone screens and flatness are left to the output device (warnings say so). [`preview`]
//! lists the pages, tiles and inks without writing the file; [`plan`] lays the job out for other
//! writers (PostScript), which can write screens and flatness themselves; [`tiling`] turns the
//! layout into the pages in document space (View → Show Print Tiling).

mod impose;
mod layout;
mod plates;
mod settings;
mod tiling;

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use kurbo::{Affine, Rect};
use serde::Serialize;
use vectorcraft_color::cms::{self, ProfileKind};
use vectorcraft_doc::marks::PrinterMarks;
use vectorcraft_doc::overprint::{clear_overprints, darken_overprints};
use vectorcraft_doc::{ColorMode, Document, Node, NodeKind};

pub use impose::most_that_fits;
pub use layout::{MAX_TILES, TileGrid};
pub use plates::print_inks;
pub use settings::*;
pub use tiling::{TilingPage, tiling};

use crate::export::{Exporter, Sheet, Writer, leaving_out_undecodable};
use crate::marks::PageBoxes;
use crate::{AdvancedSettings, ColorConversion, CompressionSettings, OutputSettings, Overprint, PdfError, PdfSettings};
use layout::Layout;
use plates::Separator;

/// Most pages of a job, copies and inks included.
pub const MAX_PAGES: usize = 2000;

/// A print job: the settings plus what one run decides.
#[derive(Clone, Debug, Default)]
pub struct PrintOptions {
    pub settings: PrintSettings,
    /// The title in the metadata and the page information; `None` = the document's title.
    pub title: Option<String>,
    /// When the job ran, Unix seconds (UTC); `None` = now (native) / none (wasm).
    pub created: Option<i64>,
    /// Content streams uncompressed (readable operators, for tests and debugging).
    pub uncompressed: bool,
    /// The job is written as PostScript, which carries halftone screens and flatness: no
    /// warnings that they are left to the device.
    pub postscript: bool,
    /// The job goes to a print queue, which puts each page on the paper as it is (macOS does
    /// not turn a landscape page to the paper): a page whose paper the layout turned to landscape
    /// is written upright, the art turned a quarter anticlockwise, as a printer driver turns a
    /// landscape job. Paper that is wide in Portrait, and transverse pages, stay as they are.
    pub for_printer: bool,
}

/// A printed job.
#[derive(Clone, Debug)]
pub struct PrintReport {
    pub bytes: Vec<u8>,
    pub pages: usize,
    pub warnings: Vec<String>,
}

/// One page of a job, as [`preview`] lists it (one copy).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSummary {
    /// 0-based artboard (`None`: artboards ignored).
    pub artboard: Option<usize>,
    /// 1-based tile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<usize>,
    /// The ink of a separation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink: Option<String>,
    /// The page size in points.
    pub width: f64,
    pub height: f64,
    pub orientation: Orientation,
    /// Horizontal and vertical scale in percent.
    pub scale: [f64; 2],
    /// Document space → the page (pt, y down from its top-left corner): where the art lands,
    /// turned and mirrored as it prints. With imposition, the first art slot's ([`Self::cells`]
    /// has every slot's).
    pub transform: [f64; 6],
    /// The part of the document this page prints (`[x0, y0, x1, y1]`, document space): the
    /// artboard with its bleed, or what of it a tile shows. With imposition, the first art
    /// slot's ([`Self::cells`] has every slot's).
    pub area: [f64; 4],
    /// The artboard (trim box) on the page, `[x0, y0, x1, y1]`: with imposition, the whole grid.
    pub trim: [f64; 4],
    /// The artboard (trim box) where it is placed, `[x0, y0, x1, y1]` on the page, whole: `trim` is
    /// cut to the page, this is not, so it says where art that runs off the page really is.
    pub placed: [f64; 4],
    /// With imposition, the grid's slots across then down.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<CellSummary>,
    /// The cut lines' marks on the page, one `[x0, y0, x1, y1]` line each, as the sheet prints them:
    /// with imposition and its cut marks, the grid's cut marks; without imposition and with trim
    /// marks, the trim marks around the artboard. Other printer's marks aren't listed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<[f64; 4]>,
}

/// One slot of an imposed sheet, as [`preview`] lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellSummary {
    /// 1-based slot, across then down.
    pub slot: usize,
    /// The 1-based page (artboard) it prints (`None`: left empty).
    pub page: Option<usize>,
    /// It asks for a page that doesn't print ([`ImpositionFill::Custom`]).
    pub missing: bool,
    /// Document space → the page (pt, y down from its top-left corner). Meaningless for an empty
    /// slot (`page` is `None`): it prints nothing.
    pub transform: [f64; 6],
    /// The part of the document it prints (`[x0, y0, x1, y1]`, document space): the artboard with
    /// the bleed its edges allow.
    pub area: [f64; 4],
    /// The slot on the page, `[x0, y0, x1, y1]`.
    pub trim: [f64; 4],
}

/// The imposition of a job, as [`preview`] sums it up.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpositionSummary {
    pub columns: u32,
    pub rows: u32,
    /// The most columns and rows that fit the paper ([`most_that_fits`]).
    pub most: [u32; 2],
    /// Sheets of one copy (before inks).
    pub sheets: usize,
    /// The slots left empty on the last sheet ([`ImpositionFill::Sequence`]).
    pub empty_slots: usize,
    /// The 1-based slots that ask for a page that doesn't print ([`ImpositionFill::Custom`]).
    pub missing: Vec<usize>,
}

/// What a job prints, without printing it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintPreview {
    /// Pages in all, copies included.
    pub pages: usize,
    /// One copy's pages, in order.
    pub sheets: Vec<PageSummary>,
    /// The tiles of each artboard, when tiling.
    pub tiles: Vec<TileGrid>,
    /// The inks of a separation (empty for composite output).
    pub inks: Vec<PrintInk>,
    pub warnings: Vec<String>,
    /// The imposition, when it is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imposition: Option<ImpositionSummary>,
}

/// A laid-out job.
struct Job<'a> {
    /// The document as it prints: live effects applied, the layers that print.
    doc: Cow<'a, Document>,
    layouts: Vec<Layout>,
    tiles: Vec<TileGrid>,
    /// The inks of a separation (every one, printed or not).
    inks: Vec<PrintInk>,
    /// The inks that print (indices into `inks`): each a plate.
    plates: Vec<usize>,
    /// One copy's pages: (layout, plate).
    sheets: Vec<(usize, Option<usize>)>,
    warnings: Vec<String>,
}

/// Keep the layers of `nodes` that print as `which` says, shown (hidden ones print with All),
/// down through sublayers (also what the Print dialog's preview shows).
pub fn keep_layers(nodes: &mut Vec<Arc<Node>>, which: PrintLayers) {
    nodes.retain_mut(|n| {
        let NodeKind::Layer { printable, .. } = n.kind else { return true };
        let keep = match which {
            PrintLayers::VisiblePrintable => n.visible && printable,
            PrintLayers::Visible => n.visible,
            PrintLayers::All => true,
        };
        if keep {
            let layer = Arc::make_mut(n);
            layer.visible = true;
            if let Some(children) = layer.children_mut() {
                keep_layers(children, which);
            }
        }
        keep
    });
}

/// `doc` as `set` prints it: live effects applied (raster effects are rendered by the app first),
/// only the layers that print, overprints in composite output as [`PrintAdvanced::overprints`]
/// says.
pub fn printed_document<'a>(doc: &'a Document, set: &PrintSettings) -> Cow<'a, Document> {
    let mut doc = vectorcraft_effects::bake_document(doc).map_or(Cow::Borrowed(doc), Cow::Owned);
    let d = doc.to_mut();
    keep_layers(&mut d.layers, set.print_layers);
    composite_overprints(d, set);
    doc
}

/// Overprinting fills and strokes in composite output: discarded (they knock out) or simulated
/// (drawn with Darken, as Overprint Preview shows them), after which nothing overprints any
/// more; or preserved. Separations always honour them.
fn composite_overprints(doc: &mut Document, set: &PrintSettings) {
    let how = set.advanced.overprints;
    if set.output.mode == OutputMode::Separations || how == PrintOverprints::Preserve {
        return;
    }
    let discard_white = doc.setup.discard_white_overprint;
    let symbols = doc.symbols.iter_mut().map(|s| &mut s.art);
    let nodes = doc.layers.iter_mut().chain(symbols).chain(doc.patterns.iter_mut().flat_map(|p| p.art.iter_mut()));
    for n in nodes {
        if how == PrintOverprints::Simulate {
            darken_overprints(n, discard_white);
        }
        clear_overprints(n);
    }
}

/// How composite output writes colours: converted to the printer profile (CMYK colours keep
/// their numbers with Preserve CMYK Numbers), overprints kept unless discarded or simulated.
fn composite_pdf(set: &PrintSettings) -> (OutputSettings, AdvancedSettings) {
    let profile = set.color.profile.trim();
    let output = if profile.is_empty() {
        OutputSettings::default()
    } else {
        let conversion = if set.color.preserve_numbers { ColorConversion::PreserveNumbers } else { ColorConversion::Destination };
        OutputSettings { conversion, destination: profile.to_string(), ..Default::default() }
    };
    let overprint = if set.advanced.overprints == PrintOverprints::Preserve { Overprint::Preserve } else { Overprint::Discard };
    (output, AdvancedSettings { overprint, ..Default::default() })
}

/// What of `doc` prints on pages of its own: each artboard printed (its rect), or all the art
/// (`None`) with artboards ignored.
pub fn print_regions(doc: &Document, set: &PrintSettings) -> Result<Vec<(Option<usize>, kurbo::Rect)>, PdfError> {
    set.check()?;
    layout::regions(&printed_document(doc, set), set)
}

impl<'a> Job<'a> {
    fn new(doc: &'a Document, set: &PrintSettings, postscript: bool) -> Result<Self, PdfError> {
        set.check()?;
        let doc = printed_document(doc, set);
        let mut warnings = vec![];
        let (layouts, tiles) = layout::layout(&doc, set, &mut warnings)?;
        let separations = set.output.mode == OutputMode::Separations;
        let (inks, more) = if separations { print_inks(&doc, set) } else { Default::default() };
        warnings.extend(more);
        let plates: Vec<usize> = (0..inks.len()).filter(|i| inks[*i].print).collect();
        let printed: Vec<Option<usize>> = if separations { (0..plates.len()).map(Some).collect() } else { vec![None] };
        if printed.is_empty() {
            return Err(PdfError::BadSetting("output.inks: no ink is set to print".into()));
        }
        // Counted before the sheets are made: layouts times inks can be far more than the limit.
        if layouts.len().saturating_mul(printed.len()).saturating_mul(set.copies as usize) > MAX_PAGES {
            return Err(PdfError::BadSetting(format!("the job would print more than {MAX_PAGES} pages")));
        }
        let sheets: Vec<(usize, Option<usize>)> = (0..layouts.len()).flat_map(|l| printed.iter().map(move |i| (l, *i))).collect();
        if sheets.len().saturating_mul(set.copies as usize) > MAX_PAGES {
            return Err(PdfError::BadSetting(format!("the job would print more than {MAX_PAGES} pages")));
        }
        // Each slot draws the art again (copies and plates too): bound the work before any of it.
        let draws = sheets
            .iter()
            .filter_map(|(l, _)| layouts.get(*l))
            .map(|l| if l.cells.is_empty() { 1 } else { l.cells.iter().filter(|c| c.artboard.is_some()).count() })
            .fold(0usize, usize::saturating_add)
            .saturating_mul(set.copies.max(1) as usize);
        if draws > MAX_ART_DRAWS {
            return Err(PdfError::BadSetting(format!(
                "the job would draw the art {draws} times, at most {MAX_ART_DRAWS}: print fewer copies or use fewer slots"
            )));
        }
        if separations && doc.color_mode == ColorMode::Rgb {
            warnings.push("the document is RGB: separations convert its colours to CMYK with the colour settings".into());
        }
        if !postscript && separations && set.output.inks.iter().any(|i| i.frequency.is_some() || i.angle.is_some()) {
            warnings.push("ink frequencies and angles are not written as halftone screens yet: the output device's screens apply".into());
        }
        if separations && set.advanced.print_as_bitmap {
            warnings.push("Print as Bitmap is for composite output: separations print the art as it is".into());
        }
        if separations && cms::profile(set.color.profile.trim()).is_some_and(|p| p.kind != ProfileKind::Cmyk) {
            warnings.push("separations separate with a CMYK profile: the RGB printer profile is left out".into());
        }
        if !postscript && !set.graphics.auto_flatness {
            warnings.push("a fixed flatness is not written yet: the output device flattens curves".into());
        }
        Ok(Self { doc, layouts, tiles, inks, plates, sheets, warnings })
    }

    /// The ink of plate `plate` (`None`: composite).
    fn ink(&self, plate: Option<usize>) -> Option<&PrintInk> {
        self.inks.get(*self.plates.get(plate?)?)
    }

    /// Every page, copies included, in print order: indices into `sheets`.
    fn order(&self, set: &PrintSettings) -> Vec<usize> {
        let copies = set.copies.max(1) as usize;
        let sheets = 0..self.sheets.len();
        let mut v: Vec<usize> = if set.collate {
            (0..copies).flat_map(|_| sheets.clone()).collect()
        } else {
            sheets.flat_map(|s| std::iter::repeat_n(s, copies)).collect()
        };
        if set.reverse {
            v.reverse();
        }
        v
    }
}

/// What printing `doc` with `set` makes: pages, tiles, inks and warnings.
pub fn preview(doc: &Document, set: &PrintSettings) -> Result<PrintPreview, PdfError> {
    let job = Job::new(doc, set, false)?;
    let custom = set.imposed().is_some_and(|i| i.fill == ImpositionFill::Custom);
    let printer_marks = set.marks.printer_marks();
    let cut_marks = set.imposed().is_some_and(|i| i.cut_marks);
    let sheets = job
        .sheets
        .iter()
        .filter_map(|(l, plate)| {
            let l = job.layouts.get(*l)?;
            Some(PageSummary {
                artboard: l.artboard,
                tile: l.tile.map(|t| t.0 + 1),
                ink: job.ink(*plate).map(|i| i.name.clone()),
                width: l.size.0,
                height: l.size.1,
                orientation: l.orientation,
                scale: [l.scale.0 * 100.0, l.scale.1 * 100.0],
                transform: (l.view * l.place).as_coeffs(),
                area: [l.area.x0, l.area.y0, l.area.x1, l.area.y1],
                trim: [l.page_trim.x0, l.page_trim.y0, l.page_trim.x1, l.page_trim.y1],
                placed: {
                    let p = l.view.transform_rect_bbox(l.trim);
                    [p.x0, p.y0, p.x1, p.y1]
                },
                cells: l
                    .cells
                    .iter()
                    .map(|c| {
                        let t = l.view.transform_rect_bbox(c.trim);
                        CellSummary {
                            slot: c.slot + 1,
                            page: c.artboard.map(|a| a + 1),
                            missing: custom && c.artboard.is_none(),
                            transform: (l.view * c.place).as_coeffs(),
                            area: [c.area.x0, c.area.y0, c.area.x1, c.area.y1],
                            trim: [t.x0, t.y0, t.x1, t.y1],
                        }
                    })
                    .collect(),
                marks: cut_mark_lines(&printer_marks, cut_marks, l)
                    .into_iter()
                    .map(|(a, b)| {
                        let (a, b) = (l.view * a, l.view * b);
                        [a.x, a.y, b.x, b.y]
                    })
                    .collect(),
            })
        })
        .collect();
    let imposition = match set.imposed() {
        Some(imp) => {
            let (mc, mr, _) = impose::most(&job.doc, set)?;
            let empty = |l: Option<&Layout>| l.map_or(vec![], |l| l.cells.iter().filter(|c| c.artboard.is_none()).map(|c| c.slot + 1).collect());
            Some(ImpositionSummary {
                columns: imp.columns,
                rows: imp.rows,
                most: [mc, mr],
                sheets: job.layouts.len(),
                empty_slots: if imp.fill == ImpositionFill::Sequence { empty(job.layouts.last()).len() } else { 0 },
                missing: if custom { empty(job.layouts.first()) } else { vec![] },
            })
        }
        None => None,
    };
    let pages = job.sheets.len() * set.copies.max(1) as usize;
    Ok(PrintPreview { pages, sheets, tiles: job.tiles, inks: job.inks, warnings: job.warnings, imposition })
}

/// One sheet of a laid-out job, ready for a writer (PDF here, PostScript in the EPS writer).
#[derive(Clone, Debug)]
pub struct PlannedSheet {
    /// The page size in points.
    pub size: (f64, f64),
    /// The TrimBox and BleedBox, in page space (y down from the top-left corner).
    pub trim: Rect,
    pub bleed: Rect,
    /// Drawing space → page space.
    pub view: Affine,
    /// The part of the drawing space that shows (a tile): art and marks are clipped to it.
    pub window: Option<Rect>,
    /// Document space → drawing space.
    pub place: Affine,
    /// The art drawn, in document space (the bleed box): what lies outside it is left out.
    pub area: Rect,
    /// An imposed sheet: its art is [`Self::cells`], not [`Self::place`] and [`Self::area`].
    pub imposed: bool,
    /// With imposition, the slots that print art (none when every slot is empty: the sheet
    /// prints its marks only).
    pub cells: Vec<PlannedCell>,
    /// Printer's marks, in drawing space (separated for the sheet's ink).
    pub marks: Option<Node>,
    /// Invert the page: paper black, ink clear (a film negative).
    pub negative: bool,
    /// The plate the sheet prints ([`PrintPlan::plates`]); `None`: composite.
    pub plate: Option<usize>,
    /// The ink of a separation, with its screen.
    pub ink: Option<PrintInk>,
}

/// One slot of an imposed sheet that prints art.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedCell {
    /// Document space → drawing space.
    pub place: Affine,
    /// The art drawn, in document space: the artboard with the bleed its edges allow.
    pub area: Rect,
}

impl PlannedSheet {
    /// The slots' `(place, area)`, as the writers take them.
    pub fn cell_places(&self) -> Vec<(Affine, Rect)> {
        self.cells.iter().map(|c| (c.place, c.area)).collect()
    }

    fn sheet<'a>(&'a self, cells: &'a [(Affine, Rect)]) -> Sheet<'a> {
        Sheet {
            size: self.size,
            unit: 1.0,
            trim: self.trim,
            bleed: self.bleed,
            view: self.view,
            window: self.window,
            place: self.place,
            area: self.area,
            imposed: self.imposed,
            cells,
            clip: true,
            marks: self.marks.as_ref(),
            negative: self.negative,
        }
    }
}

/// A laid-out job: the documents it draws, its sheets and the order they print in.
#[derive(Debug)]
pub struct PrintPlan<'a> {
    /// The document as it prints: live effects applied, the layers that print.
    pub doc: Cow<'a, Document>,
    /// With separations, one grey document per ink that prints (its coverage).
    pub plates: Vec<Document>,
    /// One copy's sheets.
    pub sheets: Vec<PlannedSheet>,
    /// Every page in print order, copies included: indices into `sheets`.
    pub order: Vec<usize>,
    pub title: String,
    /// When the job ran (Unix seconds, UTC).
    pub created: Option<i64>,
    pub warnings: Vec<String>,
}

/// Lay out printing `doc` as `opts` say, for a writer to draw.
pub fn plan<'a>(doc: &'a Document, opts: &PrintOptions) -> Result<PrintPlan<'a>, PdfError> {
    let set = &opts.settings;
    let job = Job::new(doc, set, opts.postscript)?;
    let title = opts.title.clone().unwrap_or_else(|| job.doc.title.clone());
    let created = opts.created.or_else(vectorcraft_doc::metadata::output_time);
    let sep = Separator::new(&job.doc, set);
    let plates: Vec<Document> = (0..job.plates.len()).filter_map(|p| job.ink(Some(p))).map(|i| sep.plate(&i.name)).collect();
    let marks = set.marks.printer_marks();
    let cut_marks = set.imposed().is_some_and(|i| i.cut_marks);
    let sheets = job
        .sheets
        .iter()
        .filter_map(|(l, plate)| {
            let l = job.layouts.get(*l)?;
            let ink = job.ink(*plate);
            let art = marks_art(&job.doc, &marks, cut_marks, l, ink, &title, created).map(|mut art| {
                if let Some(ink) = ink {
                    sep.node(&ink.name, &mut art);
                }
                art
            });
            let sheet = PlannedSheet {
                size: l.size,
                trim: l.page_trim,
                bleed: l.page_bleed,
                view: l.view,
                window: l.window,
                place: l.place,
                area: l.area,
                imposed: !l.cells.is_empty(),
                cells: l.cells.iter().filter(|c| c.artboard.is_some()).map(|c| PlannedCell { place: c.place, area: c.area }).collect(),
                marks: art,
                negative: set.output.image == PrintImage::Negative,
                plate: *plate,
                ink: ink.cloned(),
            };
            // Only the paper the layout turned: custom paper can be wide in Portrait.
            let turned = l.orientation.landscape() && !set.transverse;
            Some(if opts.for_printer && turned { upright(sheet) } else { sheet })
        })
        .collect();
    let order = job.order(set);
    Ok(PrintPlan { plates, sheets, order, title, created, warnings: job.warnings, doc: job.doc })
}

/// Landscape sheet `s` upright on the paper ([`PrintOptions::for_printer`]): a page wider than
/// tall turns a quarter anticlockwise, its top to the paper's left edge.
fn upright(mut s: PlannedSheet) -> PlannedSheet {
    let (w, h) = s.size;
    if w <= h {
        return s;
    }
    // y down: the top-right corner (w, 0) goes to the top-left, the top-left to the bottom-left.
    let turn = Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, w]);
    s.size = (h, w);
    s.view = turn * s.view;
    s.trim = turn.transform_rect_bbox(s.trim);
    s.bleed = turn.transform_rect_bbox(s.bleed);
    s
}

/// Print `doc` to a PDF as `opts` say.
pub fn print(doc: &Document, opts: &PrintOptions) -> Result<PrintReport, PdfError> {
    craft_pdf::write::guard(|| leaving_out_undecodable(doc, |left_out| print_inner(doc, opts, left_out)))
}

fn print_inner(doc: &Document, opts: &PrintOptions, left_out: &mut HashSet<String>) -> Result<PrintReport, PdfError> {
    let plan = plan(doc, opts)?;
    let doc = &*plan.doc;
    let separations = opts.settings.output.mode == OutputMode::Separations;
    // Plates are greys already: only composite colours go to the printer profile.
    let (output, advanced) = if separations { Default::default() } else { composite_pdf(&opts.settings) };
    let compression = CompressionSettings { compress_text: !opts.uncompressed, ..Default::default() };
    let pdf = PdfSettings { compression, output, advanced, ..Default::default() };
    let mut w = Writer::new(doc, &pdf, &plan.title, plan.created, !separations && doc.color_mode == ColorMode::Cmyk)?;
    // One exporter per ink (one for composite), each drawing its own document.
    let mut exporters: Vec<Exporter> =
        if separations { plan.plates.iter().map(|d| Exporter::new(d, &pdf)).collect() } else { vec![Exporter::new(doc, &pdf)] };
    for ex in &mut exporters {
        ex.non_printing = true;
        ex.intent = opts.settings.color.intent;
        // The writer's colour output: the printer profile's conversion.
        ex.out = w.out.clone();
        // Composite output keeps overprints as the Advanced option says (plates darken them).
        ex.overprint = !separations && pdf.advanced.overprint == Overprint::Preserve;
        ex.left_out = left_out.clone();
    }
    let total = plan.order.len() as u64;
    for (n, &i) in plan.order.iter().enumerate() {
        // Stop between pages when cancelled; the page being written, for a client that asked.
        vectorcraft_doc::cancel::check().map_err(|_| PdfError::Cancelled)?;
        vectorcraft_doc::cancel::progress(n as u64 + 1, total, &format!("Printing page {} of {total}", n + 1));
        let Some(s) = plan.sheets.get(i) else { continue };
        let Some(ex) = exporters.get_mut(s.plate.unwrap_or(0)) else { continue };
        w.page(ex, &s.sheet(&s.cell_places()))?;
    }
    vectorcraft_doc::cancel::check().map_err(|_| PdfError::Cancelled)?;
    let overprinted = exporters.iter().any(|ex| ex.overprinted);
    let invisible = exporters.iter().any(|ex| ex.invisible);
    for ex in exporters {
        w.absorb(ex);
    }
    let (bytes, more) = w.finish(left_out, false)?;
    let bytes = crate::forms::finish(bytes, doc, &pdf, false, overprinted, invisible)?;
    let mut warnings = plan.warnings;
    for m in more {
        if !warnings.contains(&m) {
            warnings.push(m);
        }
    }
    Ok(PrintReport { bytes, pages: plan.order.len(), warnings })
}

/// The printer's marks of page `l` (`None` without marks), with its page information: the
/// title, artboard and date, the tile, and the ink with its screen. An imposed sheet has the
/// grid's cut marks (with `cut_marks`) instead of trim marks, the other marks around the grid, and
/// says which sheet it is instead of which artboard.
fn marks_art(
    doc: &Document,
    marks: &PrinterMarks,
    cut_marks: bool,
    l: &Layout,
    ink: Option<&PrintInk>,
    title: &str,
    created: Option<i64>,
) -> Option<Node> {
    let imposed = !l.cells.is_empty();
    let marks = if imposed { PrinterMarks { trim: false, ..*marks } } else { *marks };
    let cuts = if cut_marks { grid_cuts(&marks, l) } else { vec![] };
    if !marks.any() && cuts.is_empty() {
        return None;
    }
    let mut info = String::new();
    if marks.page_info {
        info = crate::marks::page_info_of(doc, title, if imposed { None } else { l.artboard }, created);
        if let Some((k, n)) = l.sheet {
            info.push_str(&format!("  ·  sheet {} of {n}", k + 1));
        }
        if let Some((t, n)) = l.tile {
            info.push_str(&format!("  ·  tile {} of {n}", t + 1));
        }
        if let Some(ink) = ink {
            info.push_str(&format!("  ·  {} {} lpi {}°", ink.name, ink.frequency, ink.angle));
        }
    }
    let boxes = PageBoxes::new(l.trim, l.bleed, &marks);
    crate::marks::art(doc, &marks, &boxes, l.bleed, &info, &cuts)
}

/// The lines of page `l` that mark where to cut (drawing space), as [`marks_art`] draws them: an
/// imposed sheet's grid cut marks (with `cut_marks`), else the trim marks around the artboard (with
/// `marks.trim`, laid out by [`PrinterMarks::layout`] as the printed marks are). On a tile, only
/// what of them the tile shows: the printed marks are clipped to it.
fn cut_mark_lines(marks: &PrinterMarks, cut_marks: bool, l: &Layout) -> Vec<(kurbo::Point, kurbo::Point)> {
    let lines = if !l.cells.is_empty() {
        if cut_marks { grid_cuts(&PrinterMarks { trim: false, ..*marks }, l) } else { vec![] }
    } else if marks.trim {
        // The trim marks alone: the other marks' lines (the targets' cross hairs) aren't cut marks.
        let trim_only = PrinterMarks { registration: false, color_bars: false, page_info: false, ..*marks };
        let boxes = PageBoxes::new(l.trim, l.bleed, &trim_only);
        trim_only.layout(boxes.trim, l.bleed, &[]).lines
    } else {
        vec![]
    };
    match l.window {
        Some(w) => lines.into_iter().filter_map(|(a, b)| clip_line(a, b, w)).collect(),
        None => lines,
    }
}

/// The part of the line from `a` to `b` inside `r` (Liang–Barsky), `None` when none of it is.
fn clip_line(a: kurbo::Point, b: kurbo::Point, r: Rect) -> Option<(kurbo::Point, kurbo::Point)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-d.x, a.x - r.x0), (d.x, r.x1 - a.x), (-d.y, a.y - r.y0), (d.y, r.y1 - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 < t1).then(|| (a + d * t0, a + d * t1))
}

/// The cut marks of imposed sheet `l` (drawing space; none without slots).
fn grid_cuts(marks: &PrinterMarks, l: &Layout) -> Vec<(kurbo::Point, kurbo::Point)> {
    if l.cells.is_empty() {
        return vec![];
    }
    marks.grid_cuts(l.trim, &cut_lines(l, |r| [r.x0, r.x1]), &cut_lines(l, |r| [r.y0, r.y1]), l.bleed)
}

/// The cut lines of imposed sheet `l` along one axis: both `edges` of every slot (drawing space),
/// in order, those that touch once.
fn cut_lines(l: &Layout, edges: impl Fn(Rect) -> [f64; 2]) -> Vec<f64> {
    let mut v: Vec<f64> = l.cells.iter().flat_map(|c| edges(c.trim)).collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    v
}
