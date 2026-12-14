# Windows desktop CDR fork

Updated: 2026-11-04. Experimental local build; the CDR import limitations in
[cdr-import.md](cdr-import.md) apply to the desktop window as well as MCP.

The official VectorCraft executable does not acquire a new importer when this
repository or the fork's CLI is updated. Build and launch this fork's desktop
executable to get CorelDRAW (`*.cdr`) in **File > Open**, including the initial
**All readable files** filter.

## Local build

With the MSVC Rust toolchain and Windows SDK installed, from this checkout:

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_DEV_DEBUG_ASSERTIONS = 'false'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_BUILD_JOBS = '4'
$env:VECTORCRAFT_REQUIRE_WINRES = '1'
cargo build --locked -p vectorcraft
```

This produces `target/debug/vectorcraft.exe`. Dependencies retain this workspace's
development optimizations. Disabling debug assertions also selects the Windows GUI
subsystem, so launching the app does not create a console. It is a local development
build, not a signed upstream installer or a production release.

## Separate per-user installation

The local installation uses `%LOCALAPPDATA%/Programs/VectorCraftFork/desktop-cdr`
with the executable, licence notices and a `portable.txt` marker. A pre-created
`VectorCraftData` directory keeps this installation's preferences and recovery
files separate from the official application's profile. Keep that directory when
updating the executable.

Use the **VectorCraft CDR Fork** shortcut on the desktop or Start menu. Its
`--new-instance` argument avoids handing a file to an already running official
VectorCraft window. Open CDR through this shortcut's window; the older official
shortcut still launches the older application.

CDR is intentionally excluded from OS file associations in this experimental
fork. Importing through Open or Place is supported; changing CorelDRAW's default
file handler is outside this installation. Save edits as a new VectorCraft file
or another supported export, because writing CDR is not implemented.

The local installation receipt records the executable SHA-256 and source revision.
User drawings, rendered previews, installation paths and local receipts stay
outside the repository.

## Word documents in File > Open (2026-12-07)

**File > Open** also reads Word documents (`*.docx`), listed in **All readable files**
and under their own **Word** filter. One opens as a new untitled document of Letter
artboards (612 × 792 pt), as many as the text needs (up to 500, ten to a row, 36 pt
apart). Each artboard holds one frame of area type, the artboard less a 36 pt margin,
and the frames are threaded: the text flows from page to page and reflows when it is
edited. It keeps the formatting **File > Place** already gave Word text: fonts, sizes,
bold, italic, underline, colours, alignment, indents and spacing from the document's
styles and direct formatting. Pictures, headers, footers, notes, list numbers and
Word's own page breaks are left out, as for Place, so pages break where the frames
fill rather than where Word broke them. Save asks for a name, because writing Word documents is not
implemented. Like CDR, `.docx` is kept out of OS file associations, so Word remains
the default handler.

## Imposition in the print engine (2026-12-08)

`print.setup`, `print.preview` and `file.print` (PDF and PostScript) take a new
`imposition` object in the print settings: `{columns, rows, gapX, gapY, pages, fill,
cutMarks}`. It lays several copies of the artboards out on one sheet (business cards, labels).
Without it, or at 1 × 1, nothing changes; old settings load as before.

- Fill modes: `perPage` (the default: one sheet per page, the grid filled with that page),
  `custom` (one sheet, each slot its own page from `pages`, 1-based, across then down; a slot
  that asks for a page that doesn't print is flagged as missing) and `sequence` (the pages in
  order across the slots and sheets; the last sheet may have empty slots).
- Limits: 1-50 columns and rows, 500 slots at most, gaps 0-141.7 pt, `pages` at most 500
  items, each 1-9999. Anything outside these is refused with a setting error; every input is
  checked and nothing panics on junk.
- Work limit: a job may draw the art at most 100000 times (the art slots of every sheet it
  prints, copies and separation plates included). A larger job is refused before anything is
  drawn, by `print.preview` as well as `file.print`, with a message that gives the count and
  suggests fewer copies or fewer slots. Printing can be cancelled between pages (PDF) and
  between sheets (PostScript), and reports its progress page by page.
- The grid stays at least 5 mm (or the margin, if larger) in from the paper's edges. A grid
  that doesn't fit is an error that says how many fit ("at most C × R fit").
- The slot is the size of the first artboard the grid prints; artboards of another size are
  centred in their slots and cut to them, with a warning naming the artboard.
- Scaling and placement don't apply with imposition (the grid sets the size and place); a
  warning says so.
- `artboards: ignore` is refused with imposition (it needs artboards to put in the slots).
- Bleed is cut between neighbouring slots: each slot prints only the bleed its free edges
  allow, so it never draws into the next card.
- Cut marks (`cutMarks`) are drawn for the grid: lines on its cut lines. The Japanese mark
  style also gets the simple line.
- Page information reads `sheet n of N` on an imposed job.
- `copies` repeats each imposed sheet.
- `print.preview` lists `sheets[].cells` (slot, page, missing, transform, area, trim) and
  `imposition: {columns, rows, most, sheets, emptySlots, missing}`.
- `print.imposition.most` ("Imposition: Most That Fits") answers `{columns, rows,
  orientation}`: the most that fit the paper, for the grid's gaps and marks.
- Known: an imposed sheet whose slots are all empty prints only its marks; on even grids the
  registration target's crosshair lies along the middle cut line (cosmetic).
- The screen for this comes later, in PRINT.2 (the large print preview) and PRINT.3 (the Print
  window with tabs); for now it is driven through the commands.

## PDF with missing fonts as curves (2026-12-09)

A PDF whose fonts aren't installed on this machine can open with that text as curves, so it
prints exactly like the PDF (FONT.1).

- `document.open` (and `file.place`) take `textAs: outlinesMissing`, beside `text` and
  `outlines`. Only text in a font that is missing here **and** that the file carries
  (embedded) becomes curves; every other text stays type. Text in a missing font the file
  doesn't carry stays type in the fallback font and stays in the missing-font warning, so the
  Missing Fonts list can still have entries after the curves.
- The result of `document.open` lists `outlinedFonts: [family…]`, the families whose text came
  in as curves (`[]` when none did).
- Preference `pdfMissingFonts` (Preferences > File Handling > Files > **PDF With Missing
  Fonts**): `ask` (the default: open as text, and offer the curves afterwards), `outlines`
  (**Open as Curves**: a PDF, `.ai` or `.ait` opened without `textAs` uses `outlinesMissing`)
  or `text` (**Keep as Text**, without asking). A `textAs` given always wins. File > Open reads
  the file off the UI thread with the preference too.
- `file.reopenAsCurves` `{}` reads the PDF, `.ai` or `.ait` the active document was just opened
  from again, from its path, with the same pages, box and password and `textAs:
  outlinesMissing`, in the same tab (history cleared, as Revert does) → `{outlinedFonts,
  warnings}`. It is offered only when the open found text that would become curves: text in a
  font missing here that the file carries, read from the PDF part (the open's PDF reader names
  those families in every mode, `ImportReport.outlinable_fonts`), or, for a .pdf read from its
  editing copy, the fonts its pages list that are missing here and that it carries
  (`Opened::missing_embedded_families`, read without importing the pages). It refuses ("only a
  PDF, .ai or .ait file just opened from disk with text in a missing font that it carries can be
  reopened…") a document not opened from such a file on disk (an SVG, a file opened from its
  bytes), one with no such text (fonts installed, missing fonts the file doesn't carry, a `.ai`
  or `.ait` with editing data, read from it or not), and one saved since; it refuses a document edited since it
  opened (undo the edits or revert first; a selection doesn't count). When the file read again
  has no such text any more (changed on disk), the document is left untouched, the error says
  so, and the document can no longer be reopened as curves.
- File > Revert reads the file with the preference too: a PDF opened as curves by it reverts as
  curves. (File > New from Template doesn't follow it yet.)
- The **Missing Fonts** dialog of such a document, with the preference at Ask, starts with the
  question "Missing fonts: open their text as curves? It then prints exactly like the PDF, but
  can't be edited as text.", the buttons **Open as Curves** and **Keep as Text**, and
  **Remember my choice** (which sets the preference to Open as Curves or Keep as Text first).
  Open as Curves runs `file.reopenAsCurves` (its errors go to the status line; after an edit
  the choice stays, since undoing the edit makes it work, but after a refusal that would come
  again the choice goes away). Afterwards the fonts still missing (the ones the file doesn't
  carry) stay listed as before; when none are left, the dialog closes. A document opened with
  its text already as curves (Import PDF's Text field) isn't asked, nor one with no text that
  would become curves, nor one edited since it opened when the dialog opens again
  (`ui.missingFontsDialog`, Find in Folder…). Dialog fields: `curves` (the choice is offered),
  `remember` (default `false`) and `answer` (`curves` | `text`: set it and confirm to choose,
  for automation).
- **Import PDF** (and Place PDF) has a **Text** field under Crop To: Keep as Text (`text`),
  Curves for Missing Fonts (`outlinesMissing`) and All as Curves (`outlines`), field `textAs`.
  For an open it starts at Curves for Missing Fonts when the preference is Open as Curves, else
  Keep as Text; for a place it starts at Keep as Text (or at the `textAs` a `file.place` gives),
  because a place in curves is an embedded copy, not a link. It goes into the open or place.
- A `.ai` or `.ait` read through the editor's own copy of its art keeps all its type as type:
  that copy carries no font programs to draw, so nothing becomes curves there
  (`outlinedFonts: []`). A **.pdf** that carries that editing copy (saved with the editor's
  "preserve editing" option), opened with `outlinesMissing` (given, or by the preference), is
  first read from its PDF part with `outlinesMissing`: when that turns some text into curves,
  the PDF part is the document, with the warning "this file's layers (its editing data) weren't
  read: its PDF part opened instead, with the text in its missing fonts as curves"; otherwise it
  is read from its editing copy as before. Opened as text (the preference at Ask, the usual
  case for a client's PDF), it is read from its editing copy and is offered curves when it
  carries a missing font: the reopen reads its PDF part as above. That warning counts as a loss,
  like the other "layers weren't read" notes: writing the document over the file it came from
  (opened or reopened so) asks first (`acknowledgeLoss`), since that would drop its editing data.
  A `.ai` or `.ait` whose editing data can't be read opens from its PDF part, its type as type,
  and isn't offered curves: reopened, it would read the same way.
- Next: FONT.2, offering similar free fonts in place of the missing ones.

## Print Preview (2026-12-09)

A large window that shows each sheet as it prints, drawn with the real art (PRINT.2). It opens
from File > Print Preview… (command `ui.printPreview`, with the settings saved in the document)
and from the Print dialog's Print Preview… button. It sits 24 points in from the app's edges.
Everything on the sheet comes from `print.preview`: the window lays nothing out itself.

- **Layout.** Top bar: print preset (and Save As…), Options… (back to the Print dialog),
  Print, Zoom and Close. Tools on the left. The sheet in the middle. Below it, the summary line
  beside Print, and the footer with the sheet tabs, the paper and the printer.
- **Tools and keys.** Selection (S), Imposition (I), Cut Marks (C) and Zoom (Z); Page Up and
  Page Down change sheet; Ctrl+Z undoes the last change to the imposition; Ctrl+P prints;
  Escape closes. The document's shortcuts sleep while the window is open. Zoom: Full Page, Page
  Width, 10%, 25%, 50%, 100%, 200%, 400% and 800%, or the wheel.
- **Imposition bar** (Imposition tool): Grid row with columns, rows, the H and V gaps (mm to a
  hundredth: 2.4 mm shows 2.4), a Cut marks checkbox (`imposition.cutMarks`, on by default,
  disabled on a 1 × 1 grid) and Most That Fits (`print.imposition.most`); Pages row with the fill
  (one sheet per page, Choose per slot, in sequence) and Undo. A grid that doesn't fit the paper
  puts a red band above the sheet (Use C × R, Undo) and turns Print off ("Doesn't fit the
  sheet"); a slot that asks for a page the document doesn't have makes it "Print anyway (1
  problem)". Undo keeps the last 100 `imposition` values of the window (the bar's changes, the
  slots' pages, and a print preset that changed the imposition) and never reaches the document.
- **Choosing the page of each slot** (fill Choose per slot): click picks a slot, Shift-click the
  rectangle from the last one, Ctrl-click adds or takes one away, a drag on the sheet draws a box,
  the C1… and L1… headers pick a column or a row. A button per page of the document ("1 · name")
  and Select All. Keys: arrows walk (Shift extends), 1-9 put that page in the slots picked,
  Ctrl+A picks all. A page the document doesn't have is refused with a notice that screen
  readers announce. Ctrl+Z takes each change back.
- **Position and size without imposition** (Selection tool, Part 2 of the design): drag the art
  to move it; eight handles resize (corners keep the proportion, Shift frees it; sides change
  only width or height); with the focus on a handle the arrows move 1 mm (Shift: 10 mm). The bar
  has X, Y, Width, Height, the proportion lock, Scale in percent and Position (As in the
  document, Center on page, Fit to page). It writes the Print dialog's own fields
  (`placement.x`/`y`, `scaling: custom` with `scale.width`/`height`, `placement.origin: center`,
  `scaling: fit`). With tiling on nothing drags and the bar is off, with a hint. These edits are
  not on the window's Undo stack. `print.preview` gives each sheet the art's `placed` box, whole
  even where it runs off the page, and `sheets[].marks`: the grid's cut marks on an imposed
  sheet, the trim marks on a sheet without imposition (with Trim marks on), the same lines the
  printed sheet strokes.
- **Marks.** The sheet draws the trim marks and the grid's cut marks (in the accent colour with
  the Cut Marks tool). Registration marks, colour bars and page information print but are not
  drawn: while any is on, a note beside the summary line names them ("Printed, not drawn here:
  …"). Drawing them is PRINT.3.
- **Print presets.** Choosing a preset (the list, or `ui.dialog.set` of `preset`) loads its
  settings whole: a preset without imposition turns a 2 × 5 grid off instead of keeping it.
- **Remembered printer.** The Print dialog remembers the last printer used (the app preference
  `lastPrinter`, not in the document, not in the Preferences dialog) and opens on it while it is
  still among the system's printers, else on the system's default. Printing to a PDF file leaves
  it alone. Print Preview's footer shows it. `prefs.reset` without a category clears it (one
  category doesn't).
- **Summary.** One line above Print: sheets (times the copies) and paper, the printer, what each
  sheet holds ("10 per sheet, one sheet for each page", "page 1 ×8, page 2 ×2", pages in
  sequence), and whether there are cut marks. A ✓ leads it, or the alert icon when something is
  wrong.
- **Automation.** `ui.dialog.set` fills the window's fields as it fills the Print dialog's (the
  print settings, `imposition.columns`…), plus `__tool` (`select`, `impose`, `marks`, `zoom`),
  `__zoom` (`page`, `width` or a percentage), `__sheet`, `__selected`, `__anchor`, `__lock`
  (`__from`, `__notice` and `__undo` are the window's own state). Close (`ui.dialog.cancel`)
  goes back to the Print dialog; opened from the menu it keeps the settings with the document
  (`print.setup`) only when they changed, so looking leaves a document unchanged (no Undo step,
  not dirty). When the settings can't print the window stays open and `ui.dialog.cancel` returns
  the error instead of ok. Print is `ui.dialog.confirm`.
- The Print dialog's thumbnail draws every slot of an imposed sheet (PRINT.3, see below).

## Print dialog with tabs (2026-12-09)

The Print dialog (File > Print, `file.print`) is laid out in tabs, CorelDRAW-style (PRINT.3):
General, Color, Composite, Layout, Prepress and Issues. Beside the tab's content sits the sheet
as it prints; under it the summary line and the buttons. Everything drawn still comes from
`print.preview`: the dialog lays nothing out itself. The preset editor (Edit > Print Presets)
has the same tabs, without Destination, with the preset's name where the Print style goes.

- **General.** Destination: the printer, a gear for the printer's settings (only when the
  system has `print.printers.setup`), Orientation, and Print to File. Orientation reads "Printer
  default (X)", where X is the orientation of the first previewed sheet: the engine has no real
  printer default to ask. Print range: Current Document, Current Page or Pages (a typed range),
  with Ignore Artboards turning the range off and giving it back when turned off again. Current
  Page follows the page you are on: the choice is remembered per document for the session (not
  in the saved settings), so reopening the dialog on another artboard, then Enter, prints that
  artboard; a print preset saved with Current Page keeps it as Current Document. Copies, with a
  Collate drawing. Print as Bitmap, the same setting as Composite's. Print style and Save As…
  (renamed from "Print Preset:" and "Save Preset…", in Print Preview as well).
- **Color, Composite, Prepress.** Color holds colour management. Composite holds the output, the
  inks of separations, graphics, Print as Bitmap, overprints and the flattener preset. Prepress
  holds the marks, the bleed and the unprintable margin.
- **Layout.** Paper, orientation, layers, placement, scaling, tiling and an Imposition group:
  the grid, the gaps and Cut marks, with the same fields and limits as Print Preview's bar (Cut
  marks off on a 1 × 1 grid), and Edit in Print Preview… to go to the big window. Ignore Artboards is a checkbox here. Tiling (Overlap,
  Tile Range) stays enabled while imposition is on: the engine decides what the two do together.
- **Issues.** Each problem is an Error or a Warning in words, beside the alert icon (colour is
  never the only signal), with its fix when there is one: "Go to slot N" (a slot asking for a
  page the document lacks; opens Print Preview on that slot) and "Use the most that fits" (a grid
  that doesn't fit the paper). The tab label counts the problems. The pages and the options
  changed from the defaults stay below the list.
- **Buttons.** ? (disabled: the app has no print help page yet), Print Preview…, ↗ (shows or hides
  the thumbnail panel), then Print, Cancel and Apply. The summary line sits right above them, in
  the alert colour when something is wrong. The thumbnail panel draws every slot of an imposed
  sheet with Print Preview's own sheet drawing (the old one showed only slot 1). Print is Print
  Preview's button: "Print anyway (1 problem)", or disabled with "Doesn't fit the sheet".
- **Apply instead of Done.** Apply keeps the settings with the document (`print.setup`, only
  when they changed, so looking leaves a document unchanged) and the dialog stays open. Cancel
  keeps nothing more than the last Apply. Enter inside a focused field commits that field only;
  Enter on no control, or on a tab (a click on a tab focuses it), prints, as a freshly opened
  dialog always did.
- **Where the old sections went.** `__section` still takes the names the dialog had before the
  tabs and shows the tab their content went to: Color Management → Color; Output, Graphics and
  Advanced → Composite; Marks and Bleed → Prepress; Summary → Issues. Advanced was split: the
  margin moved to Prepress; `printAsBitmap`, overprints and `flattenerPreset` to Composite. A
  tab's own name works too.
- **Automation.** `ui.dialog.confirm` still means Print. `apply: true` then confirm is Apply (the
  dialog stays open; the flag is one-shot). `discard: true` then confirm is the old Done (keeps
  the settings and closes; no button is drawn for it). `ui.dialog.cancel` closes without saving.
  UI-only fields: `__section`, `__sheet` (the sheet the thumbnail shows, 0-based), `__thumbnail`
  (false hides the panel), and `__artboards`, `__pagesText` and `__pages` for the range choices.
- **Not shown, and why.** Status, Location and Comment: the engine has no such data to show.
  The ? button does nothing because there is no print help page.
- **Issues in the UI's language.** A slot without its page and a grid that doesn't fit are said
  by the dialog from the engine's numbers (the latter as Print Preview's band says it); other
  problems show the engine's text without the command's prefix. When not even one slot fits,
  "Use the most that fits" says so in the status bar instead of doing nothing. The alert icon
  (⚠) falls back to the app's own icon when the font lacks the glyph.

## Interface language and Print Preview tool icons (2026-12-14)

- **Language from Windows' display languages.** With Preferences › Language on Automatic, the
  app first takes the first supported entry of the display languages (`HKCU\Control
  Panel\International\User Profile` › `Languages`, e.g. `pt-BR\0en-US`), then the regional
  format (`LocaleName`) as before. Windows in Portuguese with US number formats (`en-US`) now
  shows the interface in Portuguese; it showed English before.
- **Print Preview tools have their own icons.** The tools column (Selection S, Imposition I,
  Cut Marks C, Zoom Z) named catalogue icons (`tool-selection`…) that `icons::paint` doesn't
  map, so all four drew the dashed placeholder square. They now name the SVGs: the selection
  arrow, the grid, the scissors and the magnifier.

## Fork identity and native control (local setup, 2026-11-05)

The desktop and Start menu shortcut named **Fork** uses a separate original generated
icon and starts the existing desktop control channel on `127.0.0.1:18979`.
Automated reads are limited to Downloads and the print-job directory, and automated
writes to the print-job directory; direct user interaction is not restricted. The
Codex VectorCraft MCP configuration connects to that window explicitly rather than
starting an independent headless session. Open Fork before starting or restarting
Codex. Local applications can connect to this unauthenticated loopback control
port while Fork runs; the file roots limit file access but do not authenticate peers.
Do not enable this channel on an untrusted shared computer. The MCP has no authority
to print by itself beyond the actions exposed by the application.

The visible in-app name, title and embedded icon use the new Fork identity in source.
The installed executable must be rebuilt and replaced before those internal changes
are visible. The prior CDR text-outline importer fix is included in the separately
installed build, and its limitations remain in `cdr-import.md`.

Icon (2026-12-09): a folded white sheet with an F cut out, on cobalt blue. The
source is the hand-written `assets/fork/fork.svg`; `fork-128.png`, `fork-256.png` and
`fork.ico` (16 to 256 px) are rendered from it. A new icon on the installed
`Fork-v2.exe` is how to tell the build changed.

Legal reference check for this local personalisation: the selective software-law
source was unavailable, so no legal compliance conclusion or trademark-clearance
claim was made. Review source and brand availability before external distribution.

The Fork mark is painted in the editor's own top bar regardless of whether the
Windows title bar is enabled, and in Help > About; the About title and product
name identify Fork. The small mark uses a dark background and a high-contrast
white branching symbol with restrained cyan and orange accents. The logo change
only takes effect in a newly built and opened executable.
