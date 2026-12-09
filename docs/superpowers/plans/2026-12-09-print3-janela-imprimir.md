# PRINT.3 — Janela Imprimir com as abas do Corel: plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trocar a janela Imprimir de hoje (lista de seções à esquerda) pela do Corel: abas Geral, Cor, Composto, Layout, Pré-impressão e Problemas, com a aba Geral como no desenho do spec, o resumo acima dos botões e os botões ?, Visualizar impressão, ↗, Imprimir, Cancelar e Aplicar.

**Architecture:** O diálogo continua sendo o tipo `print` (mesmos campos, mesma automação). Muda o corpo: `SECTIONS` vira `TABS`, cada aba reaproveita as funções de seção que já existem (`general`, `output`, `graphics`, `color`, `advanced`, `marks_and_bleeds`, `summary`), redistribuídas pelo assunto. O resumo vem de `print_summary::line` (PRINT.2) e o botão Visualizar impressão abre o `printPreview` (PRINT.2).

**Tech Stack:** Rust, egui (`crates/ui-egui`).

**Spec:** `docs/superpowers/specs/2026-12-07-impressao-estilo-corel-design.md` (Parte 3; "Teclado e leitor de tela"; "Restrições do projeto"). Depende da PRINT.2 (`print_summary::line`, `print_preview::open_from_print`, e `lastPrinter`).

## Global Constraints

- As mesmas da PRINT.2 (UI fina, `Tokens`, `tl!` + pt-BR, nada de arte do Corel, sem pânico, wasm, `cargo xtask ci` com `CARGO_BUILD_JOBS=4`, Tab/foco/AccessKit, `docs/windows-cdr-fork.md`, não mexer nos documentos de paridade), com commits começando com `PRINT.3:`.
- A automação não quebra: os campos do diálogo continuam com os mesmos nomes e significados. `__section` passa a aceitar os nomes das abas; os nomes antigos (`General`, `Marks and Bleed`, `Output`, `Graphics`, `Color Management`, `Advanced`, `Summary`) continuam aceitos e levam à aba onde aquele conteúdo foi parar.
- O diálogo antigo não fica como alternativa; os testes dele são reescritos para as abas (`dialogs/tests_print*.rs`).
- Rótulos pt-BR das abas: Geral, Cor, Composto, Layout, Pré-impressão, e Problemas com a contagem ("⚠ 2 problemas" / "Sem problemas").

## Review Focus

1. Um script da porta 18979 que faz `ui.dialog.set {"__section": "Marks and Bleed"}` e depois mexe em `marks.cropMarks`: continua funcionando (vai para Pré-impressão) — teste na Tarefa 1.
2. Aplicar duas vezes seguidas e depois Cancelar: o documento fica com o que foi aplicado, a janela não fecha no Aplicar — Tarefa 4.
3. A impressora lembrada não existe mais e o usuário abre direto a aba Geral: Destino mostra a padrão, sem erro — Tarefa 2.
4. Imposição ligada: Posição e Escala desabilitadas com a dica, e o resumo mostra folhas × cópias — Tarefa 3.
5. O editor de predefinição (Arquivo › Predefinições de impressão) usa as mesmas abas, sem Destino, e salva igual a hoje — Tarefa 4.

---

### Task 1: As seis abas no lugar das seções

**Files:** `crates/ui-egui/src/dialogs/print.rs` (`TABS`, `body`, `current_section` → `current_tab`, mapa de nomes antigos), `crates/ui-egui/src/dialogs/tests_print.rs`, `tests_print_advanced.rs`, `tests_print_presets.rs`.

**Interfaces — Produces:** `pub(super) const TABS: [&str; 6] = ["General", "Color", "Composite", "Layout", "Prepress", "Issues"];` e `pub(super) fn tab_of(section: &str) -> &'static str` (nomes antigos → aba). Conteúdo por aba: Geral (Tarefa 2); Cor = Color Management de hoje; Composto = Output + Graphics de hoje + os campos de saída e imagem do Advanced; Layout (Tarefa 3) = o que hoje está no General sobre papel, posição, escala e lado a lado + imposição; Pré-impressão = Marks and Bleed + os campos de página do Advanced; Problemas = Summary de hoje (Tarefa 4 completa). A divisão campo a campo do Advanced é decisão do implementador, registrada no relatório, pelo assunto de cada campo.

**Decisões:** abas no alto, navegáveis pelas setas quando focadas (←/→), Tab entra no conteúdo; a aba ativa tem nome acessível "Aba Layout, 4 de 6, selecionada".

- [ ] **Testes:** `every_tab_draws` (reescrita de `print_opens_the_dialog_and_every_section_draws`); `arrow_keys_move_between_tabs`; `old_section_names_still_select_their_tab` (`Marks and Bleed` → `Prepress`, `Advanced` → `Composite`, `Summary` → `Issues`); os demais testes atuais passando com os nomes novos.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.3: the Print dialog uses Corel-style tabs (General, Color, Composite, Layout, Prepress, Issues)`.

---

### Task 2: A aba Geral

**Files:** `print.rs` (+ `print/general_tab.rs` se `print.rs` passar de ~1000 linhas), `tests_print.rs`.

**Decisões (do spec, com o que o motor tem hoje):**
- **Destino:** Impressora (lista de hoje, com "PDF File" e a padrão), botão de engrenagem desenhado em código (o Setup… de hoje, só quando `print.printers.setup`), Orientação (`orientation`; "Padrão da impressora (Retrato)" quando `autoRotate`), Imprimir em arquivo (`toFile`). **Status, Local e Comentário não aparecem**: `print.printers` não os devolve e o spec manda não ampliar o motor agora (anotar no fork log).
- **Intervalo de impressão:** Documento atual (`artboards: all`), Página atual (`artboards: range` com a prancheta ativa), Páginas (`range`, campo de texto).
- **Cópias:** Número de cópias, o desenho de folhas agrupadas em código (1 1 2 2 3 3 ou 1 2 3 1 2 3, muda com Agrupar), Agrupar e, logo abaixo, Ordem inversa.
- **Estilo de impressão:** a predefinição de hoje ("Personalizado (não salvo)" quando difere) + "Salvar como…" (o Save Preset… de hoje).
- "Imprimir como bitmap": não aparece (o motor não tem o ajuste); anotar no fork log.

- [ ] **Testes:** `general_shows_destination_range_copies_and_style`; `current_page_prints_the_active_artboard`; `collate_changes_the_drawing_and_the_order`; `orientation_says_printer_default_with_auto_rotate`.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.3: the General tab (Destination, Print range, Copies, Print style)`.

---

### Task 3: A aba Layout com a Imposição

**Files:** `print.rs` (+ `print/layout_tab.rs`), `tests_print.rs`.

**Decisões:** papel (tamanho, largura, altura), orientação, girar automaticamente, transverso, camadas a imprimir, ignorar pranchetas, pular pranchetas vazias, posição, escala, lado a lado, e o grupo **Imposição**: colunas, linhas, espaço H/V em mm (mesmos limites da PRINT.2), o modo das páginas (Uma folha por página / Escolher por casa / Em sequência), o botão "Editar na Visualizar impressão…" (abre o `printPreview` com a ferramenta Imposição) e a frase "É a mesma configuração da Visualizar impressão". A página de cada casa só se escolhe na Visualizar impressão. Com a imposição ligada, Posição e Escala ficam desabilitadas com a dica "Com a imposição, cada casa tem o tamanho da prancheta".

- [ ] **Testes:** `layout_sets_the_same_imposition_fields_as_the_preview`; `edit_in_print_preview_opens_it_on_the_imposition_tool`; `imposition_disables_position_and_scale_with_a_hint`.
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.3: the Layout tab with paper, placement and Imposition`.

---

### Task 4: Problemas, resumo e os botões

**Files:** `print.rs`, `print_presets.rs` (editor de predefinição com as mesmas abas, nome no lugar do Estilo, sem Destino), `tests_print.rs`, `tests_print_presets.rs`.

**Decisões:**
- **Aba Problemas:** cada item diz Erro ou Aviso (texto, não só cor) e, quando dá, traz o conserto: "Ir para a casa 6" (abre a Visualizar impressão com a casa selecionada, `__selected: [5]`) e "Usar o máximo que cabe" (aplica `print.imposition.most`). O rótulo da aba mostra a contagem.
- **Resumo** (`print_summary::line`) logo acima dos botões, em cor de alerta quando há problema.
- **Botões:** ? (ajuda de impressão; desabilitado — o app não tem página de ajuda de impressão), Visualizar impressão (abre a janela grande), ↗ (mostra/esconde a miniatura da folha ao lado do diálogo; a miniatura de hoje vira esse painel), Imprimir (grava e imprime; "Imprimir mesmo assim (1 problema)" ou desabilitado "Não cabe na folha", como na Visualizar impressão), Cancelar (fecha sem guardar), Aplicar (grava no documento com `print.setup` e **não fecha**; substitui o Done de hoje).

- [ ] **Testes:** `issues_tab_counts_and_offers_fixes` (casa com página 9 → "Ir para a casa N" abre o preview com ela selecionada; grade que não cabe → "Usar o máximo que cabe" aplica 2 × 5); `apply_saves_without_closing_and_cancel_discards_the_rest`; `the_summary_sits_above_the_buttons_and_turns_alert`; `the_thumbnail_toggle_shows_and_hides_the_sheet`; `the_preset_editor_has_the_tabs_without_destination`; `the_control_channel_still_fills_and_confirms_the_dialog` (o teste atual, com os nomes novos).
- [ ] Rodar e ver falhar → implementar → passar → CI → commit `PRINT.3: Issues tab with fixes, the summary above the buttons, and Apply that keeps the dialog open`.

---

### Task 5: Registro e entrega

- [ ] Seção `## Print dialog with tabs (2026-12-09)` em `docs/windows-cdr-fork.md`: as abas e o que foi para cada uma (inclusive a divisão do Advanced), os nomes antigos de `__section` aceitos, Aplicar no lugar de Done, o que não aparece e por quê (Status/Local/Comentário, Imprimir como bitmap, ajuda ?).
- [ ] CI → commit `PRINT.3: fork log for the tabbed Print dialog` → avisar o Lucas que há build novo para instalar.
