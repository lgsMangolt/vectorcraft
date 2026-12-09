# FONT.1 — PDF com fonte ausente abre em curvas: plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Quem abre um PDF/`.ai` com fonte que não tem escolhe entre abrir esses textos em curvas (iguais ao PDF) ou mantê-los como texto, uma vez ou para sempre.

**Architecture:** Um terceiro modo de texto no importador de PDF (`outlinesMissing`: só os textos de fonte ausente e embutida viram curvas). O motor aplica a preferência `pdfMissingFonts` ao abrir e ganha `file.reopenAsCurves`, que relê o documento recém-aberto nesse modo. A janela de fontes ausentes que já existe oferece a escolha; a janela Importar PDF ganha o campo "Text".

**Tech Stack:** Rust; `crates/pdf` (importador sobre craft_pdf), `crates/engine` (comandos, preferências), `crates/ui-egui` (egui; textos via `tl!` + `src/i18n/*.tsv`).

**Spec:** `docs/superpowers/specs/2026-12-09-pdf-fonte-ausente-design.md`

## Global Constraints

- Sem pânico: nada de `unwrap`/`expect`/indexação que possa falhar fora dos testes; toda entrada nova checada (valor de `textAs` e de `pdfMissingFonts` fora da lista → erro claro).
- Os valores exatos: `textAs`: `text` | `outlines` | `outlinesMissing`; preferência `pdfMissingFonts`: `ask` (padrão) | `outlines` | `text`, seção "File Handling", grupo "Files", rótulo "PDF With Missing Fonts".
- Só o texto de fonte **ausente e embutida no arquivo** vira curva; texto de fonte disponível continua texto editável; fonte ausente sem programa embutido continua texto (fonte trocada) e segue no aviso de fonte ausente.
- Abrir PDFs sem fonte ausente, ou com `textAs` dado explicitamente, fica como hoje (testes atuais passam sem mudança).
- Mensagens do motor em inglês; textos novos da tela com `tl!` e tradução em `crates/ui-egui/src/i18n/pt-br.tsv` (as outras línguas seguem a regra do teste de catálogo do repositório).
- Nada de ícone ou arte do Corel.
- `cargo xtask ci` passando antes de cada commit (use `CARGO_BUILD_JOBS=4`; duas falhas antigas conhecidas: `vectorcraft-cli fileio::help_lists_readable_formats` e `vectorcraft-ui-egui brand::tests::the_icon_decodes_to_a_128_px_tile`); mensagens começam com `FONT.1:` e terminam com `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Coisa só do Fork: registrar em `docs/windows-cdr-fork.md`; não mexer em `target-app-parity.md`, `gaps.md`, `roadmap.md`, `ROADMAP.md`. O wasm continua compilando.

## Review Focus

1. Um `.ai` que abre pela cópia de edição (não pelo PDF) com `outlinesMissing`: não há desenho de letra para copiar → lê como `text`, `outlinedFonts: []`, e reabrir em curvas diz que não há o que converter (teste na Tarefa 2).
2. Reabrir depois de editar o documento: recusar com mensagem clara, nunca jogar fora o trabalho (teste na Tarefa 2).
3. PDF com senha ou só algumas páginas: reabrir usa as mesmas páginas, recorte e senha da abertura (teste na Tarefa 2).
4. Mesma fonte ausente em vários textos e tamanhos: todos viram curva, o nome aparece uma vez em `outlinedFonts` (teste na Tarefa 1).
5. Escolher "Lembrar" grava a preferência e a próxima abertura não pergunta (teste na Tarefa 3).

---

### Task 1: O modo `outlinesMissing` no importador

**Files:**
- Modify: `crates/pdf/src/lib.rs` (choice `TextAs`, `ImportReport`), `crates/pdf/src/import/builder.rs` (`type_glyph`, `font_name`), `crates/pdf/src/import/entry.rs` (aviso de fonte ausente, relatório)
- Test: `crates/pdf/src/tests/live_text.rs`

**Interfaces:**
- Produces: `TextAs::OutlinesMissing` (id `"outlinesMissing"`, rótulo `"Outlines for Missing Fonts"`); `ImportReport.outlined_fonts: Vec<String>` (famílias cujos textos viraram curvas, sem repetição, na ordem em que aparecem).

- [ ] **Step 1: Testes que falham** (reusam `one_line_pdf`, `uninstalled_serif`, `uninstalled_font`, `SOURCE_SERIF`, `texts`, `outlines` do arquivo)

```rust
#[test]
fn outlines_missing_turns_only_the_missing_font_into_curves() {
    // Uma página com duas linhas: uma numa fonte instalada, outra numa ausente (embutida).
    let bytes = two_line_pdf(SOURCE_SERIF.to_vec(), "Installed", uninstalled_serif(), "Serif Hamburg");
    let r = import_with_report(&bytes, &ImportOptions { text_as: TextAs::OutlinesMissing, ..Default::default() }).unwrap();
    let t = texts(&r.document);
    assert_eq!(t.iter().map(|t| t.plain_text()).collect::<Vec<_>>(), vec!["Installed"]);
    let drawn = outlines(&r.document).bounding_box();
    let alone = import_with_report(&one_line_pdf(uninstalled_serif(), "Serif Hamburg"), &ImportOptions { text_as: TextAs::Outlines, ..Default::default() }).unwrap();
    let want = outlines(&alone.document).bounding_box();
    assert!((drawn.width() - want.width()).abs() < 0.01, "the file's own glyphs: {drawn:?} vs {want:?}");
    assert_eq!(r.outlined_fonts.len(), 1);
    assert!(!r.warnings.iter().any(|w| w.contains("fallback font")), "{:?}", r.warnings);
}

#[test]
fn outlines_missing_names_a_font_once_however_many_runs_use_it() {
    let bytes = two_line_pdf(uninstalled_font(), "Gagaku", uninstalled_font(), "Bunraku");
    let r = import_with_report(&bytes, &ImportOptions { text_as: TextAs::OutlinesMissing, ..Default::default() }).unwrap();
    assert!(texts(&r.document).is_empty());
    assert_eq!(r.outlined_fonts, vec!["Source Sans 9".to_string()]);
}

#[test]
fn outlines_missing_keeps_text_whose_font_is_not_in_the_file() {
    // PDF escrito à mão: /Type1 /BaseFont /NoSuchFontAtAll, sem FontFile.
    let r = import_with_report(&unembedded_font_pdf("NoSuchFontAtAll", "Plain"), &ImportOptions { text_as: TextAs::OutlinesMissing, ..Default::default() }).unwrap();
    assert_eq!(texts(&r.document).len(), 1);
    assert!(r.outlined_fonts.is_empty());
    assert!(r.warnings.iter().any(|w| w.contains("fallback font")), "{:?}", r.warnings);
}
```

`two_line_pdf(font_a, text_a, font_b, text_b)` (linhas em y 50 e 120, 24 pt) e `unembedded_font_pdf(base_font, text)` são ajudantes novos no arquivo de teste. Também: `text` e `outlines` continuam com `outlined_fonts` vazio e `outlines` igual a hoje (asserção a mais em `outlined_text_in_a_missing_font_keeps_the_embedded_glyphs`: `r.outlined_fonts.is_empty()`).

- [ ] **Step 2: Rodar e ver falhar** — `cargo test -p vectorcraft-pdf live_text` → não compila (`OutlinesMissing`, `outlined_fonts`).

- [ ] **Step 3: Implementar.** Em `type_glyph`, com `OutlinesMissing`, resolver a fonte (`font_name`) antes de juntar o glifo: se a família não foi encontrada **e** o glifo tem programa embutido (`o.font_data()` presente — confirmar no craft_pdf que fonte não embutida não traz dados), devolver `false` (o glifo fica como contorno) e anotar a família em `outlined_fonts`; senão segue como `Text`. Família anotada como curva não entra em `missing_fonts` (o aviso "fallback font" lista só as que ficaram texto). Fora de `type_glyph`, `OutlinesMissing` se comporta como `Text` em todo lugar que hoje compara com `TextAs::Text`/`Outlines` dentro de `crates/pdf` (procurar os usos).

- [ ] **Step 4: Rodar e passar** — `cargo test -p vectorcraft-pdf live_text` e `cargo test -p vectorcraft-pdf` → PASS.

- [ ] **Step 5: CI e commit** — `git commit -m "FONT.1: the PDF importer can turn only the text in missing fonts into curves (textAs outlinesMissing)"`

---

### Task 2: Motor — preferência, resultado da abertura e `file.reopenAsCurves`

**Files:**
- Modify: `crates/engine/src/prefs.rs` (`Prefs.pdf_missing_fonts: String`, padrão `"ask"`), `crates/engine/src/cmd/prefscmds.rs` (entrada `p!("pdfMissingFonts", "File Handling", "Files", "PDF With Missing Fonts", choice(&[("ask", "Ask"), ("outlines", "Open as Curves"), ("text", "Keep as Text")]))`), `crates/engine/src/cmd/fileio/load.rs`, `crates/engine/src/cmd/fileio/pdfimport.rs` (doc do `textAs`), `crates/engine/src/cmd/fileio/commands.rs` (descrições), `crates/engine/src/doc_state.rs`, `crates/engine/tests/command_sweep.rs`
- Test: `crates/engine/src/tests/missingcurves.rs` (novo, registrado como os outros em `crates/engine/src/tests.rs`)

**Interfaces:**
- Consumes: `TextAs::OutlinesMissing`, `ImportReport.outlined_fonts` (Tarefa 1).
- Produces:
  - Resultado de `document.open`/`file.open` ganha `outlinedFonts: [família]` (vazio quando nada virou curva). Descrição de `textAs` ganha `| outlinesMissing (only text in fonts that aren't available and that the file carries becomes glyph paths; the rest stays type)`.
  - Abrir PDF/`.ai`/`.ait` **sem** `textAs` nos parâmetros usa `outlinesMissing` quando `pdfMissingFonts` é `outlines`; com `ask` ou `text`, `text` (como hoje).
  - `DocState.reopen: Option<Reopen>` com `Reopen { params: Value, revision: u64 }`: os parâmetros da abertura (sem `dataBase64`; com `password` só em memória, nunca salvo) e a revisão logo após abrir. Só preenchido para PDF/`.ai`/`.ait` abertos de um `path`.
  - Comando `file.reopenAsCurves`, título `"Reopen with Missing Fonts as Curves"`, parâmetros `{}` → `{outlinedFonts, warnings}`: relê o arquivo do `path` com `reopen.params` + `textAs: outlinesMissing` e troca o documento (`Session::replace_document`, como `file.revert`). Erros (inglês): sem `reopen` → `"only a PDF or Illustrator file just opened from disk can be reopened with its missing fonts as curves"`; revisão mudou → `"the document changed since it opened: undo the changes or revert it first"`.
  - Pelas cópias de edição de `.ai` (`reads_layers_alone`, `layered`, `outlined_if_asked`): `OutlinesMissing` lê como `Text`, e `outlinedFonts` sai vazio.

- [ ] **Step 1: Testes que falham** (ajudantes de PDF: gerar os bytes com as mesmas fontes da Tarefa 1 — `crates/engine` já tem testes que montam PDF, ver `tests_pdffidelity.rs` — e gravar num arquivo temporário para ter `path`)

```rust
#[test] fn open_reports_outlined_fonts_and_the_preference_picks_the_mode() {
    // pdfMissingFonts ask (padrão): abre como texto, outlinedFonts [].
    // prefs.set pdfMissingFonts outlines: a mesma abertura → outlinedFonts == ["Source Sans 9"], nenhum texto.
    // com textAs: "text" explícito e a preferência em outlines: continua texto.
}
#[test] fn reopen_as_curves_rereads_with_the_same_pages_crop_and_password() {
    // PDF de 3 páginas, com senha, aberto com pages "2", cropTo "media", password: reopenAsCurves
    // → 1 artboard do tamanho da media box da página 2, texto ausente em curvas, path igual.
}
#[test] fn reopen_as_curves_refuses_after_an_edit_and_for_other_files() {
    // edita (object.move) → erro "changed since it opened"; documento intacto.
    // SVG aberto, e PDF aberto por dataBase64 sem path → erro "only a PDF or Illustrator file".
}
#[test] fn an_ai_read_from_its_editing_copy_has_nothing_to_turn_into_curves() {
    // um .ai de fixture que abre pela cópia de edição (os testes de tests_aiimport.rs mostram qual):
    // textAs outlinesMissing → outlinedFonts [], texto continua texto.
}
```

O implementador escreve os corpos com essas asserções exatas. Em `command_sweep.rs` (`structured_junk`):

```rust
("file.open", json!({"name": "x.pdf", "dataBase64": "JVBERi0=", "textAs": "outlinesMissingX"})),
("prefs.set", json!({"key": "pdfMissingFonts", "value": "sometimes"})),
("file.reopenAsCurves", json!({"textAs": 7})),
```

- [ ] **Step 2: Rodar e ver falhar** — `cargo test -p vectorcraft-engine missingcurves` → FAIL.
- [ ] **Step 3: Implementar** o que o bloco Interfaces fixa. A preferência entra em `open_bytes_with` (antes de `read_for_open`), só quando `p` não tem `textAs` e o formato lido é PDF/`.ai`/`.ait`.
- [ ] **Step 4: Rodar e passar** — `cargo test -p vectorcraft-engine missingcurves && cargo test -p vectorcraft-engine --test command_sweep` → PASS, sem pânico; testes de abertura atuais sem mudança.
- [ ] **Step 5: CI e commit** — `git commit -m "FONT.1: opening follows pdfMissingFonts, reports outlinedFonts, and file.reopenAsCurves rereads a PDF with its missing fonts as curves"`

---

### Task 3: A tela — escolha na janela de fontes ausentes, campo na Importar PDF, registro

**Files:**
- Modify: `crates/ui-egui/src/dialogs/missing_fonts.rs` (+ `missing_fonts/tests.rs`), `crates/ui-egui/src/dialogs/import_pdf.rs` (+ `dialogs/tests_import_pdf.rs`), `crates/ui-egui/src/i18n/pt-br.tsv` (e as demais `.tsv` se o teste de catálogo exigir), `docs/windows-cdr-fork.md`

**Interfaces:**
- Consumes: `file.reopenAsCurves`, `prefs.set pdfMissingFonts`, `DocState.reopen` (Tarefa 2); `textAs` `outlinesMissing` (Tarefa 1).
- Produces: campos novos do diálogo `missingFonts`: `curves` (`true` quando o documento tem `reopen` e a preferência é `ask`), `remember` (bool, padrão `false`), `answer` (`"curves"` | `"text"`; definir e confirmar faz a escolha — é como a automação e os testes respondem). Campo novo do diálogo `importPdf`: `textAs` (`text` | `outlinesMissing` | `outlines`; padrão `outlinesMissing` quando a preferência é `outlines`, senão `text`).

- [ ] **Step 1: Testes que falham**
  - `missing_fonts/tests.rs`: `a_pdf_with_a_missing_font_offers_curves` — abrir (pelo caminho da tela) um PDF de arquivo com fonte ausente embutida → diálogo `missingFonts` com `curves: true`; `answer: "curves"` + confirmar → documento sem texto, status com o número de fontes em curvas, diálogo fechado. `keep_as_text_with_remember_stops_asking` — `answer: "text"`, `remember: true` → `prefs pdfMissingFonts == "text"`, documento intacto; nova abertura do mesmo PDF não mostra `curves` (a lista de fontes ainda aparece). `remember_curves_opens_the_next_one_as_curves` — `answer: "curves"`, `remember: true` → preferência `outlines`; a próxima abertura já vem sem texto e sem a escolha.
  - `missing_fonts/tests.rs`: `a_document_that_cannot_be_reopened_gets_no_choice` — SVG com fonte ausente → `curves` ausente/`false`.
  - `tests_import_pdf.rs`: `the_text_field_goes_into_the_open` — `textAs: "outlinesMissing"` no diálogo de um PDF de várias páginas → o documento aberto não tem o texto ausente.
- [ ] **Step 2: Rodar e ver falhar** — `cargo test -p vectorcraft-ui-egui missing_fonts tests_import_pdf`.
- [ ] **Step 3: Implementar.** No topo do corpo do `missingFonts`, quando `curves`: o texto `tl!("Missing fonts: open their text as curves? It then prints exactly like the PDF, but can't be edited as text.")`, dois botões `tl!("Open as Curves")` e `tl!("Keep as Text")`, e a caixa `tl!("Remember my choice")`. "Open as Curves" executa `file.reopenAsCurves` (o erro vai para o status, o diálogo continua). Com `remember`, grava a preferência antes. Depois da escolha, a lista de fontes que sobrou (as não embutidas) continua no diálogo como hoje; se não sobrou nenhuma, o diálogo fecha. Na Importar PDF, o campo "Text" no mesmo estilo de "Crop to", com rótulos `tl!("Keep as Text")`, `tl!("Curves for Missing Fonts")`, `tl!("All as Curves")`, e o valor entra nos parâmetros da abertura e do place. pt-BR: "Fontes ausentes: abrir o texto delas em curvas? Assim imprime igual ao PDF, mas não dá para editar como texto." / "Abrir em curvas" / "Manter como texto" / "Lembrar minha escolha" / "Texto" / "Curvas nas fontes ausentes" / "Tudo em curvas" / "PDF com fontes ausentes" / "Perguntar".
- [ ] **Step 4: Rodar e passar** — os testes do passo 1 + `cargo test -p vectorcraft-ui-egui` (só as duas falhas antigas).
- [ ] **Step 5: Registrar no fork log** — seção `## PDF with missing fonts as curves (2026-12-09)`: o modo `outlinesMissing` e a regra (ausente **e** embutida), `outlinedFonts`, a preferência e seus valores, `file.reopenAsCurves` e quando recusa, a escolha na janela de fontes ausentes e o campo Text da Importar PDF, `.ai` pela cópia de edição sem curvas, e que FONT.2 (fontes gratuitas parecidas) vem depois.
- [ ] **Step 6: CI e commit** — `git commit -m "FONT.1: the Missing Fonts dialog offers to reopen a PDF with its missing fonts as curves; Import PDF gets a Text option"`
- [ ] **Step 7:** avisar o Lucas que há build novo para instalar (instalação em `docs/windows-cdr-fork.md`, "Separate per-user installation").
