# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

O cliente é um app gráfico de desktop (egui) com o mesmo visual em Linux, macOS e
Windows; não segue as convenções visuais de cada sistema. A única superfície web
é a página de instalação.

## Users

Dev ou sysadmin que trabalha sozinho e mantém as próprias VPS (projetos pessoais,
freelas, pequenos SaaS). Quer voltar às sessões tmux dessas máquinas a partir do
computador dele, sem montar e manter SSH para cada uma, e sem medo de perder o que
está rodando.

Equipes, contas compartilhadas e permissões por pessoa não são o público hoje.

## Product Purpose

Gerenciar as sessões tmux de várias VPS a partir do computador: ver servidores,
sessões, janelas e painéis, abrir uma sessão ao vivo, criar, dividir, renomear e
encerrar, tudo sem SSH.

Sucesso: abrir o app e estar dentro de uma sessão de qualquer servidor em
segundos, com a certeza de que fechar a janela ou cair a conexão não derruba nada.

## Positioning

Os quatro diferenciais confirmados em relação a ssh + tmux ou a clientes SSH:

- **Sem SSH exposto:** o servidor fala HTTPS com token e escuta só em loopback;
  o acesso de fora passa por Cloudflare Tunnel, proxy reverso com TLS ou túnel
  SSH. Nenhuma porta precisa ficar aberta na VPS.
- **Sessões nunca morrem:** fechar uma aba só desanexa; `exit` no último shell
  reinicia o shell em vez de destruir a sessão (proteção contra exit).
- **Vários servidores:** as sessões de N servidores ficam visíveis e operáveis
  ao mesmo tempo, na mesma janela.
- **Instalação trivial:** um comando ou um pacote por plataforma, com
  auto-update assinado.

## Operating Context

- **Na VPS (Linux):** `tmuxlive-server`, rodando como o mesmo usuário dono das
  sessões tmux, como serviço systemd do usuário. Escuta em `127.0.0.1:7681`.
  Instalação por `install.sh … server`, apt, dnf ou AUR.
- **Exposição:** Cloudflare Tunnel (`cloudflared`, opcionalmente com Cloudflare
  Access e service token), proxy reverso HTTPS (nginx) ou túnel SSH. O token do
  servidor fica em `~/.config/tmuxlive/token`.
- **Na máquina do usuário:** o app `tmuxlive` (Linux com glibc 2.35+, macOS,
  Windows). Os servidores ficam salvos em `client.toml` (nome, URL, token e o
  service token do Access, se houver), com permissão 600.
- **Canais de distribuição:** GitHub Releases (`SHA256SUMS` assinado com
  Ed25519), repositórios apt/dnf/Flatpak no GitHub Pages, AUR, Homebrew e MSI
  por usuário no Windows. A página de instalação mora no mesmo Pages que os
  repositórios.

## Capabilities and Constraints

- **API do servidor:** sessões, janelas e painéis do tmux (listar, criar,
  renomear, selecionar, dividir, zoom, encerrar, enviar teclas, capturar) e um
  WebSocket por sessão para o terminal ao vivo, com ping a cada 30 s para
  atravessar proxies com timeout de inatividade.
- **Segurança:** quem tem o token tem um shell na VPS. A interface avisa quando
  a conexão não usa HTTPS. Atualizações só são aceitas com assinatura válida.
- **Decidido em 2026-12-03:** o app gráfico é o único cliente. O antigo
  `tmuxlive` de terminal (TUI e subcomandos de CLI) foi removido; o app assumiu
  o nome `tmuxlive` em todos os pacotes, e login, servidores e todas as ações
  ficam na janela.
- **Decidido em 2026-12-03:** a interface e a documentação devem ser bilíngues
  (português do Brasil e inglês). A interface do app já é: todos os textos
  ficam nos catálogos Fluent `crates/client/locales/{pt-BR,en}/main.ftl`, com o
  idioma do sistema por padrão e a escolha salva em `client.toml`. Ainda só em
  português: README, página de instalação e mensagens do servidor e do
  auto-update.
- **Fica:** a página de instalação (`packaging/site/index.html`) e o
  `tmuxlive-server` com suas opções de linha de comando.
- **Auto-update:** o app e o servidor se atualizam sozinhos quando instalados
  de forma independente (`install.sh`, MSI); pelos gerenciadores de pacotes, só
  avisam.
- **Em aberto:** seleção e cópia de texto no terminal ainda não existem.

## Brand Commitments

- Nome: **TmuxLive** (o servidor é `tmuxlive-server`; o app aparece como
  "TmuxLive" nos menus).
- ID do app: `io.github.TmuxLive.tmuxlive`.
- Ícone atual: `packaging/desktop/tmuxlive.svg` (criado junto com o app gráfico;
  ainda não confirmado como definitivo).
- Licença MIT.

## Evidence on Hand

- README com instalação, segurança, túnel e API: `README.md`.
- Configuração de deploy: `deploy/cloudflared/config.yml`, `deploy/nginx.conf`,
  `packaging/systemd/tmuxlive-server.service`.
- Não há depoimentos, clientes, números de uso, benchmarks nem capturas de tela
  publicadas. Nada disso deve ser inventado.

## Product Principles

1. **A sessão é do usuário.** Fechar, desconectar ou sair nunca encerra uma
   sessão; encerrar exige uma ação explícita e confirmada.
2. **Seguro por padrão.** Loopback, HTTPS e token são o caminho normal; a
   interface nunca facilita um atalho inseguro e diz quando a conexão está
   exposta.
3. **Vários servidores são o caso normal.** Toda tela é pensada para N
   servidores, inclusive os fora do ar.
4. **Do zero ao terminal sem atrito.** Instalar, adicionar um servidor e abrir
   uma sessão devem levar minutos na primeira vez e segundos depois.
5. **Bilíngue de verdade.** Português e inglês com o mesmo cuidado; nenhum texto
   fixo num idioma só.
