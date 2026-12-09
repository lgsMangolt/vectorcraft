# PRINT.2 — Visualizar impressão (janela grande, imposição e posição/tamanho): plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Uma janela Visualizar impressão grande sobre o app, no jeito do Print Preview do Corel, onde o Lucas monta a imposição (grade, espaço, página por casa), ajusta posição e tamanho sem imposição e imprime vendo exatamente as folhas que vão sair.

**Architecture:** Um tipo de diálogo novo, `printPreview`, desenhado pelo `DialogSpec.window` (janela própria, quase do tamanho do app). Ele recebe os campos do diálogo Imprimir, mexe neles e os devolve; tudo que desenha vem de `print.preview` (as `cells` de cada folha) e de `print.imposition.most` — a tela não calcula a grade. A impressora usada por último passa a ser lembrada nas preferências.

**Tech Stack:** Rust, egui (`crates/ui-egui`), motor `crates/engine` / `crates/pdf` (PRINT.1 já pronto).

**Spec:** `docs/superpowers/specs/2026-12-07-impressao-estilo-corel-design.md` (Parte 1 "Na Visualizar impressão", "Teclado e leitor de tela", "Pela automação"; Parte 2; "Comum à janela de preview"). Maquete: `docs/superpowers/specs/2026-12-07-impressao-maquete.html` (onde divergirem, vale o texto do spec).

## Global Constraints

- UI fina: lê o motor e age por `app.run`; nada de calcular grade, cabimento ou página na tela (vem de `print.preview` e `print.imposition.most`).
- Cores de `theme::Tokens`; textos por `tl!` (chave em inglês) com pt-BR em `crates/ui-egui/src/i18n/pt-br.tsv`, usando os nomes do spec: Visualizar impressão, Imposição, Orientação, folha, casa, página, Uma folha por página / Escolher por casa / Em sequência, Máximo que cabe.
- Nada de ícone, arte ou emoji do Corel: ferramentas e tesouras desenhadas em código ou do conjunto do app.
- Limites na tela iguais aos do motor: colunas e linhas 1–50, espaço 0–50 mm, inteiros; 1 × 1 desliga a imposição.
- Todo controle novo alcançável por Tab com foco visível e nome acessível (AccessKit); avisos de problema anunciados.
- Sem pânico; o wasm continua compilando; `cargo xtask ci` antes de cada commit (use `CARGO_BUILD_JOBS=4`; duas falhas antigas conhecidas: `vectorcraft-cli fileio::help_lists_readable_formats` e, até o ícone novo entrar, `brand::tests::the_icon_decodes_to_a_128_px_tile`).
- A automação não quebra: campos do diálogo Imprimir com os mesmos nomes; `ui.dialog.set` alcança os campos novos (`imposition.columns` etc.) também no `printPreview`.
- Commits começam com `PRINT.2:` e terminam com `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; registro em `docs/windows-cdr-fork.md`; não mexer em `target-app-parity.md`, `gaps.md`, `roadmap.md`, `ROADMAP.md`.

## Review Focus

1. Abrir a Visualizar impressão num documento com 200 pranchetas e grade 20 × 25: a tela continua respondendo (texturas por prancheta, não por casa; folhas fora da aba atual não desenhadas) — teste de quantas texturas são criadas na Tarefa 2.
2. Trocar colunas para um valor que não cabe e depois apertar Imprimir: botão desabilitado com "Não cabe na folha", nada é enviado — Tarefa 3.
3. Ctrl+Z depois de várias mudanças de grade e de páginas volta uma de cada vez, e não desfaz o documento — Tarefa 4.
4. Digitar "0", "-3", "abc" ou "999" em Colunas: o campo fica no limite (1–50) e a tela não pisca entre valores — Tarefa 3.
5. A impressora lembrada sumiu do sistema: o diálogo abre na padrão, sem erro — Tarefa 1.

---

### Task 1: Lembrar a impressora e abrir a Visualizar impressão pelo menu

**Files:** `crates/engine/src/prefs.rs`, `crates/engine/src/cmd/prefscmds.rs` (preferência `lastPrinter`, texto, sem seção visível nas Preferências), `crates/ui-egui/src/dialogs/print.rs` (`open`, `confirm`), `crates/ui-egui/src/menus/tree.rs` (Arquivo › "Print Preview…" logo abaixo de "Print…", comando `ui.printPreview`), registro do comando onde os outros `ui.*Dialog` são registrados; testes em `crates/ui-egui/src/dialogs/tests_print.rs`.

**Interfaces — Produces:** `Prefs.last_printer: String` (vazio = nenhuma); o diálogo Imprimir abre em `last_printer` quando está na lista de `print.printers`, senão na padrão; imprimir numa impressora grava `lastPrinter` (PDF File não grava). Comando `ui.printPreview` (sem parâmetros) abre o `printPreview` com os ajustes salvos no documento (Tarefa 2 define o diálogo; esta tarefa só registra o comando e o item de menu, que até lá abre o diálogo Imprimir).

- [ ] **Testes:** `the_dialog_opens_on_the_printer_used_last` (imprime em "Office", reabre → `printer == "Office"`); `a_printer_that_is_gone_falls_back_to_the_default` (`lastPrinter: "Gone"` → "Proofer"); `printing_to_a_pdf_file_does_not_change_the_remembered_printer`.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.2: the Print dialog opens on the printer used last; File › Print Preview…`.

---

### Task 2: A janela `printPreview` — barra, ferramentas, folha com a arte, rodapé e resumo

**Files:**
- Create: `crates/ui-egui/src/dialogs/print_preview.rs` (diálogo: `KIND = "printPreview"`, `SPEC` com `window: Some(show)`, `open_from_print`, `open_from_menu`, `close`), `crates/ui-egui/src/dialogs/print_preview/sheet.rs` (desenho da folha e das casas), `crates/ui-egui/src/dialogs/print_summary.rs` (linha de resumo, usada também pela PRINT.3)
- Modify: `crates/ui-egui/src/dialogs.rs` (registro do tipo), `crates/ui-egui/src/dialogs/print.rs` (botão "Print Preview…" que chama `open_from_print`)
- Test: `crates/ui-egui/src/dialogs/tests_print_preview.rs`

**Interfaces — Produces:**
- Campos do `printPreview`: os mesmos campos do Imprimir (copiados) + `__from` (`"print"` | `"menu"`), `__tool` (`select` | `impose` | `marks` | `zoom`; padrão `impose` com imposição ligada, senão `select`), `__zoom` (`page` | `width` | `50` | `100` | `200`), `__sheet` (índice da folha), `__selected` (lista de índices de casa), `__undo` (pilha de valores anteriores de `imposition`, no máximo 100).
- `print_summary::line(preview: &Value, printer: &str, copies: u32) -> (String, bool)` → texto e se há problema. Formato (pt-BR via `tl!`): "✓ 3 folhas A4 · Canon C7260 · 10 por folha, uma folha para cada página · marcas de corte: sim"; `custom`: "pág.1 ×8, pág.2 ×2"; `sequence`: "páginas 1–12 em sequência"; sem imposição: "1 por folha". Total de folhas = folhas × cópias. O "✓" vira o ícone de alerta (desenhado em código) quando há problema.
- Fechar/Esc: com `__from == "print"` volta ao diálogo Imprimir com os campos mexidos; com `"menu"` grava no documento (como Aplicar: `print.setup`) e fecha.
- Imprimir (barra de cima e rodapé): grava e imprime, como o Print do diálogo Imprimir (reusar a função de confirmação dele).

**O que desenhar (decisões já tomadas):** janela com margem de 24 px do app; barra de cima com Estilo de impressão (lista de predefinições + "Salvar estilo"), Opções… (volta ao Imprimir), Imprimir, Zoom (lista + roda do mouse) e Fechar (Esc); coluna de ferramentas à esquerda com S, I, C, Z (letra no botão e na dica; ícones em código); a folha branca centrada com a área imprimível tracejada; **a arte de verdade em cada casa**, com uma textura por prancheta reaproveitada entre casas (não por casa); com a ferramenta Imposição, o número da página grande por cima (contorno branco) e "Casa N" num canto; casa com `missing` = borda e ícone de erro + "página não existe"; marcas de corte como o motor manda (`sheets[].marks`); rodapé com abas "Folha 1, Folha 2…" (PgUp/PgDn), "A4 Retrato" e "Impressora: X"; resumo logo acima do rodapé, ao lado do Imprimir.

- [ ] **Testes:** `preview_opens_large_from_the_print_dialog_and_esc_returns_the_fields` (abre, muda `imposition.columns`, Esc → diálogo Imprimir com o valor); `from_the_menu_close_saves_to_the_document`; `each_slot_shows_its_page_and_missing_ones_say_so` (custom com página 9 numa casa → o rótulo acessível "Casa 2, página 9, erro: página não existe"); `art_textures_are_one_per_artboard_not_per_slot` (2 × 5 da página 1 → 1 textura de arte); `sheet_tabs_and_page_keys_switch_sheets`; `the_summary_line_counts_sheets_times_copies` (3 páginas, perPage, 2 cópias → "6 folhas"); `ui_dialog_set_reaches_the_preview_fields`.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.2: Print Preview opens as a large window with each slot's art, sheet tabs and the summary line`.

---

### Task 3: A barra da Imposição — Grade, Páginas, "não cabe" e o botão Imprimir

**Files:** `crates/ui-egui/src/dialogs/print_preview.rs` (+ `print_preview/impose_bar.rs`), `tests_print_preview.rs`.

**Interfaces — Consumes:** `print.imposition.most {settings}` → `{columns, rows, orientation}`; o erro de não caber do `print.preview` contém "at most C × R fit". **Produces:** `impose_bar::show(app, ui, d)`.

**Decisões:** duas linhas. **Grade:** Colunas, Linhas (1–50), Espaço H e Espaço V em mm (0–50, inteiros, gravados em pt no campo `imposition.gapX/gapY`), botão "Máximo que cabe (2 × 5)" com o número no próprio botão. **Páginas:** seletor de três botões (Uma folha por página / Escolher por casa / Em sequência) com a dica do modo ("Cada folha sai toda com uma página: 3 folhas"; em sequência, quantas casas ficam vazias na última folha). Cada mudança empilha o `imposition` anterior em `__undo` e há o botão Desfazer. **Não cabe:** faixa vermelha acima da folha (nunca por cima das casas): "A grade 3 × 6 não cabe: nesta folha cabem no máximo 2 × 5" com "Usar 2 × 5" e "Desfazer"; as casas não são desenhadas fora da folha. **Botão Imprimir:** normal; "Imprimir mesmo assim (1 problema)" em cor de alerta com casa `missing`; desabilitado com "Não cabe na folha" quando não cabe. 1 × 1 desliga (`imposition` removido dos campos).

- [ ] **Testes:** `grid_fields_clamp_and_update_the_sheet`; `most_that_fits_shows_its_size_and_applies_it`; `a_grid_that_does_not_fit_shows_the_band_and_blocks_print` (nenhum job enviado); `a_missing_page_makes_print_say_print_anyway`; `one_by_one_turns_imposition_off`; `the_sequence_hint_counts_empty_slots`.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.2: the Imposition bar sets the grid, gaps and fill, shows what fits and guards Print`.

---

### Task 4: Escolher a página de cada casa, teclado e desfazer

**Files:** `print_preview.rs` (+ `print_preview/slots.rs`), `tests_print_preview.rs`.

**Decisões (do spec):** só no modo Escolher por casa. Clique escolhe uma; Shift+clique o retângulo desde a última; Ctrl+clique soma/tira; arrastar no fundo desenha uma caixa; cabeçalhos C1… e L1… pegam coluna/linha. Botões das páginas que existem ("1 · Ana", "2 · Bruno"… com o nome da prancheta) aplicam a página às selecionadas; "Selecionar todas". Teclado: setas andam (Shift estende), 1–9 põe a página (número acima das páginas do documento é recusado com aviso no status e anunciado), Ctrl+A seleciona todas, Ctrl+Z desfaz a última mudança da imposição (só a pilha `__undo`, nunca o documento), PgUp/PgDn trocam de folha, Ctrl+P imprime, Esc fecha. A página por casa grava em `imposition.pages` (preenchendo com 1 até a casa mexida).

- [ ] **Testes:** `click_shift_ctrl_and_box_select_slots`; `column_and_row_headers_select_a_whole_line`; `number_keys_put_that_page_and_refuse_one_that_does_not_exist`; `ctrl_z_undoes_imposition_changes_one_at_a_time_and_not_the_document`; `everything_works_from_the_keyboard` (Tab chega às casas, setas + 2 + Ctrl+P imprime a folha com a casa trocada).
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.2: pick each slot's page by mouse or keyboard, with undo`.

---

### Task 5: Posição e tamanho sem imposição (Parte 2 do spec)

**Files:** `print_preview.rs` (+ `print_preview/place_bar.rs`), `crates/ui-egui/src/dialogs/print.rs` (reusar/mover `move_placement`), `tests_print_preview.rs`.

**Decisões:** ferramenta Seleção, só com a imposição desligada e sem lado a lado (com lado a lado: nada arrasta, barra desabilitada com dica). Arrastar move (`placement.x/y`, origem no canto superior esquerdo depois de mexer); alças dos cantos mudam o tamanho mantendo a proporção (Shift: livre); alças dos lados só largura ou só altura (`scaling: custom`, `scale.width/height`). Barra: X, Y, Largura, Altura em mm, cadeado de proporção, Escala em %, Posição (Como no documento / Centralizar na página = `placement.origin: center` / Ajustar à página = `scaling: fit`). Alças de 8 px; zoom de 10% a 800%.

- [ ] **Testes:** `dragging_the_art_moves_x_and_y`; `a_corner_handle_keeps_the_proportion_and_shift_frees_it`; `the_property_bar_edits_the_same_fields`; `tiling_disables_dragging_with_a_hint`; `close_returns_these_values_to_the_print_dialog`.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.2: move and resize the art in Print Preview without imposition`.

---

### Task 6: Registro e entrega

- [ ] Seção `## Print Preview (2026-12-09)` em `docs/windows-cdr-fork.md`: a janela, as ferramentas e atalhos, a barra da Imposição, a escolha por casa, a Parte 2, a impressora lembrada, o resumo e o comando `ui.printPreview`.
- [ ] Remover o aviso provisório "a miniatura mostra só a casa 1" do diálogo Imprimir se a miniatura passar a desenhar todas as casas pelo `print_preview::sheet` (reuso); senão deixar como está e anotar para a PRINT.3.
- [ ] CI → commit `PRINT.2: fork log for Print Preview` → avisar o Lucas que há build novo para instalar.
