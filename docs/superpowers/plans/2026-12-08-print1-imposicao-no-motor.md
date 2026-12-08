# PRINT.1: imposição no motor de impressão — plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** O motor de impressão monta várias casas numa folha (grade, espaço, página por casa, três modos de preenchimento, marcas de corte da grade), e o PDF, o PostScript, o `print.preview` e a automação saem do mesmo cálculo.

**Architecture:** Um objeto novo `imposition` em `PrintSettings` (desligado quando ausente). Um módulo novo `crates/pdf/src/print/impose.rs` monta `Layout`s com uma lista de células. O PDF (`Writer::page`) e o PostScript (`vectorcraft_eps::print`) desenham cada célula com o seu `place` e o seu recorte. `print.preview` devolve as células para a tela desenhar. Sem `imposition`, o caminho de hoje fica como está.

**Tech Stack:** Rust (workspace), `kurbo` (`Affine`, `Rect`), `serde`/`serde_json`, krilla (PDF), crate `vectorcraft-eps` (PostScript).

**Spec:** `docs/superpowers/specs/2026-12-07-impressao-estilo-corel-design.md` (Parte 1, seções "O ajuste no motor" e "Pela automação"). A maquete `docs/superpowers/specs/2026-12-07-impressao-maquete.html` é só para a tela (PRINT.2/PRINT.3).

## Global Constraints

- Sem pânico: nada de `unwrap`/`expect`/indexação que possa falhar fora dos testes; toda entrada (`columns`, `rows`, `gapX`, `gapY`, `pages`) com limite e checada em `PrintSettings::check`.
- Limites: `columns` e `rows` 1–50; `columns × rows` ≤ 500; `gapX`, `gapY` 0–141.732 pt (50 mm); `pages` com no máximo 500 itens, cada um 1–9999; números fora disso são recusados com `PdfError::BadSetting`.
- Área da grade = papel menos `max(margin, 14.173228 pt)` (5 mm) em cada lado.
- `fill` ausente vale `perPage`. `imposition` ausente, ou 1 × 1, = impressão de hoje (byte a byte nos testes atuais).
- `PrintSettings` serializado sem `imposition` não muda: o campo é `Option`, com `skip_serializing_if = "Option::is_none"`.
- Os testes de impressão atuais (`crates/pdf/src/tests/print*.rs`, `crates/engine/src/tests/print*.rs`) passam sem mudança.
- Nada de ícone ou arte do Corel. Mensagens do motor em inglês, como as de hoje.
- `cargo xtask ci` passando antes de cada commit; mensagens de commit começam com `PRINT.1:` e terminam com `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Coisa só do Fork: registrar em `docs/windows-cdr-fork.md`; não mexer em `target-app-parity.md`, `gaps.md`, `roadmap.md`, `ROADMAP.md`.
- O wasm continua compilando (o `cargo xtask ci` cobre).

## Review Focus

1. **Pranchetas de tamanhos diferentes:** a casa usa o tamanho da primeira prancheta usada; as outras entram centralizadas e recortadas na casa, com um aviso que nomeia a prancheta. Teste na Task 2.
2. **`artboards: ignore` com imposição:** erro claro ("imposition needs artboards…"), nunca uma folha vazia. Teste na Task 1.
3. **Casa pedindo uma página fora do intervalo** (`range`, `skipBlank` ou acima do total): a casa sai vazia, o aviso diz qual casa e qual página, e o preview marca a casa como `missing`. Teste na Task 2.
4. **Separações + imposição + cópias:** folhas × tintas × cópias respeita `MAX_PAGES` (2000) antes de montar as folhas; 500 casas com 2000 páginas é recusado sem travar. Teste na Task 2.
5. **`forPrinter` com folha deitada:** as células giram junto com a folha (o `view` é aplicado antes de cada `place`). Teste na Task 3.

---

## Arquivos

- Modify: `crates/pdf/src/print/settings.rs` — `Imposition`, `ImpositionFill`, o campo em `PrintSettings`, a checagem.
- Create: `crates/pdf/src/print/impose.rs` — a grade: tamanho da casa, o que cabe, orientação, folhas por modo, recorte da sangria, linhas de corte.
- Modify: `crates/pdf/src/print/layout.rs` — `Layout` ganha `cells` e `sheet`; `layout()` chama `impose::layout` quando a imposição está ligada.
- Modify: `crates/pdf/src/print.rs` — `PageSummary.cells`, `PrintPreview.imposition`, `PlannedSheet.cells`, `marks_art` com as marcas da grade, `most_that_fits` público.
- Modify: `crates/pdf/src/export/writer.rs` — `Sheet.cells`; `Writer::page` desenha cada célula.
- Modify: `crates/pdf/src/export/entry.rs:97` — `cells: &[]` no `Sheet` da exportação.
- Modify: `crates/doc/src/marks.rs` — `PrinterMarks::grid_cuts` e o parâmetro `cuts` em `PrinterMarks::art`.
- Modify: `crates/pdf/src/marks.rs` — `art` repassa `cuts`.
- Modify: `crates/eps/src/print.rs` — `PrintPage.cells`; `sheet()` desenha cada célula.
- Modify: `crates/engine/src/cmd/print.rs` — descrições, `print.imposition.most`, `areas()` e as áreas do PostScript com células.
- Test: `crates/pdf/src/tests/impose.rs` (novo, registrado em `crates/pdf/src/tests.rs`), `crates/engine/src/tests/printimpose.rs` (novo, registrado onde os outros `tests/print*.rs` são), `crates/engine/tests/command_sweep.rs`, `crates/doc/src/marks.rs` (testes do módulo).
- Modify: `docs/windows-cdr-fork.md`.

---

### Task 1: O ajuste `imposition` nas configurações

**Files:**
- Modify: `crates/pdf/src/print/settings.rs`
- Test: `crates/pdf/src/tests/impose.rs` (novo; `mod impose;` em `crates/pdf/src/tests.rs`)

**Interfaces:**
- Produces:
  - `choice! { ImpositionFill { PerPage = "perPage", "One sheet per page"; Custom = "custom", "Choose per slot"; Sequence = "sequence", "In sequence"; } default PerPage }`
  - `pub struct Imposition { pub columns: u32, pub rows: u32, pub gap_x: f64, pub gap_y: f64, pub pages: Vec<u32>, pub fill: ImpositionFill, pub cut_marks: bool }`, com `#[serde(default, rename_all = "camelCase")]`; `Default` = 1, 1, 0, 0, `[]`, `PerPage`, `true`.
  - `impl Imposition { pub fn active(&self) -> bool }`: `columns * rows > 1`.
  - `pub const MAX_SLOTS: usize = 500; pub const MAX_GRID: u32 = 50; pub const MAX_GAP: f64 = 141.732_283; pub const MAX_PAGE_NUMBER: u32 = 9999; pub const IMPOSITION_INSET: f64 = 14.173_228;` (exportados por `pub use settings::*`).
  - `PrintSettings.imposition: Option<Imposition>` com `#[serde(skip_serializing_if = "Option::is_none")]`; `Default` = `None`.
  - `impl PrintSettings { pub fn imposed(&self) -> Option<&Imposition> }`: `Some` só quando presente e `active()`.

- [ ] **Step 1: Escrever os testes que falham**

```rust
#[test]
fn imposition_is_off_unless_asked_and_keeps_old_json() {
    let s = PrintSettings::default();
    assert!(s.imposition.is_none() && s.imposed().is_none());
    assert!(serde_json::to_value(&s).unwrap().get("imposition").is_none(), "old settings serialize as before");
    let s = settings(json!({"imposition": {"columns": 2, "rows": 5}}));
    let i = s.imposed().unwrap();
    assert_eq!((i.fill, i.cut_marks, i.gap_x, i.pages.len()), (ImpositionFill::PerPage, true, 0.0, 0));
    assert!(settings(json!({"imposition": {"columns": 1, "rows": 1}})).imposed().is_none(), "1 × 1 is off");
    assert_eq!(serde_json::to_value(ImpositionFill::Sequence).unwrap(), json!("sequence"));
}

#[test]
fn imposition_limits_are_refused() {
    for bad in [
        json!({"columns": 0, "rows": 2}),
        json!({"columns": 51, "rows": 1}),
        json!({"columns": 25, "rows": 21}), // 525 slots
        json!({"columns": 2, "rows": 2, "gapX": -1}),
        json!({"columns": 2, "rows": 2, "gapY": 142}),
        json!({"columns": 2, "rows": 2, "pages": [0]}),
        json!({"columns": 2, "rows": 2, "pages": [10000]}),
        json!({"columns": 2, "rows": 2, "pages": vec![1; 501]}),
    ] {
        let s = settings(json!({ "imposition": bad }));
        assert!(matches!(s.check(), Err(PdfError::BadSetting(m)) if m.starts_with("imposition")), "{bad}");
    }
    assert!(settings(json!({"imposition": {"columns": 20, "rows": 25, "gapX": 141.7, "pages": [9999]}})).check().is_ok());
}

#[test]
fn imposition_needs_artboards() {
    let d = doc(100.0, 100.0, &[(Rect::new(0.0, 0.0, 50.0, 50.0), rgb(1.0, 0.0, 0.0))]);
    let s = settings(json!({"artboards": "ignore", "imposition": {"columns": 2, "rows": 2}}));
    assert!(matches!(preview(&d, &s), Err(PdfError::BadSetting(m)) if m.contains("imposition needs artboards")));
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p vectorcraft-pdf impose`
Expected: FAIL (não compila: `imposition`, `ImpositionFill`, `imposed` não existem).

- [ ] **Step 3: Implementar em `crates/pdf/src/print/settings.rs`**

Os tipos acima. Em `check()`, quando `imposition` é `Some` (ativo ou não), usar `within` para `imposition.columns`, `imposition.rows` (1–50), `imposition.gapX`, `imposition.gapY` (0–`MAX_GAP`, `" pt"`), `columns × rows ≤ MAX_SLOTS` com a mensagem `"imposition: {c} × {r} is {n} slots, at most 500"`, `pages.len() ≤ MAX_SLOTS` e cada página 1–9999 (`"imposition.pages[{i}]"`). O erro de "needs artboards" vem na Task 2, em `impose::layout`; o teste dele só passa lá.

- [ ] **Step 4: Rodar e ver passar**

Run: `cargo test -p vectorcraft-pdf impose && cargo test -p vectorcraft-pdf print`
Expected: os dois primeiros testes PASS; `imposition_needs_artboards` ainda FAIL (é da Task 2); todos os testes `print` antigos PASS.

- [ ] **Step 5: Commit** (junto com a Task 2, que fecha o último teste; não commite com teste falhando).

---

### Task 2: A grade montada e mostrada pelo `preview`

**Files:**
- Create: `crates/pdf/src/print/impose.rs`
- Modify: `crates/pdf/src/print/layout.rs`, `crates/pdf/src/print.rs`
- Test: `crates/pdf/src/tests/impose.rs`

**Interfaces:**
- Consumes: `PrintSettings::imposed()`, as constantes da Task 1, `layout::regions`, `layout::turns`, `PrinterMarks::reach`, `BleedSettings::of`.
- Produces:
  - Em `layout.rs`: `pub(crate) struct LayoutCell { pub slot: usize /* 0-based */, pub artboard: Option<usize> /* None = casa vazia */, pub place: Affine, pub area: Rect /* doc space, já recortada */, pub trim: Rect /* drawing space */ }`; `Layout` ganha `pub cells: Vec<LayoutCell>` (vazio sem imposição) e `pub sheet: Option<(usize, usize)>` (folha 0-based de N). Com imposição, `Layout.trim` é o retângulo da grade inteira, `Layout.bleed` a sangria de fora, `place`/`area` os da primeira casa com arte, `window` `None`, `scale` (1, 1).
  - `pub(crate) fn impose::layout(doc: &Document, set: &PrintSettings, imp: &Imposition, warnings: &mut Vec<String>) -> Result<Vec<Layout>, PdfError>`.
  - `pub fn most_that_fits(doc: &Document, set: &PrintSettings) -> Result<(u32, u32, Orientation), PdfError>` (re-exportada em `print.rs`; usa a primeira prancheta que a grade usaria; com `autoRotate`, a orientação que dá mais casas, retrato no empate).
  - Em `print.rs`: `#[derive(Clone, Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")] pub struct CellSummary { pub slot: usize /* 1-based */, pub page: Option<usize> /* 1-based prancheta; None = vazia */, pub missing: bool, pub transform: [f64; 6] /* doc → página */, pub area: [f64; 4] /* doc */, pub trim: [f64; 4] /* na página */ }`; `PageSummary.cells: Vec<CellSummary>` com `skip_serializing_if = "Vec::is_empty"`.
  - `#[derive(Clone, Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")] pub struct ImpositionSummary { pub columns: u32, pub rows: u32, pub most: [u32; 2], pub sheets: usize /* uma cópia */, pub empty_slots: usize /* na última folha, sequence */, pub missing: Vec<usize> /* casas 1-based que pedem página que não sai */ }`; `PrintPreview.imposition: Option<ImpositionSummary>` com `skip_serializing_if = "Option::is_none"`.

Regras que o código tem de seguir (do spec):

- **Páginas da grade** = as pranchetas de `regions()` (já com `range` e `skipBlank`); `artboards: ignore` → `BadSetting("imposition needs artboards: print them, not the art as one page")`.
- **Casa** = trim da primeira prancheta usada (para `custom`, a da primeira casa com página válida; senão a primeira de `regions`). Outras pranchetas de outro tamanho: centralizadas na casa, `area` recortada ao tamanho da casa mais a sangria permitida; aviso `"Artboard {n} is not the size of the grid's slots: it is centred and cut to them"` (uma vez por prancheta).
- **Grade:** largura `cols × cw + (cols − 1) × gapX`, altura idem. Ao redor, por lado: `max(sangria do lado, alcance das marcas)`, com as marcas = `set.marks.printer_marks()` com `trim = imp.cut_marks`. A grade (com o que fica ao redor) é centralizada na área papel − `max(margin, IMPOSITION_INSET)`.
- **Orientação:** sem `autoRotate`, a de `set.orientation`; com `autoRotate`, retrato se a grade cabe, senão paisagem se cabe. Não cabe em nenhuma → `BadSetting(format!("imposition: the grid {c} × {r} of {w} × {h} mm doesn't fit {paper}: at most {mc} × {mr} fit"))`, com mm arredondado a inteiro, `paper` = rótulo da `Media` ou `"the paper"` se custom, e o máximo de `most_that_fits`.
- **Folhas por `fill`** (`P` = pranchetas que saem, `n = cols × rows`):
  - `PerPage`: uma folha por prancheta de `P`, todas as casas com ela.
  - `Custom`: uma folha; casa `i` leva a prancheta `pages[i]` (1-based no documento; casa sem número = 1). Número que não está em `P` → casa vazia (`artboard: None`), aviso `"slot {i+1} asks for page {k}, which doesn't print: it is left empty"`, e entra em `ImpositionSummary.missing`.
  - `Sequence`: `P` em pedaços de `n`; a última folha deixa vazias as que sobram (`empty_slots`).
- **Limite:** `folhas × tintas × cópias > MAX_PAGES` → o erro de hoje (`"the job would print more than 2000 pages"`), checado antes de montar as células (Job::new já multiplica `layouts.len()`; impose também para cedo se `folhas > MAX_PAGES`).
- **Sangria por borda de cada casa:** borda de fora da grade = sangria inteira do lado; borda interna = `min(sangria do lado, gap/2)` (0 quando o espaço é 0).
- **Avisos de campos que não se aplicam:** `scaling != None` ou `placement != Placement::default()` → `"scaling and placement don't apply with imposition: the grid sets the size and place"`.
- `Layout.sheet = Some((k, N))` para a informação da página.

- [ ] **Step 1: Escrever os testes que falham** (em `crates/pdf/src/tests/impose.rs`; um helper `cards(n)` monta um documento com `n` pranchetas de 255.118 × 141.732 pt (90 × 50 mm), cada uma com um retângulo de cor própria cobrindo a prancheta mais 9 pt de sangria, e `setup.bleed = [9.0; 4]`).

```rust
const A4_GRID: &str = r#"{"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}"#;

#[test]
fn per_page_gives_one_full_sheet_per_page() {
    let pv = preview(&cards(3), &settings(serde_json::from_str(A4_GRID).unwrap())).unwrap();
    assert_eq!(pv.sheets.len(), 3);
    for (k, sh) in pv.sheets.iter().enumerate() {
        assert_eq!(sh.cells.len(), 10);
        assert!(sh.cells.iter().all(|c| c.page == Some(k + 1) && !c.missing));
        assert_eq!(sh.cells.iter().map(|c| c.slot).collect::<Vec<_>>(), (1..=10).collect::<Vec<_>>());
    }
    let i = pv.imposition.unwrap();
    assert_eq!((i.columns, i.rows, i.most, i.sheets, i.empty_slots), (2, 5, [2, 5], 3, 0));
}

#[test]
fn slots_touch_with_no_gap_and_are_centred() {
    let pv = preview(&cards(1), &settings(serde_json::from_str(A4_GRID).unwrap())).unwrap();
    let t: Vec<[f64; 4]> = pv.sheets[0].cells.iter().map(|c| c.trim).collect();
    assert!((t[0][2] - t[1][0]).abs() < 1e-6, "columns touch");
    assert!((t[0][3] - t[2][1]).abs() < 1e-6, "rows touch");
    let (w, h) = (t[1][2] - t[0][0], t[9][3] - t[0][1]);
    assert!((t[0][0] - (595.276 - w) / 2.0).abs() < 0.01 && (t[0][1] - (841.89 - h) / 2.0).abs() < 0.01, "centred: {t:?}");
}

#[test]
fn inner_bleed_is_cut_and_outer_bleed_stays() {
    let pv = preview(&cards(1), &settings(serde_json::from_str(A4_GRID).unwrap())).unwrap();
    let c0 = &pv.sheets[0].cells[0]; // top-left
    // area is in document space: the artboard is [0, 0, 255.118, 141.732]
    assert!((c0.area[0] + 9.0).abs() < 1e-6 && (c0.area[1] + 9.0).abs() < 1e-6, "outer edges keep the bleed");
    assert!((c0.area[2] - 255.118).abs() < 0.01 && (c0.area[3] - 141.732).abs() < 0.01, "inner edges are cut at the trim");
    let gap = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "gapX": 10}}));
    let c0 = preview(&cards(1), &gap).unwrap().sheets[0].cells[0].clone();
    assert!((c0.area[2] - (255.118 + 5.0)).abs() < 0.01, "half the gap");
}

#[test]
fn custom_puts_the_chosen_page_in_one_slot() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 1, 1, 1, 1, 2]}}));
    let pv = preview(&cards(2), &s).unwrap();
    assert_eq!(pv.sheets.len(), 1);
    let pages: Vec<Option<usize>> = pv.sheets[0].cells.iter().map(|c| c.page).collect();
    assert_eq!(pages, [1, 1, 1, 1, 1, 2, 1, 1, 1, 1].map(Some).to_vec(), "unnumbered slots use page 1");
}

#[test]
fn a_slot_asking_for_a_missing_page_is_left_empty() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 1, 1, 1, 1, 4]}}));
    let pv = preview(&cards(3), &s).unwrap();
    let c = &pv.sheets[0].cells[5];
    assert!(c.missing && c.page.is_none());
    assert_eq!(pv.imposition.unwrap().missing, vec![6]);
    assert!(pv.warnings.iter().any(|w| w == "slot 6 asks for page 4, which doesn't print: it is left empty"));
    // A page left out by the range counts as missing too.
    let s = settings(json!({"media": "a4", "autoRotate": false, "artboards": "range", "range": "1", "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [2]}}));
    assert_eq!(preview(&cards(3), &s).unwrap().imposition.unwrap().missing, vec![1]);
}

#[test]
fn sequence_runs_on_and_leaves_the_rest_empty() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "sequence"}}));
    let pv = preview(&cards(12), &s).unwrap();
    assert_eq!(pv.sheets.len(), 2);
    assert_eq!(pv.sheets[1].cells.iter().filter(|c| c.page.is_some()).count(), 2);
    assert_eq!(pv.sheets[1].cells[0].page, Some(11));
    assert_eq!(pv.imposition.unwrap().empty_slots, 8);
}

#[test]
fn changing_fill_keeps_the_pages_list() {
    let s = settings(json!({"imposition": {"columns": 2, "rows": 2, "fill": "perPage", "pages": [2, 1]}}));
    assert_eq!(serde_json::to_value(&s).unwrap()["imposition"]["pages"], json!([2, 1]));
}

#[test]
fn a_grid_that_does_not_fit_is_refused_with_the_most_that_fits() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 3, "rows": 4}}));
    let e = preview(&cards(1), &s).unwrap_err();
    assert!(matches!(&e, PdfError::BadSetting(m) if m == "imposition: the grid 3 × 4 of 90 × 50 mm doesn't fit A4: at most 2 × 5 fit"), "{e:?}");
    assert_eq!(most_that_fits(&cards(1), &s).unwrap(), (2, 5, Orientation::Portrait));
}

#[test]
fn artboards_of_another_size_are_centred_and_cut() {
    let mut d = cards(2);
    d.artboards[1].rect = Rect::new(400.0, 0.0, 500.0, 300.0); // 100 × 300 pt
    let s = settings(json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}));
    let pv = preview(&d, &s).unwrap();
    assert!(pv.warnings.iter().any(|w| w == "Artboard 2 is not the size of the grid's slots: it is centred and cut to them"));
    let c = &pv.sheets[1].cells[0];
    assert!(c.area[3] - c.area[1] <= 141.732 + 9.0 + 0.01, "cut to the slot height plus the outer bleed: {:?}", c.area);
}

#[test]
fn imposition_ignores_scaling_with_a_warning() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "scaling": "fit", "imposition": {"columns": 2, "rows": 5}}));
    let pv = preview(&cards(1), &s).unwrap();
    assert!(pv.warnings.iter().any(|w| w.starts_with("scaling and placement don't apply with imposition")));
    assert_eq!(pv.sheets[0].scale, [100.0, 100.0]);
}

#[test]
fn too_many_sheets_are_refused_before_they_are_made() {
    let s = settings(json!({"media": "a4", "autoRotate": false, "copies": 999, "imposition": {"columns": 2, "rows": 5}}));
    assert!(matches!(preview(&cards(3), &s), Err(PdfError::BadSetting(m)) if m.contains("more than 2000 pages")));
}
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p vectorcraft-pdf impose`
Expected: FAIL (não compila: `cells`, `imposition` no preview, `most_that_fits` não existem).

- [ ] **Step 3: Implementar `impose::layout` e `most_that_fits` em `crates/pdf/src/print/impose.rs`**

Reaproveite `layout::turns` (tornar `pub(super)`) e `outset`. O `place` de cada casa é `translate(canto da casa + centralização) · translate(−origem da prancheta)` (escala 1). O `area` é `outset(prancheta, sangria por borda)` recortado ao retângulo da casa mais a sangria permitida, em espaço do documento.

- [ ] **Step 4: Ligar em `layout::layout`**: no começo, `if let Some(imp) = set.imposed() { return impose::layout(doc, set, imp, warnings).map(|l| (l, vec![])); }`. As outras construções de `Layout` ganham `cells: vec![], sheet: None`.

- [ ] **Step 5: Preencher o preview em `print.rs`**: `PageSummary.cells` a partir de `Layout.cells` (`transform = (l.view * c.place).as_coeffs()`, `trim` = `l.view.transform_rect_bbox(c.trim)`, `missing` = casa de `custom` com número que não sai); `PrintPreview.imposition` quando `set.imposed()` é `Some` (`most` de `most_that_fits`, `sheets` = número de layouts).

- [ ] **Step 6: Rodar e ver passar**

Run: `cargo test -p vectorcraft-pdf impose && cargo test -p vectorcraft-pdf print`
Expected: PASS, incluindo `imposition_needs_artboards` da Task 1 e todos os testes `print` antigos.

- [ ] **Step 7: Commit**

```bash
cargo xtask ci
git add crates/pdf/src/print crates/pdf/src/print.rs crates/pdf/src/tests/impose.rs crates/pdf/src/tests.rs
git commit -m "PRINT.1: the print engine lays out a grid of slots per sheet (one sheet per page, per slot or in sequence)"
```

---

### Task 3: Desenhar as casas e as marcas de corte da grade (PDF e PostScript)

**Files:**
- Modify: `crates/doc/src/marks.rs`, `crates/pdf/src/marks.rs`, `crates/pdf/src/print.rs`, `crates/pdf/src/export/writer.rs`, `crates/pdf/src/export/entry.rs`, `crates/eps/src/print.rs`, `crates/engine/src/cmd/print.rs` (só a montagem do `PrintPage`)
- Test: `crates/pdf/src/tests/impose.rs`, testes do módulo em `crates/doc/src/marks.rs`

**Interfaces:**
- Consumes: `Layout.cells`, `Layout.sheet` (Task 2).
- Produces:
  - `impl PrinterMarks { pub fn grid_cuts(&self, grid: Rect, xs: &[f64], ys: &[f64], bleed: [f64; 4]) -> Vec<(Point, Point)> }`: para cada `x` em `xs`, um traço acima e um abaixo de `grid`; para cada `y` em `ys`, um à esquerda e um à direita; cada traço começa a `self.gap(bleed)` da borda e tem `Self::LENGTH`. Vale para os dois estilos (o japonês usa a mesma linha simples na grade; decisão minha, anotada no fork log).
  - `PrinterMarks::art(&self, trim, bleed, spots, info, cuts: &[(Point, Point)], alloc)`: desenha `cuts` com o mesmo `reg` das linhas de corte. `crate::marks::art` ganha o mesmo `cuts` (a exportação de PDF passa `&[]`).
  - `pub struct PlannedCell { pub place: Affine, pub area: Rect }`; `PlannedSheet.cells: Vec<PlannedCell>` (as casas com arte; vazio sem imposição).
  - `Sheet.cells: &'a [(Affine, Rect)]`; vazio = desenha `place`/`area` como hoje.
  - `vectorcraft_eps::PrintPage.cells: Vec<(Affine, Rect)>`; vazio = como hoje.
  - Informação da página com imposição: depois do título e da data, `"  ·  sheet {k+1} of {N}"` (sem prancheta).

- [ ] **Step 1: Escrever os testes que falham**

```rust
// crates/doc/src/marks.rs, mod tests
#[test]
fn grid_cuts_mark_every_cut_line_outside_the_grid() {
    let m = PrinterMarks { trim: true, ..Default::default() };
    let g = Rect::new(0.0, 0.0, 200.0, 500.0);
    let cuts = m.grid_cuts(g, &[0.0, 100.0, 200.0], &[0.0, 100.0, 200.0, 300.0, 400.0, 500.0], [0.0; 4]);
    assert_eq!(cuts.len(), 3 * 2 + 6 * 2);
    assert!(cuts.iter().all(|(a, b)| !g.contains(*a) && !g.contains(*b)));
}
```

```rust
// crates/pdf/src/tests/impose.rs
#[test]
fn a_card_grid_prints_ten_cards_and_cut_marks() {
    let r = job(&cards(1), json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}));
    assert_eq!(r.pages, 1);
    let p = &pages(&r.bytes)[0];
    assert_eq!(p.1.iter().filter(|(_, paint)| rgb8(paint) == CARD_COLORS[0]).count(), 10, "ten cards");
}

#[test]
fn no_card_bleeds_over_its_neighbour() {
    // A checkerboard of two cards, so a neighbour's bleed would show as the wrong colour.
    let s = json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5, "fill": "custom", "pages": [1, 2, 2, 1, 1, 2, 2, 1, 1, 2]}});
    let r = job(&cards(2), s.clone());
    let pv = preview(&cards(2), &settings(s)).unwrap();
    // Render the page with render_region (as tests/print.rs does): for every cell, the pixel
    // 2 pt inside each of its inner edges is its own card's colour.
    assert_inner_edges_clean(&r.bytes, &pv.sheets[0].cells);
}

#[test]
fn per_page_with_copies_and_separations_counts_right() {
    let r = job(&cards(3), json!({"media": "a4", "autoRotate": false, "copies": 2, "imposition": {"columns": 2, "rows": 5}}));
    assert_eq!(r.pages, 6);
    let r = job(&cards(3), json!({"media": "a4", "autoRotate": false, "output": {"mode": "separations"}, "imposition": {"columns": 2, "rows": 5}}));
    assert_eq!(r.pages, 3 * 4, "three sheets, four process plates");
}

#[test]
fn page_info_says_which_sheet() {
    let r = job(&cards(2), json!({"media": "a4", "autoRotate": false, "marks": {"pageInfo": true}, "imposition": {"columns": 2, "rows": 5}}));
    let back = import(&r.bytes).unwrap();
    assert!(texts(&back).iter().any(|t| t.contains("sheet 2 of 2")));
}

#[test]
fn for_printer_turns_the_cells_with_the_sheet() {
    let s = json!({"media": "a4", "autoRotate": false, "orientation": "landscape", "imposition": {"columns": 3, "rows": 3}});
    let opts = PrintOptions { settings: settings(s), for_printer: true, ..Default::default() };
    let plan = plan(&cards(1), &opts).unwrap();
    let sh = &plan.sheets[0];
    assert!(sh.size.0 < sh.size.1, "written upright");
    let on_page = |c: &PlannedCell| (sh.view * c.place).transform_rect_bbox(c.area);
    assert!(sh.cells.iter().all(|c| Rect::new(0.0, 0.0, sh.size.0, sh.size.1).contains_rect(on_page(c).inset(-0.01))));
}

#[test]
fn the_plan_has_a_cell_per_slot_for_the_writers() {
    // The PostScript output itself is checked through file.print in Task 4.
    let plan = plan(&cards(1), &PrintOptions { settings: settings(serde_json::from_str(A4_GRID).unwrap()), ..Default::default() }).unwrap();
    assert_eq!(plan.sheets[0].cells.len(), 10);
}
```

`CARD_COLORS`, `assert_inner_edges_clean(bytes, cells)` e `texts(doc)` são helpers do arquivo de teste (cores fixas por prancheta; `render_region` de `vectorcraft_testkit::raster`, como em `tests/print.rs`).

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p vectorcraft-pdf impose && cargo test -p vectorcraft-doc marks`
Expected: FAIL (não compila).

- [ ] **Step 3: `grid_cuts` e o parâmetro `cuts` em `crates/doc/src/marks.rs`**; `crate::marks::art` repassa; `export/entry.rs` passa `&[]`.

- [ ] **Step 4: `marks_art` em `print.rs`**: com imposição, `PrinterMarks { trim: false, ..marks }` em volta de `l.trim` (a grade) com `l.bleed`; `cuts = marks.grid_cuts(l.trim, xs, ys, l.bleed)` só se `imp.cut_marks`, onde `xs`/`ys` são as bordas das colunas e linhas (com espaço, as duas bordas de cada espaço); a informação ganha `sheet k of N`. Se nenhuma marca está ligada e `cut_marks` também não, `None`.

- [ ] **Step 5: `Writer::page` desenha cada célula**: extraia o bloco que vai de `push_transform(place)` até o `pop` do `place` para `fn art(&mut self, s: &mut Surface, ex: &mut Exporter, sheet: &Sheet, place: Affine, area: Rect, paper: Rect)`; `page()` chama para cada `(place, area)` de `sheet.cells`, ou uma vez com `(sheet.place, sheet.area)` quando vazio. O grupo de página (isolado/CMYK) continua um por página, envolvendo todas as células.

- [ ] **Step 6: `PlannedSheet.cells` em `plan()`** (de `Layout.cells` com `artboard.is_some()`); `upright()` não muda (as células estão em espaço de desenho). `PlannedSheet::sheet()` passa `cells`.

- [ ] **Step 7: PostScript**: `PrintPage.cells`; em `sheet()` o bloco `q … place cm … clip … art … Q` roda uma vez por célula (o `Scene` da arte é feito uma vez por região: `Scene::new(p.doc, &opts(area)).run()` por célula). Em `crates/engine/src/cmd/print.rs`, o `PrintPage` recebe `cells: sh.cells.iter().map(|c| (c.place, c.area)).collect()`.

- [ ] **Step 8: Rodar e ver passar**

Run: `cargo test -p vectorcraft-pdf && cargo test -p vectorcraft-doc marks && cargo test -p vectorcraft-eps`
Expected: PASS (novos e antigos).

- [ ] **Step 9: Commit**

```bash
cargo xtask ci
git add crates/doc/src/marks.rs crates/pdf/src crates/eps/src/print.rs crates/engine/src/cmd/print.rs
git commit -m "PRINT.1: imposed sheets print every slot with grid cut marks, in PDF and PostScript"
```

---

### Task 4: A automação: comandos, varredura de entradas e registro do Fork

**Files:**
- Modify: `crates/engine/src/cmd/print.rs`, `crates/engine/tests/command_sweep.rs`, `docs/windows-cdr-fork.md`
- Test: `crates/engine/src/tests/printimpose.rs` (novo; registrado ao lado de `tests/printpreview.rs`)

**Interfaces:**
- Consumes: `vectorcraft_pdf::{most_that_fits, Imposition, ImpositionFill}`, `PageSummary.cells`, `PrintPreview.imposition`.
- Produces:
  - Comando `query "print.imposition.most"`, título `"Imposition: Most That Fits"`, parâmetros `{preset?, settings?}` como `print.preview` → `{columns, rows, orientation}`. É o que o botão "Máximo que cabe" e a faixa "Usar 2 × 5" da tela (PRINT.2) vão chamar quando a grade não cabe.
  - Descrições de `print.setup` (o trecho `imposition: {columns: 1, rows: 1 (1–50 each, 500 slots at most; 1 × 1 is off), gapX, gapY (pt, 0–141.7), pages: [1-based page per slot, across then down; missing ones are 1], fill: perPage (default: one sheet per page) | custom (one sheet, each slot its page) | sequence (pages in order across slots and sheets), cutMarks: true}`), de `print.preview` (`sheets[].cells: [{slot, page, missing, transform, area, trim}]`, `imposition: {columns, rows, most, sheets, emptySlots, missing}`) e de `file.print` (com imposição, `copies` repete cada folha montada).
  - `areas()` usa as células quando há (cada `transform`/`area` de `cells`), e as áreas do PostScript em `print()` idem.

- [ ] **Step 1: Escrever os testes que falham**

```rust
#[test]
fn file_print_imposes_through_the_engine() {
    let mut s = cards_session(3); // file.new + 2 more artboards of 255.118 × 141.732 pt
    let set = json!({"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}});
    let r = s.execute("file.print", &json!({"settings": set})).unwrap();
    assert_eq!(r["pages"], json!(3));
    let r = s.execute("file.print", &json!({"settings": set, "format": "postscript"})).unwrap();
    assert_eq!(r["pages"], json!(3));
}

#[test]
fn print_setup_stores_imposition_and_old_settings_stay_the_same() {
    let mut s = cards_session(1);
    let before = s.execute("print.setup", &json!({})).unwrap()["settings"].clone();
    assert!(before.get("imposition").is_none());
    s.execute("print.setup", &json!({"settings": {"imposition": {"columns": 2, "rows": 5}}})).unwrap();
    let v = s.execute("print.setup", &json!({})).unwrap()["settings"]["imposition"].clone();
    assert_eq!((v["fill"].clone(), v["cutMarks"].clone()), (json!("perPage"), json!(true)));
}

#[test]
fn preview_lists_cells_and_most_that_fits() {
    let mut s = cards_session(1);
    let v = s.execute("print.preview", &json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 2, "rows": 5}}})).unwrap();
    assert_eq!(v["sheets"][0]["cells"].as_array().unwrap().len(), 10);
    assert_eq!(v["imposition"]["most"], json!([2, 5]));
    let m = s.execute("print.imposition.most", &json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 3, "rows": 6}}})).unwrap();
    assert_eq!((m["columns"].clone(), m["rows"].clone(), m["orientation"].clone()), (json!(2), json!(5), json!("portrait")));
}

#[test]
fn a_grid_that_does_not_fit_is_a_clear_error() {
    let mut s = cards_session(1);
    let e = s.execute("file.print", &json!({"settings": {"media": "a4", "autoRotate": false, "imposition": {"columns": 3, "rows": 4}}})).unwrap_err();
    assert!(e.to_string().contains("at most 2 × 5 fit"), "{e}");
}
```

E em `structured_junk` de `command_sweep.rs`:

```rust
("print.preview", json!({"settings": {"imposition": {"columns": 50, "rows": 10, "pages": [9999, 0, -1, "x"], "gapX": 1e308}}})),
("print.preview", json!({"settings": {"imposition": {"columns": 1e9, "rows": -3, "fill": "zigzag"}}})),
("print.imposition.most", json!({"settings": {"imposition": {"columns": 2, "rows": 2}, "artboards": "ignore"}})),
("file.print", json!({"settings": {"copies": 999, "imposition": {"columns": 20, "rows": 25, "fill": "perPage"}}})),
("print.setup", json!({"settings": {"imposition": null}})),
```

- [ ] **Step 2: Rodar e ver falhar**

Run: `cargo test -p vectorcraft-engine printimpose`
Expected: FAIL (`print.imposition.most` não existe).

- [ ] **Step 3: Implementar o comando, as descrições e `areas()`** em `crates/engine/src/cmd/print.rs`. O novo comando usa `preset_or_saved` e `pdf_error` como `preview`; sem `imposition`, responde com o máximo para 1 × 1 de partida (a conta não depende das colunas pedidas).

- [ ] **Step 4: Rodar a varredura e os testes**

Run: `cargo test -p vectorcraft-engine printimpose && cargo test -p vectorcraft-engine --test command_sweep`
Expected: PASS, sem pânico.

- [ ] **Step 5: Registrar no fork log** — seção nova em `docs/windows-cdr-fork.md`, `## Imposition in the print engine (2026-12-08)`: o objeto `imposition`, os três modos com `perPage` como padrão, os limites, a área de 5 mm, a sangria recortada entre casas, as marcas de corte da grade (com a linha simples também no estilo japonês), `sheet n of N` na informação da página, `print.imposition.most`, e que a tela vem em PRINT.2/PRINT.3.

- [ ] **Step 6: CI e commit**

```bash
cargo xtask ci
git add crates/engine docs/windows-cdr-fork.md
git commit -m "PRINT.1: print.setup, print.preview and file.print take imposition; print.imposition.most"
```

- [ ] **Step 7: Instalar o build para o Lucas testar pela porta 18979**: avisar que há build novo para instalar em `%LOCALAPPDATA%\Programs\VectorCraftFork\desktop-cdr\Fork-v2.exe` (o passo de instalação está em `docs/windows-cdr-fork.md`, seção "Separate per-user installation").

---

## Depois deste plano

- **PRINT.2** (Visualizar impressão grande, partes 1 e 2 do spec) e **PRINT.3** (janela Imprimir com abas) ganham planos próprios quando este estiver no ar: eles dependem de `PageSummary.cells`, `PrintPreview.imposition` e `print.imposition.most` como ficarem aqui.
- **HELP.1–4** (Ajudante com IA) é independente da impressão e tem plano próprio.
