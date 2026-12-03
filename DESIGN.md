---
name: TmuxLive
description: Sessões tmux de várias VPS numa janela só; a conexão é o produto.
colors:
  rail: "#14181f"
  field: "#0e1014"
  surface: "#1b2029"
  hover: "#242b36"
  selected: "#2a3647"
  border: "#363f4c"
  edge: "#646e7d"
  focus: "#55667c"
  text: "#dfe4ea"
  muted: "#9aa4b0"
  faint: "#808a97"
  terminal-fg: "#d4d9e0"
  link-secure: "#4cc38a"
  link-exposed: "#e3a53c"
  link-reconnect: "#6aa8ff"
  link-down: "#e5655c"
  danger: "#b83f36"
  scrim: "rgba(0, 0, 0, 0.59)"
typography:
  heading:
    fontFamily: "system sans-serif (fontconfig sans-serif Regular; Helvetica no macOS; Segoe UI no Windows)"
    fontSize: "17px"
    fontWeight: 400
  body:
    fontFamily: "system sans-serif (fontconfig sans-serif Regular; Helvetica no macOS; Segoe UI no Windows)"
    fontSize: "14px"
    fontWeight: 400
  label:
    fontFamily: "system sans-serif (fontconfig sans-serif Regular; Helvetica no macOS; Segoe UI no Windows)"
    fontSize: "12px"
    fontWeight: 400
  mono:
    fontFamily: "Hack (embutida no egui), com fontes do sistema como fallback"
    fontSize: "13px"
    fontWeight: 400
  terminal:
    fontFamily: "Hack (embutida no egui), com fontes do sistema como fallback"
    fontSize: "14px"
    fontWeight: 400
rounded:
  control: "5px"
  menu: "6px"
  window: "8px"
spacing:
  item-y: "4px"
  item-x: "8px"
  menu: "6px"
  indent: "16px"
  window: "18px"
  dialog: "22px"
  card: "24px"
  target: "24px"
components:
  button:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "24px"
  button-hover:
    backgroundColor: "{colors.hover}"
    textColor: "{colors.text}"
  button-active:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.text}"
  button-primary:
    backgroundColor: "{colors.text}"
    textColor: "{colors.field}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "24px"
  button-danger:
    backgroundColor: "{colors.danger}"
    textColor: "#ffffff"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "24px"
  icon-button:
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    size: "24px"
  icon-button-hover:
    backgroundColor: "{colors.hover}"
    textColor: "{colors.text}"
  input:
    backgroundColor: "{colors.field}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    typography: "{typography.body}"
  tab:
    backgroundColor: "{colors.field}"
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    padding: "0 8px"
    height: "26px"
  tab-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.text}"
  dialog:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.window}"
    padding: "22px"
  card:
    backgroundColor: "{colors.rail}"
    textColor: "{colors.text}"
    rounded: "{rounded.window}"
    padding: "24px"
    width: "540px"
  status-bar:
    backgroundColor: "{colors.rail}"
    textColor: "{colors.muted}"
    padding: "2px 10px"
    height: "35px"
---

# Design System: TmuxLive

## Overview

**Creative North Star: "O Traço do Link"**

TmuxLive é um app nativo (egui, OpenGL) com o mesmo visual em Linux, macOS e Windows, que não segue as convenções de nenhum sistema. A identidade inteira sai de uma ideia só: cada servidor, cada aba e cada terminal mostra o estado da conexão como um traço desenhado. A forma do traço muda junto com a cor (contínuo, aberto no meio, tracejado em movimento, cortado), então o estado nunca depende só da cor. O mesmo traço, na largura toda, é a borda superior do terminal.

O resto é silêncio de propósito. Um trilho lateral em ardósia escura ao lado de um campo de terminal quase preto, texto em branco frio e cinza-aço, densidade compacta com alvos de 24 px, uma fonte sem serifa do sistema na interface e monoespaçada só onde há terminal ou dado literal. Não há cor de marca: verde, âmbar, azul e vermelho existem só para estado. A hierarquia vem de tom (texto, apagado, tênue) e de tamanho, nunca de peso.

A recusa confirmada pelo contrato de direção: o casco neutro de ferramenta de dev com bolinhas de semáforo e um muro vermelho de erro. Quando o link cai, o usuário vê o traço andando e a frase "a sessão continua rodando no servidor", não uma aba perdida.

**Key Characteristics:**
- O estado do link é desenhado (traço), não escrito com um ponto colorido.
- Cor só para estado; neutros frios para todo o resto.
- Densidade compacta: alvo de 24 px, espaçamento 8 × 4 px.
- Um peso de fonte só (Regular); hierarquia por tom e tamanho.
- Ícones desenhados em traço de 1,6 px, sem fonte de ícones.
- Plano, com sombra macia só em janelas e menus que flutuam.

## Colors

Neutros frios de ardósia, do quase preto ao branco azulado, e quatro cores de estado saturadas que só aparecem quando há algo a dizer sobre a conexão ou sobre uma ação.

### Primary
As cores de estado ocupam o papel que em outros sistemas seria o acento. Nenhuma delas decora.

- **Verde Link** (link-secure): conexão segura (HTTPS ou loopback). Traço contínuo; aviso de sucesso na barra de status. 8:1 sobre o trilho.
- **Âmbar Exposto** (link-exposed): conectado sem HTTPS, o token trafega aberto. Traço aberto no meio; aviso `warn-http` no diálogo de servidor; "atualização disponível" e avisos da ajuda. 8,2:1 sobre o trilho.
- **Azul Reconectando** (link-reconnect): conectando ou reconectando. Traço tracejado que anda; texto do estado na barra de status; cor de hiperlink do egui. 7,3:1 sobre o trilho.
- **Vermelho Caído** (link-down): fora do ar e erro. Traço cortado; aviso de erro na barra de status; itens destrutivos de menu ("Encerrar sessão", "Fechar janela", "Remover") em texto vermelho. 5,4:1 sobre o trilho.

### Secondary
- **Vermelho Destrutivo** (danger): só o preenchimento do botão de confirmação destrutiva, com texto branco (5,5:1). Mais escuro que o Vermelho Caído para segurar texto branco.

### Neutral
- **Ardósia do Trilho** (rail): trilho lateral, barra de status, cartão centralizado das telas vazias.
- **Campo do Terminal** (field): fundo do terminal e da área central, fundo de campos de texto, abas não selecionadas, texto do botão principal. Também é a cor de fundo padrão do emulador.
- **Superfície** (surface): diálogos, menus, faixa de reconexão, botões em repouso.
- **Hover** (hover): fundo de botão e de botão de ícone sob o ponteiro ou com foco do teclado.
- **Selecionado** (selected): aba ativa, botão pressionado, seleção de texto (inclusive células selecionadas no terminal).
- **Borda** (border): contorno de 1 px de diálogos e menus, guias da árvore e separadores. Guias e separadores são decorativos (a estrutura também é dada por recuo e espaço), por isso ficam discretos (≈1,7:1) e fora da exigência de 3:1; tudo que identifica um controle usa o Contorno.
- **Contorno** (edge): contorno de 1 px de botões, campos e cartões; 3:1 sobre o trilho e o campo, para o controle ser reconhecível sem o preenchimento. A aba ativa usa o contorno em secundário (muted), que dá 3:1 também contra o próprio fundo selecionado.
- **Foco** (focus): contorno de 1 px de hover em controles; anel de foco do terminal. O foco do teclado no trilho é diferente do hover: contorno de 2 px em texto.
- **Texto** (text): texto principal, nomes de servidor online, sessões abertas, preenchimento do botão principal.
- **Apagado** (muted): texto secundário, 7:1 sobre o trilho. Servidores fora do ar, sessões fechadas, abas não selecionadas, ícones em repouso, estado secundário de linha.
- **Tênue** (faint): texto terciário, ≥ 4,5:1 sobre trilho, campo e superfície (4,7:1 na superfície). Marcas "padrão" e "aberta", contagens, ajuda de campo, detalhes de erro.
- **Texto do Terminal** (terminal-fg): cor de frente padrão do emulador.

### Paleta ANSI do terminal
Os 16 índices do xterm são do próprio app e conversam com os estados: vermelho 1 = Vermelho Caído, verde 2 = Verde Link. Valores: `#1e2229 #e5655c #4cc38a #e3c04c #4f8fe8 #c678dd #3fb8c9 #d4d9e0` (0–7) e `#6c7682 #ff7b72 #6edba3 #f2d36b #79adff #d995ec #63d2e0 #ffffff` (8–15). Índices 16–255 seguem o cubo e a rampa de cinza padrão do xterm. Negrito em 0–7 clareia para 8–15; `dim` multiplica a frente por 0,6.

### Named Rules
**The Color-Only-For-State Rule.** Verde, âmbar, azul e vermelho só aparecem para dizer algo: estado do link, sucesso ou erro de uma ação, uma ação destrutiva ou um aviso que pede atenção. Nenhum desses tons decora, marca a marca ou destaca navegação. A ação principal é branca (texto sobre campo), não colorida.

**The Calm-When-Secure Rule.** Quando o link está seguro, o texto do estado na barra de status fica apagado (muted); só os estados que pedem atenção ganham cor no texto. O traço verde continua lá.

## Typography

**Body Font:** sans-serif Regular do sistema (fontconfig `sans-serif:style=Regular` no Linux, Helvetica no macOS, Segoe UI no Windows), com a Ubuntu Light do egui como fallback.
**Label/Mono Font:** Hack (embutida no egui), seguida de fontes do sistema que cobrem ✓, separadores Powerline, ícones Nerd Fonts, braille e CJK.

**Character:** a fonte do próprio sistema deixa a interface com cara de ferramenta, sem voz tipográfica; a monoespaçada marca o que é literal (terminal, comandos, atalhos).

### Hierarchy
- **Heading** (Regular, 17 px): título de diálogo, da ajuda e das telas vazias. Não há tamanho maior.
- **Body** (Regular, 14 px): todo texto de interface, rótulos de botão, nomes no trilho, abas, barra de status.
- **Label** (Regular, 12 px): marcas e metadados ("padrão", "aberta", contagens), estado de servidor fora do ar, ajuda de campo, detalhes de erro, painéis.
- **Mono** (Regular, 13 px): dados literais fora do terminal: o comando do token, linhas de código das boas-vindas, atalhos na ajuda.
- **Terminal** (Regular, 14 px por padrão, ajustável de 9 a 28 px com A− / A+ e salvo na configuração).

### Named Rules
**The One-Weight Rule.** Tudo é Regular. A hierarquia vem do tom (texto, apagado, tênue) e do tamanho (17/14/12), não de negrito. O `strong()` do código não muda o peso; com a cor explícita, não muda nada.

**The Monospace-Means-Literal Rule.** Monoespaçada só no terminal e em texto que o usuário copia ou digita como está. Rótulos, títulos e estados usam a sem serifa.

## Layout

Janela de três regiões fixas, pensada para N servidores:

- **Trilho lateral** à esquerda: 270 px por padrão, redimensionável, mínimo 200 px; margem interna 10 px na horizontal e 4 px na vertical. Cabeçalho "Servidores" com botão de adicionar; cada servidor é uma linha recolhível (traço do link 16 × 18 px, nome, marca "padrão", contagem quando recolhido, botões + e ⋯ à direita) com as sessões recuadas abaixo e as janelas e painéis dentro delas. Servidor fora do ar mostra uma linha de 12 px com a contagem regressiva e o botão de tentar de novo. Filtro aparece só a partir de alguns servidores. 6 px entre servidores.
- **Área central** em campo do terminal com margem de 4 px: tira de abas, 4 px, terminal. Sem abas, um cartão centralizado (largura máxima 540 px, 14% da altura acima) com boas-vindas, erro de configuração ou a lista para abrir sessão.
- **Barra de status** embaixo: 35 px de altura, margem 2 × 10 px. Resumo do link ativo sempre à esquerda (traço, servidor · sessão, texto do estado), com o aviso corrente depois de um separador; à direita Ajuda, idioma, separador, A− tamanho A+, atualização disponível e a dica "clique no terminal para digitar".

Ritmo: espaçamento entre itens 8 px na horizontal e 4 px na vertical; recuo de 16 px por nível; respiros verticais de 4, 6, 8, 10, 12, 14 e 16 px dentro de diálogos e cartões. O terminal desenha as células a 6 px da esquerda e 8 px do topo. O diálogo de servidor tem 460 px de largura; a ajuda, 600 px. Diálogos e ajuda ficam sobre um véu preto a ~60%, e o que está atrás não reage nem mostra dicas.

**Site (`packaging/site`)**: a página de instalação e documentação usa os mesmos tokens e a mesma anatomia do app, para quem chega reconhecer a janela: trilho de seções à esquerda (264 px, fixo), tira com uma aba e a borda de conexão de 2 px, conteúdo em campo com coluna de leitura de 820 px e barra de status de 36 px embaixo. Abaixo de 860 px o trilho vira uma faixa horizontal no topo e a tira de abas some. No site o traço aparece só onde descreve estado (legenda, miniatura do app, barra), nunca como enfeite de navegação.

### Named Rules
**The 24-Pixel Rule.** Todo alvo clicável tem pelo menos 24 × 24 px (tamanho de interação do egui e dos botões de ícone).

## Elevation & Depth

Plano por padrão. A profundidade vem do tom: campo (mais escuro) sob o trilho, superfície acima dos dois, hover e selecionado acima da superfície, cada degrau um pouco mais claro e mais azul. Sombra existe só no que flutua sobre a janela.

### Shadow Vocabulary
- **Janela** (`0 8px 24px rgba(0,0,0,0.43)`, alfa 110/255): diálogos, ajuda, faixa de reconexão.
- **Popup** (`0 4px 12px rgba(0,0,0,0.35)`, alfa 90/255): menus ⋯, menus de contexto, dicas, seletor de idioma.

### Named Rules
**The Tonal-Stack Rule.** Superfícies fixas (trilho, barra, área central, abas, cartões) não têm sombra; separam-se por tom e, quando precisam, por borda de 1 px. Sombra é só para o que flutua.

## Shapes

Cantos discretamente arredondados em três degraus: 5 px em controles (botões, campos, abas, botões de ícone, foco), 6 px em menus, 8 px em diálogos, janelas e cartões. Bordas sempre de 1 px. O terminal e suas células são retos (raio 0), e o anel de foco do terminal também.

O traço do link é a forma-assinatura: uma linha horizontal de 2,5 px no tamanho de glifo e de 2 px na largura toda, sem pontas arredondadas decorativas.

## Components

### O Traço do Link (assinatura)
O mesmo desenho em três escalas: glifo de 14–16 px no trilho, nas abas, na barra de status, na busca e no aviso de HTTP; e borda superior de 2 px na largura toda do terminal, na cor do link da aba ativa. Tem dica com o texto do estado.

| Estado | Cor | Forma |
|---|---|---|
| Seguro (HTTPS ou loopback) | link-secure | Contínuo. |
| Exposto (sem HTTPS) | link-exposed | Aberto no meio: no glifo, dois traços com um vão de 34% do comprimento (mínimo 4 px); na borda do terminal, traços de 96 px com vãos regulares de 16 px, mais o rótulo "Sem HTTPS" na tira de abas. |
| Conectando | link-reconnect | Em movimento: no glifo, um segmento de 5 px que percorre um trilho apagado (35%); na borda, tracejado de 14 px que anda a 18 px/s. |
| Reconectando | link-reconnect | Igual a Conectando; o texto ao lado diz qual é. |
| Caído | link-down | Cortado: as pontas ficam a 55% de intensidade, vão de 30% no meio, e um risco diagonal de 1,5 px na cor cheia marca o corte. |

Conectando e Reconectando dividem forma e cor; o que os distingue é o texto ("Conectando…", "Reconectando…") e o contexto (a faixa sobre o último quadro).

### Buttons
- **Shape:** cantos de controle (5 px), contorno de 1 px, padding 4 × 10 px, altura mínima 24 px, sem expansão no hover.
- **Padrão:** superfície com borda; hover vai para hover com contorno de foco; pressionado vai para selecionado com contorno de foco.
- **Principal:** preenchido de texto (branco frio) com rótulo em campo (quase preto). Uma por diálogo ou cartão ("Testar e salvar", "Adicionar servidor", "Tentar de novo"). Desabilitado é esmaecido pelo egui.
- **Destrutivo:** preenchido de Vermelho Destrutivo com texto branco e o verbo da ação ("Encerrar sessão", "Remover servidor"). Só na confirmação; no menu, a mesma ação é texto vermelho caído.
- **Pequeno:** A− / A+ têm alvo mínimo de 32 × 24 px; "Copiar" é botão pequeno. A versão fica só na Ajuda, junto de "Verificar atualizações".

### Icon Buttons
- Alvo de 24 × 24 px, sem fundo em repouso; fundo hover (5 px) no hover e no foco do teclado; foco acrescenta contorno de 1 px na cor de foco.
- Ícone apagado em repouso, texto no hover.
- Quatro ícones desenhados num traço de 1,6 px, raio 5 px: mais (+), mais opções (três pontos de 1,6 px), fechar (×) e tentar de novo (arco de 270° com ponta de seta). Sempre com dica.

### Tabs
- Pílula de canto 5 px, padding 0 × 8 px, altura 26 px: glifo do link, rótulo (servidor · sessão quando há mais de um servidor) e botão de fechar.
- Não selecionada: fundo campo, texto apagado. Selecionada: fundo selecionado, texto principal.
- Clique ativa e devolve o foco ao terminal; clique do meio fecha. A dica de fechar lembra que a sessão continua no servidor.

### Inputs / Fields
- **Style:** fundo campo, cantos 5 px, contorno de 1 px na borda em repouso, texto 14 px; rótulo acima, ajuda em 12 px tênue abaixo.
- **Focus:** contorno de seleção (1 px em texto).
- **Aviso:** URL http fora do loopback mostra, logo abaixo, o glifo Exposto e o texto `warn-http` em âmbar 12 px. Erro de teste aparece em vermelho caído com "Detalhes" recolhível em tênue.

### Navigation (trilho lateral)
- Linhas recolhíveis do egui. Servidor online: nome em texto; fora do ar: nome apagado com o traço cortado e a linha de nova tentativa.
- Sessão aberta em texto com a marca "aberta" tênue; fechada em apagado; ativa com o fundo de seleção.
- Janela "índice · nome" (ativa em texto, outras apagadas); painéis em 12 px, recuados, só quando há mais de um.
- Cada linha tem menu ⋯ e o mesmo menu no clique direito; ações destrutivas em vermelho caído. Numa sessão que já tem aba, a primeira ação é "Ir para a aba".
- Painel: "Painel N · comando". Diretório e tamanho ficam na dica; no trilho, eles mudavam a cada redimensionamento e empurravam o ⋯.
- O trilho não alarga com o conteúdo: textos longos quebram em linhas (a causa do servidor fora do ar) ou são curtos por desenho.
- Servidor fora do ar: a causa provável em linguagem simples, inteira. A mensagem técnica do erro aparece só com um clique na causa, rotulada "Mensagem técnica".
- No cartão "Abrir uma sessão", o servidor fora do ar segue o padrão do trilho (nome e estado em secundário; vermelho só no traço), e o servidor que ainda conecta aparece com "Conectando…".
- Clique de mouse no trilho devolve o teclado ao terminal da aba ativa; Ctrl+Shift+E leva o teclado ao trilho.

### Terminal
- Campo quase preto, borda superior com o traço do link na largura toda.
- Com foco: anel de 1 px na cor de foco, começando 3 px abaixo do topo para não cobrir o traço; cursor em bloco cheio (frente a 55%). Sem foco: cursor só contornado (frente a 60%).
- Seleção pinta as células de selecionado.
- Fora do ar ou reconectando: o último quadro fica esmaecido (véu de campo a 72%) e não aceita entrada; por cima, uma faixa em superfície na largura toda do terminal, presa ao topo (decisão: mais visível, cobre as primeiras linhas e não move o quadro), a frase "Conexão perdida. A sessão continua rodando no servidor.", a contagem regressiva, o motivo em tênue e o botão "Reconectar agora".

### Dialogs
- Superfície, borda 1 px, cantos 8 px, margem interna 22 px (18 px nos diálogos padrão do egui), sombra de janela. Título 17 px, campos, ação principal à esquerda e "Cancelar" ao lado. Regra das confirmações destrutivas: a ordem se inverte de propósito, "Cancelar" primeiro e o botão destrutivo vermelho depois, e o Enter cancela, para um Enter vindo do terminal nunca encerrar nada.

### Cards (telas vazias)
- Trilho com borda de 1 px, cantos 8 px, padding 24 px, largura máxima 540 px, centralizado. Boas-vindas: título, introdução em apagado, passos numerados e linhas de código (monoespaçada sobre campo, com "Copiar").

### Status Bar
- Trilho, 35 px. O estado do link ativo é o primeiro elemento: glifo, "servidor · sessão" em texto, estado em apagado quando seguro ou na cor do estado quando pede atenção. Avisos substituem esse resumo: sucesso em verde por alguns segundos, erro em vermelho até ser dispensado (botão ×).

## Do's and Don'ts

### Do:
- **Do** mostrar o estado do link com o traço desenhado, na forma e na cor do estado, em todo lugar que represente um servidor ou um terminal.
- **Do** manter o texto do estado ao lado ou na dica do traço ("Conexão segura", "Sem HTTPS: o token trafega aberto", "Reconectando…", "Fora do ar").
- **Do** usar verde, âmbar, azul e vermelho só para estado, sucesso, erro, ação destrutiva ou aviso.
- **Do** fazer a ação principal de um diálogo branca (texto sobre campo) e a destrutiva vermelha com o verbo da ação.
- **Do** manter alvos de 24 × 24 px, cantos 5/6/8 px e bordas de 1 px.
- **Do** criar hierarquia com tom (texto, apagado, tênue) e tamanho (17/14/12 px), em Regular.
- **Do** desenhar ícones novos em traço de 1,6 px no mesmo quadro de 24 px.
- **Do** dizer, em toda perda de conexão, que a sessão continua no servidor.

### Don't:
- **Don't** usar um ponto colorido (semáforo) para o estado do link, nem cor sem a forma correspondente.
- **Don't** usar cor de estado como acento, marca ou destaque de navegação.
- **Don't** trocar a sessão por um muro vermelho de erro quando o link cai; o último quadro fica visível e esmaecido.
- **Don't** usar fonte de ícones ou emoji como ícone de interface.
- **Don't** usar monoespaçada em rótulos, títulos ou estados.
- **Don't** pôr sombra em superfícies fixas (trilho, barra, abas, cartões).
- **Don't** usar negrito para hierarquia.
