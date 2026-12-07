# Impressão no estilo do CorelDRAW: montagem, Print Preview e diálogo Imprimir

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

Sucesso: abrir um cartão, ir ao Print Preview, pôr 3 × 2 na folha, conferir as
marcas de corte, trocar o número de alguma posição se precisar e imprimir; a
folha que sai é a que o preview mostrou.

## Partes e ordem

O trabalho tem três partes, feitas nesta ordem. Cada uma pode ir para o Lucas
usar antes da próxima.

1. **Montagem** (motor + Print Preview grande): várias peças por folha, número
   da página em cada posição, espaçamento e marcas de corte. É o que ele usa
   todo dia, e sem ela o Fork não substitui o Corel.
2. **Ajustar posição e tamanho** no Print Preview (quando não há montagem).
3. **Janela Imprimir** com as abas e a aba Geral do Corel.

## Objetivos

- A montagem existe no **motor de impressão** (escolha do Lucas, caminho 1):
  a impressora, o PDF, o Print Preview e a automação pela porta 18979 usam o
  mesmo cálculo e saem iguais.
- Print Preview em **janela grande sobre o app** (escolha do Lucas, opção A).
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

**Print Preview.**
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
- `fill`: `custom` (padrão: cada posição usa o seu número em `pages`; é o uso
  do Lucas, tudo em 1 e uma posição trocada para 2) ou `sequence` (1, 2, 3…;
  quando o documento tem mais páginas que posições, sai mais uma folha com as
  próximas, e a última folha deixa vazias as posições que sobram). Com
  `sequence`, `pages` é ignorado mas não apagado: voltar para `custom` traz os
  números de antes.
- Os botões da tela: **Todas iguais** pergunta um número (padrão: o da posição
  selecionada) e grava esse número em todas as posições de `pages`, apagando as
  edições (dá para voltar com Cancelar no diálogo); **Em sequência** só muda
  `fill`. Decisão minha.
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
- Cópias: com montagem, `copies` é o número de folhas de cada folha montada.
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

### No Print Preview

Com a montagem a janela de preview mostra a barra da montagem (como a segunda
tela do Corel que o Lucas mandou):

```
┌ Print Preview ─ cartao.vectorcraft ────────────────────────────────────────┐
│ Estilo: [Personalizado ▾] [Opções…] [🖨 Imprimir]  Zoom: [Página ▾] [Fechar]   │
│ Montagem: [▦ 3 ⇅] colunas [▤ 2 ⇅] linhas  Espaço: [0 mm] [0 mm]             │
│ [Máximo que cabe] [Todas iguais] [Em sequência]  [✓] Marcas de corte         │
├───┬────────────────────────────────────────────────────────────────────────┤
│ ↖ │          ✂▼          ✂▼                                                │
│ ▦ │     ┌────────┬────────┬────────┐                                       │
│ 🔍 │     │   1    │   1    │   1    │   ← número grande sobre cada posição  │
│   │  ✂▶ ├────────┼────────┼────────┤ ◀✂     (com a ferramenta Montagem)    │
│   │     │   1    │   2    │   1    │                                       │
│   │     └────────┴────────┴────────┘                                       │
│   │          ✂▲          ✂▲                                                │
├───┴────────────────────────────────────────────────────────────────────────┤
│ ◀ Folha 1 de 1 ▶     3 × 2 · Carta · Retrato · página 1 ×5, página 2 ×1    │
└────────────────────────────────────────────────────────────────────────────┘
```

- Ferramentas à esquerda: Seleção, **Montagem** e Zoom.
- Com a ferramenta Montagem, cada posição mostra a peça em cinza claro com o
  número da página grande por cima e uma setinha indicando o topo (como no
  Corel). Clicar numa posição seleciona e deixa digitar o número; as setas do
  teclado andam entre posições e +/− mudam o número. As tesourinhas mostram cada
  linha de corte.
- Com a ferramenta Seleção, a folha mostra a impressão de verdade (as peças
  com a arte), como no primeiro print do Corel, com as marcas de corte.
- Campos de colunas, linhas e espaço atualizam a folha na hora. "Máximo que
  cabe" preenche colunas e linhas com o máximo para o papel e o espaço atuais.
  "Todas iguais" e "Em sequência" mudam `fill`.
- Uma caixa "Usar montagem" (ou colunas e linhas em 1 × 1) liga e desliga.
- O rodapé troca de folha quando há mais de uma e resume a folha (grade, papel,
  orientação, quantas de cada página).
- Tudo o que é desenhado vem de `print.preview`: a tela não calcula a grade.

### Pela automação

O mesmo objeto `imposition` em `print.setup`, `print.preview` e `file.print`,
documentado na descrição dos comandos, com testes. `ui.dialog.set` aceita os
campos (`imposition.columns` etc.) no diálogo Imprimir e no preview.

## Parte 2: posição e tamanho no Print Preview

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
┌ Print Preview ─ documento.vectorcraft ─────────────────────────────────┐
│ Estilo: [Personalizado ▾] [Opções…] [🖨 Imprimir]  Zoom: [Página ▾] [Fechar]│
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

- Abre pelo botão Print Preview do diálogo Imprimir e por Arquivo › Print
  Preview… (com os ajustes salvos no documento). Ocupa quase todo o app.
- Barra de cima: Estilo de impressão, Opções… (volta ao diálogo Imprimir),
  Imprimir (guarda os ajustes e imprime), Zoom (Página inteira, Largura, 50%,
  100%, 200%; roda do mouse também) e Fechar.
- Fechar ou Esc volta ao diálogo Imprimir com os ajustes feitos; aberto pelo
  menu, Fechar guarda os ajustes no documento (como Aplicar).
- **Impressora:** o app passa a lembrar a última impressora usada (nas
  preferências do app, não no documento). O diálogo Imprimir abre nela, e não na
  padrão do sistema; se ela sumiu, volta para a padrão. O Print Preview mostra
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
│ [?] [Print Preview] [↗]              [Imprimir] [Cancelar] [Aplicar]│
└─────────────────────────────────────────────────────────────────────┘
```

- **Abas**, na ordem do Corel, com o conteúdo das seções de hoje:
  - **Geral:** Destino, Intervalo de impressão, Cópias, Estilo de impressão.
  - **Cor:** Color Management de hoje.
  - **Composto:** Output e Graphics de hoje.
  - **Layout:** papel (tamanho, largura, altura), orientação, girar
    automaticamente, transverso, camadas a imprimir, ignorar pranchetas, pular
    pranchetas vazias, posição, escala, lado a lado, e a **montagem** (colunas,
    linhas, espaço, todas iguais/em sequência, marcas de corte; os números por
    posição se editam no Print Preview).
  - **Pré-impressão:** Marks and Bleed de hoje.
  - **Problemas:** o Summary de hoje. O rótulo mostra a contagem de avisos
    ("1 Problema") com ícone de aviso, ou "Sem problemas".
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
- **Botões:** ? (ajuda de impressão, desabilitado se não houver), Print Preview
  (abre a janela grande), ↗ (mostra ou esconde uma miniatura da folha ao lado
  do diálogo), Imprimir (guarda e imprime), Cancelar (fecha sem guardar),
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
- Só existe um diálogo aberto por vez (`app.ui.dialog`): o Print Preview pode
  ser um tipo de diálogo próprio que recebe os campos do Imprimir e os devolve.
- Avisar o usuário quando um build novo precisar ser instalado: o Fork
  instalado fica em `%LOCALAPPDATA%\Programs\VectorCraftFork\desktop-cdr\
  Fork-v2.exe` (`docs/windows-cdr-fork.md`).

## Decisões do construtor

- Nome e formato exatos do objeto de montagem e das células no plano, desde que
  sigam o que está acima e não mudem os campos existentes.
- Como o Print Preview troca com o diálogo Imprimir e onde ficam os arquivos.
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
  trocando uma posição para a página 2, só ela muda; "Em sequência" com 12
  páginas e 10 posições dá 2 folhas, a segunda com 2 peças. O mesmo pelo PDF,
  pela impressora e por `file.print` via porta 18979. Uma grade que não cabe é
  recusada com a mensagem de quantas cabem.
- Preview: abre grande; com a ferramenta Montagem dá para clicar e digitar o
  número de uma posição; com Seleção (sem montagem) arrastar e puxar um canto
  mudam X, Y, Largura e Altura; Fechar volta ao Imprimir com esses valores.
- Diálogo: seis abas, aba Geral como o desenho; Aplicar guarda sem fechar;
  Cancelar descarta; a automação continua funcionando com os mesmos campos.
- Testes do motor para a grade, os números por posição, a sequência, o espaço,
  o recorte de sangria, as marcas e o erro de não caber; testes de UI headless
  das abas e do preview; `cargo xtask ci` passando.
