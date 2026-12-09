# PDF com fonte ausente: abrir em curvas (FONT.1) e buscar fontes parecidas (FONT.2)

Status: proposta, 2026-12-09. Fork apenas (registrar em `docs/windows-cdr-fork.md`).

## Por quê

O Lucas abre PDFs de clientes que usam fontes que ele não tem. Ele **só imprime e corta**: não muda o texto.
Para isso, o que importa é a impressão sair idêntica ao PDF. A maioria dos PDFs traz a fonte
embutida; em curvas, o desenho de cada letra vem do próprio PDF e sai exato. Uma fonte "parecida"
mudaria o desenho, então para ele ela é o plano B (quando precisar editar), não o padrão.

## Objetivos

- Ao abrir um PDF (ou `.ai`) com fonte ausente, o Lucas escolhe entre **abrir em curvas** e
  **manter como texto** (com a fonte trocada), e pode deixar a escolha lembrada.
- A escolha também fica à mão sem a pergunta: na janela Importar PDF e numa preferência.
- FONT.2 (depois): uma terceira opção, **procurar e baixar fontes gratuitas parecidas**.

## Fora do escopo / o que seria fracasso

- Mudar a abertura de PDFs cujas fontes ele tem (eles abrem como hoje, texto editável).
- Converter em curvas um texto cuja fonte está disponível (perderia edição à toa).
- Baixar fonte sem ele pedir, ou baixar de fonte que não seja de licença livre.
- Fracasso: o PDF abrir diferente do original quando ele escolheu curvas.

## Abordagens consideradas

1. Só curvas (pergunta + opção fixa). Rápido; não atende quem quer editar.
2. **Escolhida:** curvas agora (FONT.1) e download de fontes parecidas depois (FONT.2), como uma
   terceira opção na mesma pergunta. Entrega o uso do dia a dia logo; o download, que precisa de
   internet e de um critério de "parecida", não atrasa o resto.
3. Tudo junto num plano. Mais demorado até ter algo usável.

## FONT.1 — o que muda

**No motor (`crates/pdf`).** Um novo modo de texto, além de `text` e `outlines`:
`outlinesMissing` — só os textos cuja fonte não está disponível viram curvas (com o desenho das
letras do PDF); os outros continuam texto. Se o PDF não embute a fonte, não há desenho para
copiar: esse texto continua texto com a fonte trocada, e o aviso de fonte ausente diz isso.
Decisão minha: converter só o que falta, para não perder edição à toa.

**Na abertura (`crates/ui-egui`, `io/open.rs` e o diálogo `missingFonts`).**
- Preferência nova "PDF com fonte ausente": **Perguntar** (padrão) | **Abrir em curvas** |
  **Manter como texto**.
- Com "Perguntar": a janela de fontes ausentes que já existe, quando o documento veio de PDF/AI,
  ganha no topo a escolha "Abrir em curvas (fica igual ao PDF)" / "Manter como texto", e a caixa
  "Lembrar minha escolha". Escolher curvas reabre o arquivo com `outlinesMissing` (mesmas
  páginas e recorte), substituindo o documento recém-aberto, antes de qualquer edição.
- Com "Abrir em curvas": a abertura já usa `outlinesMissing`, sem perguntar.
- Na janela Importar PDF (que aparece em PDFs de várias páginas ou com senha): campo "Texto":
  Manter como texto | Curvas só nas fontes ausentes | Tudo em curvas.

**Na automação.** `textAs` aceita `outlinesMissing` em `file.open`/`file.import`/`file.place`; a
preferência fica legível e gravável como as outras; `ui.dialog.set` alcança os campos novos.

**Mensagens** do motor em inglês; textos da tela traduzidos como os de hoje. Sem ícone ou arte do Corel.

## FONT.2 — depois (plano próprio)

Terceira opção na pergunta: "Procurar fontes gratuitas parecidas". Fonte: catálogo do Google
Fonts (licença OFL). Precisa de: cliente HTTP (o workspace não tem), cache local do catálogo,
um critério de semelhança (nome igual ou família conhecida primeiro; depois classe — serifada,
sem serifa, manuscrita — e peso/largura), tela mostrando o par "ausente → sugerida" antes de
baixar, e instalação na pasta de fontes do VectorCraft. Só baixa com o OK dele. Sem internet,
a opção diz isso e as outras seguem funcionando.

## Deixado para quem constrói

- Como reabrir sem deixar um passo de desfazer sobrando.
- Onde guardar a preferência (junto das outras preferências de abertura).
- Testes: um PDF com uma fonte embutida ausente + uma presente → só a ausente vira curva e o
  desenho bate com o PDF; PDF sem fonte embutida → continua texto com aviso; preferência
  "Abrir em curvas" não pergunta; varredura de entradas com `textAs` inválido.
