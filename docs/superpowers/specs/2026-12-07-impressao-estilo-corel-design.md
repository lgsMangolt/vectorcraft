# Impressão no estilo do CorelDRAW: imposição, Visualizar impressão e diálogo Imprimir

Data: 2026-12-07. Fork: `lgsMangolt/vectorcraft`, branch `codex/cdr-import`.

## Intenção

O Lucas imprime trabalhos de clientes todos os dias (cartões, etiquetas, peças
pequenas) numa Canon de rede, e está acostumado com a impressão do CorelDRAW.
Ele quer imprimir pelo Fork do mesmo jeito, para trocar o Corel pelo Fork nesses
trabalhos sem reaprender onde fica cada coisa.

O que ele mais usa no Print Preview do Corel, nas palavras dele: "colocar onde
vai o corte, colocar quantos vão na folha, colocar qual a página que vai naquela
folha". Também usa o preview para ajustar posição e tamanho. Na montagem, cada
posição da folha mostra um número, que é a página do documento que sai ali: com
todas em "1" saem várias cópias da página 1; trocando uma posição para "2", só
aquela posição sai com a página 2.

O uso mais comum dele (resposta de 2026-12-08) é **uma folha por página**: um
documento com 3 cartões sai em 3 folhas, a folha 1 toda com o cartão 1, a folha
2 toda com o cartão 2, e assim por diante. Misturar páginas na mesma folha
existe, mas é o caso menos comum.

Sucesso: abrir um cartão, ir à Visualizar impressão, pôr 2 × 5 na folha,
conferir as marcas de corte e o resumo ao lado do Imprimir, e imprimir; as
folhas que saem são as que a tela mostrou.

**Maquete aprovada como referência visual:**
`docs/superpowers/specs/2026-12-07-impressao-maquete.html` (abre no navegador,
é clicável). Ela passou por uma crítica de UX (23/40 na primeira versão) e esta
é a versão corrigida com os 3 problemas principais. Onde o texto e a maquete
divergirem, vale o texto.

**Nomes:** a tela usa os nomes do Corel em português (escolha do Lucas):
**Visualizar impressão** (não "Print Preview"), **Imposição** (a ferramenta e o
ajuste; "montagem" neste texto é o mesmo assunto), **Orientação**. Termos fixos
na tela: *folha* = a folha de papel, *casa* = cada posição da grade, *página* =
página (prancheta) do documento.

## Partes e ordem

O trabalho tem três partes, feitas nesta ordem. Cada uma pode ir para o Lucas
usar antes da próxima.

1. **Montagem** (motor + Visualizar impressão grande): várias peças por folha, número
   da página em cada posição, espaçamento e marcas de corte. É o que ele usa
   todo dia, e sem ela o Fork não substitui o Corel.
2. **Ajustar posição e tamanho** na Visualizar impressão (quando não há montagem).
3. **Janela Imprimir** com as abas e a aba Geral do Corel.

## Objetivos

- A montagem existe no **motor de impressão** (escolha do Lucas, caminho 1):
  a impressora, o PDF, a Visualizar impressão e a automação pela porta 18979 usam o
  mesmo cálculo e saem iguais.
- Visualizar impressão em **janela grande sobre o app** (escolha do Lucas, opção A).
- Janela Imprimir com o layout do Corel, substituindo a atual.

## Fora do escopo

- Imposição de livretos e cadernos (dobras, "Perfect Binding", assinaturas
  frente e verso, girar peças de cabeça para baixo). Só a grade de peças numa
  folha.
- Montagem com peças de tamanhos diferentes na mesma folha: todas as posições
  têm o tamanho de uma prancheta (a primeira prancheta que a grade usa).
- A ferramenta do Corel de arrastar marcas para outra posição.
- "Imprimir como bitmap", a não ser que o motor já tenha um ajuste equivalente.
- O modo de tela cheia que troca a área de desenho (opção B, descartada).
- Manter o diálogo antigo como alternativa.

## O que não pode acontecer

- O preview mostrar uma coisa e sair outra: preview, impressora e PDF vêm do
  mesmo plano de impressão (`plan`/`preview` em `crates/pdf/src/print*`).
- Quebrar a automação de impressão do Lucas (porta 18979, `ui.dialog.set`,
  `print.setup`, `print.preview`, `file.print`, MCP, a pasta
  `automacao-impressao/jobs`). Os campos existentes ficam com os mesmos nomes e
  significados; a montagem é um campo novo, desligado por padrão, e sem ele tudo
  imprime como hoje.
- Uma peça invadir a vizinha (sangria por cima do cartão do lado).
- Copiar ícones ou arte do Corel: só o layout e os nomes das funções. Tesouras e
  demais ícones são desenhados em código ou vêm do conjunto do app.
- Pânico no código, entradas sem limite (linhas, colunas, posições, números de
  página vindos de arquivo ou de agente) e quebrar o wasm.

## Abordagens consideradas

**Onde fica a montagem.**
- **1. No motor de impressão (escolhida pelo Lucas).** Um ajuste novo da
  impressão, ao lado de escala, lado a lado e marcas. Um só cálculo para tudo.
- 2. Documento temporário montado pela tela na hora de imprimir. Mais rápido,
  mas preview, PDF e automação divergiriam, e escala e marcas brigariam com a
  montagem. Descartada.

**Visualizar impressão (o Print Preview do Corel).**
- **A. Janela grande sobre o app (escolhida pelo Lucas).** Desenhada pelo
  sistema de diálogos que já existe (`DialogSpec.window`); pouco risco, igual no
  desktop e na web.
- B. Tela cheia trocando a área de desenho: mais fiel ao Corel, mas mexe no
  canvas principal. Descartada pelo risco.
- C. Só aumentar a miniatura do diálogo: não dá o espaço de trabalho que ele
  usa. Descartada.

**Diálogo Imprimir.** Substituir o atual (escolhida, o Fork é para o Lucas) ou
manter os dois com uma preferência (dobra manutenção e testes).

## Parte 1: montagem

### O ajuste no motor

Um objeto novo nas configurações de impressão (`PrintSettings`), por exemplo
`imposition`, desligado por padrão:

- `columns`, `rows`: a grade (1–50 cada; a grade inteira até 500 posições).
- `gapX`, `gapY`: espaço entre colunas e entre linhas, em pt (padrão 0).
- `pages`: o número da página (1-based, a prancheta) de cada posição, lido da
  esquerda para a direita e de cima para baixo. Lista vazia ou curta: as
  posições sem número usam a página 1. Números acima de 9999 são recusados.
- `fill`, com três valores:
  - `perPage` (**padrão**, o uso mais comum do Lucas): uma folha para cada
    página do intervalo, com todas as posições daquela página. 3 páginas e
    2 × 5 dão 3 folhas de 10.
  - `custom`: uma folha só, cada posição com o seu número em `pages` (tudo em
    1 e uma posição trocada para 2, por exemplo).
  - `sequence`: 1, 2, 3… pelas posições; quando o documento tem mais páginas
    que posições, sai mais uma folha com as próximas, e a última folha deixa
    vazias as posições que sobram (a tela avisa quantas).
  Trocar de `fill` não apaga `pages`: voltar para `custom` traz os números de
  antes.
- Não há botão "Todas iguais" com pergunta (a maquete antiga tinha): no modo
  `custom` a tela seleciona várias casas e aplica uma página a todas de uma vez
  (ver "Na Visualizar impressão"). Decisão tirada da crítica da maquete.
- `cutMarks`: marcas de corte da grade (padrão ligado), independente de
  `marks.trim`.
- `margin` continua sendo a margem que a impressora não imprime. Com a montagem
  ligada, a área que a grade pode ocupar é o papel menos o **maior** entre
  `margin` e 5 mm, para as marcas de corte não serem cortadas pela margem física
  da Canon (decisão minha; o Lucas pode aumentar `margin` se ainda cortar).

Como a folha é montada:

- Cada posição tem o tamanho de corte (trim) da prancheta da página que leva.
  Se as pranchetas usadas tiverem tamanhos diferentes, a grade usa o tamanho da
  primeira e as outras entram centralizadas e recortadas na posição, com um
  aviso.
- A grade fica centralizada na área imprimível do papel. A orientação do papel
  segue a de hoje (`orientation`, `autoRotate` escolhendo a que cabe mais).
- "Caber" mede a grade inteira **com** o que fica fora dela: a sangria da borda
  de fora e, com `cutMarks` ou outras marcas ligadas, o afastamento mais o
  comprimento das marcas. Se não cabe na área permitida (acima), a impressão é
  recusada com um erro claro ("3 × 4 de 90 × 50 mm não cabe em A4: cabem no
  máximo 2 × 5"), como os outros ajustes inválidos já são recusados. "Máximo que
  cabe" usa a mesma conta.
- Sangria: nas bordas **entre** peças com espaço zero, cada peça é recortada no
  tamanho final, para não invadir a vizinha; com espaço, a sangria aparece até a
  metade do espaço (nunca além da sangria do documento). Na **borda de fora** da
  grade a sangria sempre aparece inteira, para o corte de fora não deixar filete
  branco. O recorte é por borda de cada peça (decisão minha).
- Marcas de corte da grade: um traço curto fora da grade, alinhado com cada
  linha de corte (as bordas de cada coluna e de cada linha; com espaço, as duas
  bordas do espaço), com o estilo das marcas do app (`marks.kind`, `marks.weight`,
  `marks.offset`). Com a montagem ligada, `marks.trim` (marca de corte por
  prancheta) não é desenhada: a de grade a substitui. Registro, barras de cor e
  informação da página continuam, posicionados em volta da borda de fora da
  grade (com a sangria); a informação da página traz o nome do documento e
  "folha n de N". Decisões minhas.
- Cópias: com montagem, `copies` é o número de cópias de cada folha montada
  (3 folhas por página × 2 cópias = 6 folhas).
- Com montagem ligada, `scaling` (escala, ajustar, lado a lado) e `placement`
  não se aplicam: a grade define o tamanho e o lugar. A tela deixa esses campos
  desabilitados com uma dica, e o motor avisa se vierem preenchidos.
- `artboards`/`range` continuam escolhendo quais páginas existem para a
  montagem; um número de posição fora delas vira um aviso e a posição sai vazia.

Onde mexer: o plano de impressão hoje tem uma prancheta por folha
(`PlannedSheet` com um `view`, um `place` e uma `window`). A folha precisa poder
levar várias peças (por exemplo uma lista de células, cada uma com sua
prancheta, posição e recorte). Todo lugar que consome o plano tem de desenhar
as células: o PDF de `print` (que é o que o desktop manda para a impressora
pela `craft-print`), o PostScript e o `preview`. O `preview` devolve as células de cada folha para a
tela desenhar.

### Na Visualizar impressão

Com a imposição a janela mostra a barra da Imposição em **duas linhas**,
separando os dois trabalhos (quantas cabem e qual página vai onde):

```
┌ Visualizar impressão ─ cartoes.vectorcraft ─────────────────────── [✕] ┐
│ Estilo: [Personalizado ▾] [Salvar estilo]  Zoom: [Página ▾] [Tela cheia]  [Fechar Esc] │
│ Grade    Colunas [2] Linhas [5] Espaço H [0] mm  Espaço V [0] mm  [Máximo que cabe (2 × 5)] │
│ Páginas  [Uma folha por página|Escolher por casa|Em sequência]  … [Desfazer]          │
├────┬───────────────────────────────────────────────────────────────────┤
│ S  │            C1         C2                                          │
│ I  │       ┌──────────┬──────────┐                                     │
│ C  │   L1  │ arte  1  │ arte  1  │  número grande sobre a arte real     │
│ Z  │   L2  │ Casa 3   │ Casa 4   │  (C1/L1 só no modo Escolher por casa)│
│    │       └──────────┴──────────┘                                     │
├────┴───────────────────────────────────────────────────────────────────┤
│ ✓ 3 folhas A4 · Epson L3250 · 10 por folha, uma folha para cada página · marcas de corte: sim │
│ ‹ [Folha 1] Folha 2  Folha 3 ›   A4 Retrato   Impressora: Epson L3250   [Imprimir] │
└────────────────────────────────────────────────────────────────────────┘
```

- **Ferramentas à esquerda**, com letra de atalho mostrada no botão e na dica:
  Seleção (**S**), **Imposição** (**I**), Marcas de corte (**C**) e Zoom (**Z**).
- **A arte de verdade aparece em cada casa.** Com a ferramenta Imposição, o
  número da página fica grande **por cima** da arte (com contorno branco para
  ler sobre qualquer cor), e cada casa mostra "Casa N" num canto. Com Seleção
  a folha mostra só a impressão, sem números. Uma casa que pede página que não
  existe fica com borda e ícone de erro e o texto "página não existe" (não só
  a cor).
- **Linha Grade:** colunas, linhas e espaço atualizam a folha na hora. Valores
  inteiros e com limite (1–50, espaço 0–50 mm). "Máximo que cabe" mostra no
  próprio botão quanto cabe.
- **Linha Páginas:** os três modos de `fill` num seletor de três botões.
  - Uma folha por página: dica "Cada folha sai toda com uma página: 3 folhas".
  - Em sequência: avisa quantas casas ficam vazias na última folha.
  - Escolher por casa: aparecem os botões das páginas do documento ("1 · Ana",
    "2 · Bruno"…, só as que existem) que aplicam a página às casas
    selecionadas, e "Selecionar todas".
- **Selecionar casas (modo Escolher por casa):** clique escolhe uma;
  Shift+clique escolhe o retângulo desde a última; Ctrl+clique soma ou tira;
  arrastar no fundo desenha uma caixa; clicar no cabeçalho **C1…** ou **L1…**
  pega a coluna ou a linha inteira.
- **Teclado:** as setas andam entre casas (Shift+setas estendem a seleção);
  as teclas **1–9** põem aquela página nas casas selecionadas (número acima das
  páginas do documento é recusado com aviso); **Ctrl+A** seleciona todas;
  **Ctrl+Z** desfaz qualquer mudança da imposição (grade, espaço, modo,
  páginas); **PgUp/PgDn** trocam de folha; **Ctrl+P** imprime; **Esc** fecha.
- **Não cabe:** uma faixa vermelha acima da folha (nunca por cima das casas)
  diz "A grade 3 × 6 não cabe: nesta folha cabem no máximo 2 × 5" com os botões
  "Usar 2 × 5" e "Desfazer". As casas não saem para fora da folha no desenho.
- **Conferir antes de imprimir:** uma linha de resumo fica logo acima do
  rodapé, ao lado do Imprimir, nesta tela e no diálogo Imprimir: número total
  de folhas (folhas × cópias), papel, impressora, o que vai em cada folha
  (`perPage`: "10 por folha, uma folha para cada página"; `custom`: "pág.1 ×8,
  pág.2 ×2"; `sequence`: "páginas 1–12 em sequência") e se há marcas de corte.
- **O botão Imprimir muda com os problemas:** normal quando está tudo certo;
  "Imprimir mesmo assim (1 problema)" em cor de alerta quando há casa com
  página que não existe (ela sai vazia); desabilitado com "Não cabe na folha"
  quando a grade não cabe (o motor recusaria).
- O rodapé troca de folha pelas abas "Folha 1, Folha 2…" e mostra a impressora.
- Colunas e linhas em 1 × 1 desligam a imposição.
- Tudo o que é desenhado vem de `print.preview`: a tela não calcula a grade.

### Teclado e leitor de tela

Decidido agora, para o egui já nascer assim: todo controle novo alcançável pelo
Tab com foco visível; abas do diálogo navegáveis pelas setas; ferramentas,
casas e botões só com ícone ("?", miniatura ↗) com nome acessível (AccessKit),
por exemplo "Casa 6, página 4, erro: página não existe, selecionada"; avisos
de problema anunciados quando aparecem.

### Pela automação

O mesmo objeto `imposition` em `print.setup`, `print.preview` e `file.print`,
documentado na descrição dos comandos, com testes. `ui.dialog.set` aceita os
campos (`imposition.columns` etc.) no diálogo Imprimir e no preview. Sem
`fill`, vale `perPage` (o padrão da tela); a montagem continua desligada quando
`imposition` não vem, e tudo imprime como hoje.

## Parte 2: posição e tamanho na Visualizar impressão

Quando a montagem está desligada:

- Ferramenta Seleção: arrastar a arte move a posição; alças dos cantos mudam o
  tamanho mantendo a proporção (Shift: livre); alças dos lados mudam só largura
  ou só altura.
- Barra de propriedades: X, Y, Largura, Altura com cadeado de proporção, Escala
  em % e Posição (Como no documento, Centralizar na página, Ajustar à página).
- Usa os campos que já existem: `placement.x`/`y` (origem no canto superior
  esquerdo depois de mexer na mão), `scaling: custom` com `scale.width`/
  `height`, `placement.origin: center` para centralizar, `scaling: fit` para
  ajustar.
- Com lado a lado ligado, nada arrasta e a barra fica desabilitada com uma dica.

Comum à janela de preview (partes 1 e 2):

```
┌ Visualizar impressão ─ documento.vectorcraft ──────────────────────────┐
│ Estilo: [Personalizado ▾] [Opções…] [Imprimir]  Zoom: [Página ▾] [Fechar]   │
│ X:[ 10 mm] Y:[ 20 mm]  L:[150 mm] A:[ 90 mm] [🔒]  Escala:[100 %]  [Posição ▾]│
├───┬──────────────────────────────────────────────────────────────────────┤
│ ↖ │                  ┌───────────────────────┐                          │
│ ▦ │                  │      ┌──────────■     │  folha branca com a      │
│ 🔍 │                  │      │  arte    │     │  área imprimível          │
│   │                  │      ■──────────■     │  tracejada                │
│   │                  └───────────────────────┘                          │
├───┴──────────────────────────────────────────────────────────────────────┤
│ ◀ Folha 1 de 3 ▶      Prancheta 1 · Carta · Retrato                      │
└──────────────────────────────────────────────────────────────────────────┘
```

- Abre pelo botão Visualizar impressão do diálogo Imprimir e por Arquivo ›
  Visualizar impressão… (com os ajustes salvos no documento). Ocupa quase todo
  o app. Ícones desenhados em código (nada de emoji como 🖨 na tela final).
- Barra de cima: Estilo de impressão, Opções… (volta ao diálogo Imprimir),
  Imprimir (guarda os ajustes e imprime), Zoom (Página inteira, Largura, 50%,
  100%, 200%; roda do mouse também) e Fechar.
- Fechar ou Esc volta ao diálogo Imprimir com os ajustes feitos; aberto pelo
  menu, Fechar guarda os ajustes no documento (como Aplicar).
- **Impressora:** o app passa a lembrar a última impressora usada (nas
  preferências do app, não no documento). O diálogo Imprimir abre nela, e não na
  padrão do sistema; se ela sumiu, volta para a padrão. A Visualizar impressão mostra
  "Impressora: Canon C7260" no rodapé, como o Corel, e o Imprimir dele usa essa
  impressora. Assim um trabalho não vai para outra impressora por engano
  (decisão minha).

## Parte 3: janela Imprimir

```
┌ Imprimir ──────────────────────────────────────────────────────────┐
│ [Geral] [Cor] [Composto] [Layout] [Pré-impressão] [⚠ 1 Problema]   │
│ ┌ Destino ──────────────────────────────────────────────────────┐ │
│ │ Impressora:  [Canon C7260              ▾] (⚙)                 │ │
│ │ Orientação:  [Padrão da impressora (Retrato) ▾]               │ │
│ │ Status:      Pronta                                           │ │
│ │ Local:       IP_192.168.15.2         [ ] Imprimir em arquivo  │ │
│ │ Comentário:  …                                                │ │
│ └───────────────────────────────────────────────────────────────┘ │
│ ┌ Intervalo de impressão ──────┐ ┌ Cópias ───────────────────────┐ │
│ │ (•) Documento atual          │ │ Número de cópias: [ 1 ⇅]     │ │
│ │ ( ) Página atual             │ │ [desenho 1 1 2 2 3 3] [ ] Agrupar│
│ │ ( ) Páginas: [1-3, 5      ]  │ └───────────────────────────────┘ │
│ └──────────────────────────────┘                                    │
│ Estilo de impressão: [Personalizado (não salvo) ▾] [Salvar como…]   │
├─────────────────────────────────────────────────────────────────────┤
│ ✓ 3 folhas A4 · Canon C7260 · 10 por folha, uma folha para cada página│
├─────────────────────────────────────────────────────────────────────┤
│ [?] [Visualizar impressão] [↗]       [Imprimir] [Cancelar] [Aplicar]│
└─────────────────────────────────────────────────────────────────────┘
```

- **Abas**, na ordem do Corel, com o conteúdo das seções de hoje:
  - **Geral:** Destino, Intervalo de impressão, Cópias, Estilo de impressão.
  - **Cor:** Color Management de hoje.
  - **Composto:** Output e Graphics de hoje.
  - **Layout:** papel (tamanho, largura, altura), orientação, girar
    automaticamente, transverso, camadas a imprimir, ignorar pranchetas, pular
    pranchetas vazias, posição, escala, lado a lado, e a **Imposição**
    (colunas, linhas, espaço e o modo das páginas: Uma folha por página /
    Escolher por casa / Em sequência), com o botão "Editar na Visualizar
    impressão…" e a frase "É a mesma configuração da Visualizar impressão", para
    não parecer um segundo ajuste. A página de cada casa só se escolhe na
    Visualizar impressão. Com a imposição ligada, posição e escala ficam
    desabilitadas com a dica do porquê.
  - **Pré-impressão:** Marks and Bleed de hoje.
  - **Problemas:** o Summary de hoje. O rótulo mostra a contagem ("⚠ 2
    problemas") ou "Sem problemas". Cada item diz se é Erro ou Aviso e, quando
    dá, traz o conserto: "Ir para a casa 6" (abre a Visualizar impressão com a
    casa selecionada) ou "Usar o máximo que cabe".
  - Advanced de hoje é dividido entre Composto (saída e imagem) e
    Pré-impressão (página) pelo assunto de cada campo.
- **Destino:** lista de impressoras de hoje (com "PDF File" e a impressora
  padrão), botão de configurações da impressora (o Setup… de hoje, ícone de
  engrenagem), Orientação (`orientation`; "Padrão da impressora" quando
  `autoRotate` está ligado), Status, Local e Comentário de `print.printers`
  quando o sistema informa (vazio quando não), "Imprimir em arquivo"
  (`toFile`).
- **Intervalo de impressão:** Documento atual (`artboards: all`), Página atual
  (`artboards: range` com a prancheta ativa), Páginas (`range`). Documentos e
  Seleção do Corel não existem aqui e não aparecem.
- **Cópias:** número de cópias, o desenho de folhas agrupadas (feito em código,
  muda com Agrupar) e Agrupar; Ordem inversa logo abaixo.
- **Estilo de impressão:** a predefinição de impressão de hoje (com
  "Personalizado (não salvo)" quando difere); Salvar como… é o Save Preset….
- **Resumo antes de imprimir:** a mesma linha da Visualizar impressão (folhas,
  impressora, o que vai em cada folha, marcas), logo acima dos botões; fica em
  cor de alerta quando há problema.
- **Botões:** ? (ajuda de impressão, desabilitado se não houver), Visualizar impressão
  (abre a janela grande), ↗ (mostra ou esconde uma miniatura da folha ao lado
  do diálogo), Imprimir (guarda e imprime; muda para "Imprimir mesmo assim
  (1 problema)" ou fica desabilitado em "Não cabe na folha", como na
  Visualizar impressão), Cancelar (fecha sem guardar),
  Aplicar (guarda no documento e **não fecha**).
- O editor de predefinição usa as mesmas abas, com o nome no lugar do Estilo e
  sem Destino.

## Restrições do projeto

- `CLAUDE.md` do repo: tudo em Rust; UI fina (lê o motor, age por `app.run`);
  cores de `theme::Tokens`; textos por `tl!` com tradução em
  `crates/ui-egui/src/i18n/pt-br.tsv`; sem pânico; entradas não confiáveis com
  limites e cobertas pelos testes de fuzz de comandos
  (`engine/tests/command_sweep.rs`) quando entram parâmetros novos;
  `cargo xtask ci` antes de cada commit; um id de tarefa por commit (sugestão:
  `PRINT.1` montagem no motor, `PRINT.2` preview, `PRINT.3` diálogo).
- Testes de impressão atuais (`crates/pdf/src/tests/print*.rs`,
  `ui-egui/src/dialogs/tests_print*.rs`, `ui-egui/src/tests/print*.rs`): os do
  motor devem continuar passando sem mudança (montagem desligada = hoje); os do
  diálogo antigo serão reescritos para as abas novas.
- É coisa só do Fork: os commits não mexem nos documentos de paridade com o
  Illustrator do upstream (`target-app-parity.md`, `gaps.md`, `roadmap.md`,
  `ROADMAP.md`); a mudança é registrada em `docs/windows-cdr-fork.md`.
- Só existe um diálogo aberto por vez (`app.ui.dialog`): a Visualizar impressão pode
  ser um tipo de diálogo próprio que recebe os campos do Imprimir e os devolve.
- Avisar o usuário quando um build novo precisar ser instalado: o Fork
  instalado fica em `%LOCALAPPDATA%\Programs\VectorCraftFork\desktop-cdr\
  Fork-v2.exe` (`docs/windows-cdr-fork.md`).

## Decisões do construtor

- Nome e formato exatos do objeto de montagem e das células no plano, desde que
  sigam o que está acima e não mudem os campos existentes.
- Como a Visualizar impressão troca com o diálogo Imprimir e onde ficam os arquivos.
- Divisão campo a campo do Advanced entre Composto e Pré-impressão.
- Tamanhos de alças, zoom mínimo e máximo, margens da janela grande, desenho das
  tesouras e do número em cada posição.
- "Imprimir como bitmap": mostrar na aba Geral só se o motor já tiver o
  equivalente; senão, deixar de fora e anotar.
- Status, Local e Comentário: usar o que `print.printers` já devolve; não
  ampliar o motor para isso agora.
- Textos novos (chave em inglês no `tl!`) e traduções pt-BR, usando os nomes do
  Corel em português quando o app ainda não tiver um termo.

## Como saber que deu certo

- Montagem: um cartão 90 × 50 mm em A4 com 2 × 5 e espaço 0 sai com 10 cartões
  colados, marcas de corte em cada linha de corte e nenhuma sangria invadindo;
  com o padrão "Uma folha por página", um documento de 3 páginas sai em 3
  folhas, cada uma com 10 da mesma página; em "Escolher por casa", trocando uma
  posição para a página 2, só ela muda; "Em sequência" com 12 páginas e 10
  posições dá 2 folhas, a segunda com 2 peças. O mesmo pelo PDF,
  pela impressora e por `file.print` via porta 18979. Uma grade que não cabe é
  recusada com a mensagem de quantas cabem.
- Visualizar impressão: abre grande; mostra a arte com o número por cima;
  troca de folha pelas abas; em "Escolher por casa" seleciona várias casas
  (clique, Shift, Ctrl, caixa, C1/L1) e põe a página com um botão ou com as
  teclas 1–9; Ctrl+Z desfaz; tudo funciona só com teclado; o resumo mostra o
  total de folhas; o Imprimir avisa ou bloqueia nos problemas; com Seleção (sem
  montagem) arrastar e puxar um canto mudam X, Y, Largura e Altura; Fechar ou
  Esc volta ao Imprimir com esses valores.
- Diálogo: seis abas navegáveis pelas setas, aba Geral como o desenho; o
  resumo acima dos botões; "Ir para a casa N" na aba Problemas; Aplicar guarda sem fechar;
  Cancelar descarta; a automação continua funcionando com os mesmos campos.
- Testes do motor para a grade, os números por posição, a sequência, o espaço,
  o recorte de sangria, as marcas e o erro de não caber; testes de UI headless
  das abas e do preview; `cargo xtask ci` passando.
