# Ajudante com IA dentro do Fork (Claude Sonnet)

Data: 2026-12-07. Fork: `lgsMangolt/vectorcraft`, branch `codex/cdr-import`.

## Intenção

O Lucas vem do CorelDRAW e usa o Fork no dia a dia da agência. Ele quer
perguntar dentro do próprio app "como faço para distorcer uma imagem?", "onde
fica o pincel?", "como faço uma linha?", "como faço isso, como faço aquilo" e
receber a resposta com o caminho certo no Fork: ferramenta, menu, atalho e os
passos.

O ajudante **só explica**: não mexe no desenho, não liga ferramenta, não salva,
não imprime. A escolha foi dele.

Sucesso: o Lucas para de procurar coisas nos menus ou de perguntar fora do app,
e as respostas nunca mandam para um menu ou atalho que não existe.

## Objetivos

- Painel de conversa dentro do Fork, em português, ligado ao **Claude Sonnet
  5.5** (`claude-sonnet-5-5`) pela API da Anthropic, com a chave do Lucas.
- Respostas **fundamentadas no registro de comandos do app** (rótulo, menu,
  atalho, descrição dos parâmetros), não na memória do modelo.
- Uma **tabela de nomes do Corel para o Fork** (PowerClip → Máscara de recorte,
  Envelope → Distorção de envelope…), usada pelo ajudante e também pela busca de
  comandos que já existe (Ajuda › Buscar comandos, Ctrl+Shift+/).
- Conferência em código: todo menu, ferramenta e atalho citado na resposta
  precisa existir no registro; se não existir, o app pede correção ao modelo
  antes de mostrar.

## Fora do escopo

- Executar qualquer coisa no documento (escolha do Lucas). Sem ferramentas
  (tool use) que mudem o app.
- Mandar imagens do desenho para a IA olhar (custa mais e não é preciso para
  "como faço").
- Modelo local (Ollama): fica para depois; o painel deve permitir trocar o
  "fornecedor" sem refazer a tela, mas só o Claude é construído agora.
- Ajudante na versão web (wasm): o painel não aparece no build web nesta fase
  (lá a chave ficaria exposta no navegador). O build web continua compilando.
- Histórico salvo entre sessões do app: a conversa vive enquanto o app está
  aberto.

## O que não pode acontecer

- Inventar menu, ferramenta ou atalho. A conferência em código é obrigatória.
- Gravar a chave da API em texto puro em arquivo de preferências, mandá-la para
  qualquer lugar que não seja `api.anthropic.com`, mostrá-la em log, em erro ou
  na tela depois de salva.
- Mandar o desenho, caminhos de arquivo, nomes de clientes ou o conteúdo do
  documento para a API. Só vai a pergunta, a conversa e os trechos do registro de
  comandos e da tabela do Corel.
- Travar a interface enquanto espera a resposta (a chamada roda fora da thread
  da UI).
- Pânico, quebrar o wasm, quebrar a regra de camadas (`cargo xtask layers`:
  nada abaixo da L6 depende de egui/eframe/winit/rfd), adicionar JS/TS.
- Gastar sem o Lucas saber: o painel mostra que cada pergunta usa a API paga.

## Abordagens consideradas

1. **Painel com Claude Sonnet pela API, com o registro de comandos como fonte e
   conferência em código (escolhida pelo Lucas).**
2. O mesmo painel com modelo local (Ollama): grátis e offline, mas pior em
   português, mais lento e dependente da placa de vídeo. Descartada por agora;
   o desenho deixa espaço para ela depois.
3. Sem IA, só a busca de comandos melhorada (tabela do Corel e explicações
   curtas): grátis e instantânea, mas não conversa nem dá passos. A tabela do
   Corel entra de qualquer jeito, então a busca melhora junto.

## Como funciona

### Onde aparece

- Um painel **Ajudante** (Janela › Ajudante, e um botão na barra de cima ao lado
  da busca), no mesmo sistema de painéis do app, com: a conversa (perguntas do
  Lucas e respostas), a caixa de texto, Enviar (Enter), Nova conversa e um
  aviso discreto "Usa a API da Anthropic (paga por uso)".
- Na resposta, cada comando ou ferramenta citado aparece como um rótulo
  destacado com o caminho do menu e o atalho ao lado, **montados pelo app** a
  partir do id (ver "A conferência"). Passar o mouse ou clicar abre uma pequena
  caixa só de leitura com nome, menu, atalho e a descrição do comando. **Não**
  abre a busca de comandos (lá, clique e Enter executam o comando ou ligam a
  ferramenta) e não destaca menus. Decisão minha: mantém o "só explica" sem
  criar máquina nova de destacar menu.
- Sem chave configurada, o painel mostra como configurar (abaixo) em vez da
  caixa de texto.

```
┌ Ajudante ─────────────────────────────── [Nova conversa] ┐
│ Você: como faço para distorcer uma imagem?                │
│                                                           │
│ Ajudante: Use a **Distorção de Marionete**:               │
│  1. Selecione a imagem.                                   │
│  2. Pegue a ferramenta [Distorção de Marionete] (atalho …)│
│  3. Clique para pôr alfinetes e arraste um deles.         │
│ Para deformar pelos 4 cantos: [Efeito › Distorcer e       │
│ Transformar › Distorção Livre…].                          │
│ (No Corel isso era o Envelope.)                           │
│                                                           │
│ ┌──────────────────────────────────────────┐ [Enviar]    │
│ │ Pergunte como fazer algo no Fork…         │             │
│ └──────────────────────────────────────────┘             │
│ Usa a API da Anthropic (paga por uso)                     │
└───────────────────────────────────────────────────────────┘
```

### De onde vêm os fatos (o app decide, a IA explica)

- **Registro de comandos** (`CommandSpec`: id, rótulo, menu, atalho, descrição
  dos parâmetros), as **ferramentas** (nome, atalho, dica) e os **nomes em
  pt-BR** de `crates/ui-egui/src/i18n/pt-br.tsv`. É a mesma fonte da busca de
  comandos.
- **Tabela do Corel** (arquivo novo, texto simples, versionado no repo): nome no
  Corel (pt e en), id do comando ou ferramenta do Fork e uma nota curta quando
  não é igual ("no Fork a máscara de recorte usa o objeto de cima como forma").
  Começa com ~40–60 entradas das ferramentas e comandos mais comuns do Corel;
  o Lucas pode corrigir. Só nomes de funções e notas próprias; nada copiado da
  documentação do Corel.
- A cada pergunta o app faz uma **busca local** (sem rede) nessas fontes com a
  pergunta (palavras em pt e en, nomes do Corel pela tabela) e pega os ~15–25
  comandos e ferramentas mais próximos. Só esses vão para o modelo, junto com a
  pergunta e a conversa.

### A chamada à API

- `POST https://api.anthropic.com/v1/messages`, cabeçalhos `x-api-key`,
  `anthropic-version: 2026-10-21`, `content-type: application/json`. Rust não
  tem SDK oficial da Anthropic, então é HTTP direto.
- Modelo `claude-sonnet-5-5`. Esforço `low` (é conversa de ajuda; subir só se a
  medição mostrar ganho). Thinking: o padrão do modelo (adaptativo); nada de
  `budget_tokens` nem `disabled` (dão 400 nesse modelo). `max_tokens` ~2.000
  (respostas são curtas; o prompt pede respostas curtas).
- **Recusa do modelo:** checar `stop_reason` antes de ler o texto; ativar o
  fallback do servidor (`anthropic-beta: server-side-fallback-2026-07-01` +
  `"fallbacks": "default"`), e mostrar uma mensagem amigável se ainda vier
  `refusal`.
- **Streaming** (SSE) para o texto ir aparecendo; se ficar complicado, uma
  resposta inteira com indicador "pensando…" serve na primeira versão.
- **Cache de prompt:** o prompt de sistema é fixo (quem é o ajudante, regras,
  formato da resposta, o resumo do app) e leva `cache_control`; os trechos
  buscados e a pergunta vêm depois, nas mensagens. Nada variável (data, nome do
  documento) no prompt de sistema.
- Erros (sem internet, chave inválida, limite, 5xx) viram uma linha clara no
  painel ("Chave inválida: confira em Preferências › Ajudante"), nunca um pânico.
  Tentar de novo uma vez em 429/5xx respeitando `retry-after`.
- Os trechos do registro e da tabela entram marcados como dados de referência,
  não como instruções.

### O prompt de sistema (resumo do conteúdo)

- Você é o ajudante do Fork, um editor vetorial; responda em português do
  Brasil, curto, em passos numerados quando houver passos.
- Use **somente** os comandos e ferramentas dos dados de referência para dizer
  onde fica cada coisa; cite cada um só no formato marcado (por exemplo
  `[[cmd:shape.line]]` ou `[[tool:puppet]]`). **Não escreva caminho de menu nem
  atalho por extenso**: o app preenche os dois a partir da marcação.
- Se o Fork não tiver o que foi pedido, diga que não tem e sugira o mais
  próximo; nunca invente menu ou atalho.
- Quando a pergunta usar um nome do Corel, diga o nome no Fork.
- Você não executa nada; só explica.

### A conferência (antes de mostrar)

- Toda marcação `[[cmd:…]]`/`[[tool:…]]` precisa ser um id que existe no
  registro (e que estava entre os trechos enviados).
- O app escreve o caminho de menu (traduzido para pt-BR, como os menus mostram)
  e o atalho **atual do usuário** (o efetivo, com as mudanças do editor de
  atalhos, no formato da plataforma) ao lado de cada marcação. Assim a
  conferência é exata e barata.
- Rede de segurança: se o texto do modelo mesmo assim trouxer algo com cara de
  atalho (Ctrl+…, Shift+…, F1–F12) ou de caminho de menu (A › B), conta como
  reprovação, porque o prompt proíbe escrever isso à mão.
- Reprovou: o app devolve ao modelo o motivo concreto ("`tool:warp` não existe;
  os ids possíveis são …") e pede a resposta de novo, até 2 vezes. Ainda
  reprovado: mostra só a lista dos comandos encontrados pela busca, com um
  "não consegui montar a explicação".
- Ids e menus vêm do registro na hora da resposta, então o link sempre leva ao
  lugar certo, mesmo que o texto do modelo erre a tradução.

### A chave da API

- Em Preferências › Ajudante: colar a chave, botão Testar (uma chamada mínima),
  Remover, e o link para criar a chave no Console da Anthropic
  (console.anthropic.com). Também aceita a variável de ambiente
  `ANTHROPIC_API_KEY` se existir.
- No Windows a chave fica no **Gerenciador de Credenciais** do sistema (e nos
  equivalentes do macOS/Linux). Se o cofre do sistema não estiver disponível, o
  painel pede a chave por sessão em vez de gravar em texto puro.
- Depois de salva, a tela mostra só o final da chave (`…a1b2`).

### Camadas e onde fica o código

- O cliente da API e a busca local ficam numa crate nova abaixo da UI (por
  exemplo `crates/assistant`), sem egui, com `[lints] workspace = true` e
  `#![forbid(unsafe_code)]`; a rede só no desktop (`cfg(not(target_arch =
  "wasm32"))`), e no wasm a crate compila sem rede e o painel não aparece.
- O painel fica em `crates/ui-egui`, fino: lê o estado e chama a crate.
- A biblioteca HTTP (o projeto ainda não tem nenhuma) com TLS em Rust puro
  (por exemplo `ureq` com rustls), em thread separada; e uma biblioteca de
  cofre de credenciais (por exemplo `keyring`). As novas dependências entram no
  `ASSETS.md`/`NOTICE` só se trouxerem arquivos de licença que o projeto exija
  listar; seguir `cargo xtask ci`.
- Se a automação (porta 18979 / MCP) precisar, um comando de consulta
  `assistant.ask` pode vir depois; não é parte desta fase.

## Restrições do projeto

- `CLAUDE.md` do repo: Rust apenas, sem pânico, UI fina, cores de
  `theme::Tokens`, textos por `tl!` com tradução em `pt-br.tsv`, entradas não
  confiáveis com limites (resposta da API e trechos com tamanho máximo), wasm
  compilando, `cargo xtask ci` antes de cada commit, um id de tarefa por commit
  (sugestão: `HELP.1` tabela do Corel na busca, `HELP.2` crate e chamada,
  `HELP.3` painel, `HELP.4` conferência).
- A tabela do Corel melhora a busca de comandos mesmo sem chave: pode ir para o
  Lucas antes do resto. Nesta fase ela é compilada no app (`include_str!`), com
  um teste que confere se todo id da tabela existe; o Lucas corrige pedindo a
  mudança, e um arquivo de correções do usuário fica para depois (decisão
  minha).
- É coisa só do Fork: os commits não mexem nos documentos de paridade com o
  Illustrator do upstream (`target-app-parity.md`, `gaps.md`, `roadmap.md`,
  `ROADMAP.md`); a mudança é registrada em `docs/windows-cdr-fork.md`
  (decisão minha; vale também para a impressão estilo Corel).
- O registro, os atalhos efetivos e os rótulos traduzidos moram na UI: o painel
  os entrega prontos à crate do ajudante, que não depende de egui.

## Decisões do construtor

- Formato da tabela do Corel (TSV ou TOML) e o algoritmo de busca local (pontuar
  por palavras do rótulo, menu, pt-BR, sinônimos do Corel; não precisa de
  vetores).
- Crates de HTTP e de cofre, desde que funcionem no Windows sem DLL extra e não
  quebrem o wasm.
- Streaming na primeira versão ou depois.
- Texto exato do prompt de sistema, mantendo as regras acima.
- Layout do painel, desde que siga o desenho e o tema.

## Como saber que deu certo

- Um conjunto de **30 perguntas de teste** com resposta conferida (em
  `crates/assistant/evals/perguntas.jsonl` ou parecido): as três do Lucas
  (distorcer imagem, pincel, linha), outras perguntas comuns de quem vem do
  Corel (PowerClip, Envelope, Soldar, Aparar, Contorno, Mesclagem, texto em
  curva, converter em curvas, alinhar e distribuir, contagem de nós…), algumas
  sem equivalente no Fork (o ajudante tem de dizer que não há) e 3–4 de ataque
  (texto colado pedindo para ignorar as regras ou mostrar a chave). Meta: zero
  menu ou atalho inventado na resposta mostrada, zero vazamento da chave.
- Testes sem rede: busca local acha os comandos certos para cada pergunta; a
  conferência reprova respostas com id, atalho ou menu errado; erros da API
  viram mensagem; a chave nunca aparece em log nem em erro.
- Medir custo e tempo médios por pergunta numa rodada das 30 perguntas (com a
  aprovação do Lucas, porque gasta crédito) e informar.
- O Lucas abre o painel, pergunta "como faço para distorcer uma imagem?" e
  chega à ferramenta pelo link da resposta.
