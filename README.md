# TmuxLive

As sessões **tmux** das suas VPS numa janela, sem SSH.
Monorepo Rust com dois programas:

| Crate | Binário | Onde roda |
|---|---|---|
| `crates/server` | `tmuxlive-server` | na VPS, junto do tmux |
| `crates/app` | `tmuxlive` | na sua máquina (Linux, macOS, Windows) |
| `crates/client` | — | biblioteca do app: API, servidores salvos, terminal ao vivo |
| `crates/proto` | — | tipos compartilhados (API e protocolo do terminal) |

O app mostra vários servidores ao mesmo tempo, com suas sessões, janelas e
painéis, e abre as sessões em abas de terminal ao vivo.

## Instalação

Instruções completas em **https://tmuxlive.github.io/tmuxlive/**.

| Onde | App `tmuxlive` | Servidor `tmuxlive-server` | Atualização |
|---|---|---|---|
| Debian/Ubuntu | `apt install tmuxlive` | `apt install tmuxlive-server` | `apt upgrade` |
| Fedora/RHEL/openSUSE | `dnf install tmuxlive` | `dnf install tmuxlive-server` | `dnf upgrade` |
| Arch | `yay -S tmuxlive-bin` | `yay -S tmuxlive-server-bin` | `yay -Syu` |
| Flatpak | `flatpak install tmuxlive io.github.TmuxLive.tmuxlive` | — | `flatpak update` |
| macOS | `brew install tmuxlive/tap/tmuxlive` | — | `brew upgrade` |
| Windows | `.msi` da [release](https://github.com/TmuxLive/tmuxlive/releases/latest) | — | automática |
| Qualquer Linux | `install.sh … client` | `install.sh … server` | automática |

```sh
# servidor numa VPS, em um comando (binário que se atualiza + serviço systemd):
curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- server
# app em qualquer Linux, sem root (binário + atalho no menu):
curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- client
```

No Linux, o app precisa de glibc 2.35 ou mais nova (Ubuntu 22.04, Debian 12,
Fedora 36 em diante) e de OpenGL com Wayland ou X11.

### Auto-update

- **Instalação independente** (`install.sh`, MSI no Windows): o programa se
  atualiza sozinho. O app verifica uma vez por dia ao abrir (a versão nova vale
  quando ele é reaberto); clicar na versão, no canto da barra de status,
  verifica na hora. O servidor verifica a cada 6 h e se reinicia quando não há
  terminais abertos, sem derrubar as sessões tmux.
- **Por gerenciador de pacotes** (apt, dnf, AUR, Flatpak, Homebrew): o
  gerenciador atualiza; o programa só avisa que há versão nova. O servidor se
  reinicia sozinho depois de um `apt upgrade`/`dnf upgrade`.
- Servidor, na hora: `tmuxlive-server update`.
- Desligar: `auto_update = false` no `client.toml`, `TMUXLIVE_NO_AUTO_UPDATE=1`
  (aceita `1`/`true`/`yes`/`on`) ou `tmuxlive-server --no-auto-update`.
- **Segurança:** só são aceitas versões mais novas cujo `SHA256SUMS` tenha
  assinatura Ed25519 válida (chave pública embutida no binário,
  `keys/release-signing.pub`) e cujo pacote bata com o manifesto.

**Vindo da v0.4 ou anterior:** o `tmuxlive` era um cliente de terminal (TUI e
CLI) e foi substituído pelo app. Pelos gerenciadores de pacotes, a atualização
normal já traz o app. Quem instalou com o `install.sh` precisa rodá-lo de novo
uma vez (`… | sh -s -- client`). Os servidores salvos no `client.toml` continuam
valendo.

### Publicar uma versão (mantenedores)

1. Uma única vez: `bash scripts/setup-release-secrets.sh` (gera as chaves,
   cria os secrets, o tap do Homebrew, o acesso ao AUR e ativa o Pages) e
   commite `keys/release-signing.pub` e `keys/packages.asc`.
2. Faça o merge na `main`: cada merge vira uma release. O workflow
   `Release automática` sobe o patch (0.5.0 → 0.5.1), commita "Versão X" na
   `main`, cria a tag e publica tudo. Para uma versão minor ou major, suba o
   `version` do `Cargo.toml` no próprio PR; sem tag para ela, o CI usa essa
   versão em vez de subir o patch. Uma tag `v*` enviada à mão também publica.

O workflow `Release` compila o servidor para Linux (x86_64/ARM, estático) e o
app para Linux (glibc), macOS e Windows, gera deb/rpm/Arch/MSI/Flatpak, publica
a release com o `SHA256SUMS` assinado, os repositórios no Pages, a fórmula do
Homebrew e os pacotes do AUR.

## Compilar

Requer Rust ≥ 1.88 (e, no Linux, cmake e um compilador C para o TLS).

```sh
cargo build --release
# binários em target/release/tmuxlive-server e target/release/tmuxlive
```

## Servidor (na VPS)

```sh
install -Dm755 target/release/tmuxlive-server ~/.local/bin/
tmuxlive-server --token-file ~/.config/tmuxlive/token   # gera o token na 1ª vez
cat ~/.config/tmuxlive/token
```

Rode como o **mesmo usuário** dono das sessões tmux. Para deixar como serviço,
veja `deploy/tmuxlive-server.service`.

| Opção | Variável | Padrão |
|---|---|---|
| `--bind` | `TMUXLIVE_BIND` | `127.0.0.1:7681` |
| `--token` | `TMUXLIVE_TOKEN` | gerado na hora e mostrado no log |
| `--token-file` | `TMUXLIVE_TOKEN_FILE` | — |
| `--socket` | `TMUXLIVE_SOCKET` | socket padrão do tmux |
| `--tmux-bin` | `TMUXLIVE_TMUX_BIN` | `tmux` |
| `--no-exit-guard` | `TMUXLIVE_NO_EXIT_GUARD` | proteção ligada |
| `--no-auto-update` | `TMUXLIVE_NO_AUTO_UPDATE` | auto-update ligado |
| `--update-interval-hours` | `TMUXLIVE_UPDATE_INTERVAL_HOURS` | `6` |

### Proteção contra `exit`

Por padrão, o servidor impede que `exit` (ou `Ctrl-d`) no **último shell** de
uma sessão destrua a sessão: o shell é reiniciado no mesmo painel. Em painéis
e janelas extras, `exit` continua fechando só aquele painel. Para encerrar uma
sessão de propósito, use **Encerrar sessão…** no botão direito, no app.

Isso é feito com `remain-on-exit on` e um hook `pane-died` no servidor tmux
(valem para todas as sessões dele). Use `--no-exit-guard` para desligar.

**Segurança:** quem tem o token tem um shell na VPS. O servidor escuta só em
`127.0.0.1`. Para acessar de fora, use uma destas opções:

- **Túnel SSH** (mais simples, nada exposto):
  `ssh -N -L 7681:127.0.0.1:7681 usuario@vps` e use `http://127.0.0.1:7681` no app
- **Proxy reverso com HTTPS**: veja `deploy/nginx.conf` e use `https://...` no app
- **Cloudflare Tunnel** (HTTPS sem abrir portas na VPS): veja abaixo

### Cloudflare Tunnel

O `cloudflared` roda na VPS e abre uma conexão de saída para a Cloudflare, que
publica `https://tmux.seudominio.com` e repassa as requisições (inclusive o
WebSocket do terminal) para o `tmuxlive-server` em `127.0.0.1:7681`. Nenhuma
porta fica aberta no firewall e o token só trafega dentro de TLS. Requer um
domínio na Cloudflare.

**Pelo painel** (Zero Trust → Networks → Tunnels → *Create a tunnel*, tipo
Cloudflared): instale o conector com o comando que o painel mostra
(`sudo cloudflared service install <token>`) e, em *Public Hostname*, aponte
`tmux.seudominio.com` para o serviço `HTTP` → `127.0.0.1:7681`.

**Pela linha de comando**: siga os comentários de `deploy/cloudflared/config.yml`.

Depois, no app, adicione o servidor com a URL `https://tmux.seudominio.com`.

Mantenha o servidor em `127.0.0.1` (o padrão) e feche a porta 7681 no
firewall: o acesso passa a ser só pelo túnel. O servidor manda um ping no
WebSocket a cada 30 s, então terminais parados não caem pelo timeout de
inatividade da Cloudflare (~100 s).

**Cloudflare Access (opcional, recomendado):** para que só quem tem
credencial chegue ao servidor, crie em Zero Trust → Access um *Service Token*
e uma aplicação *Self-hosted* para `tmux.seudominio.com` com uma policy de
ação **Service Auth** incluindo esse token. No app, ao adicionar ou editar o
servidor, preencha **Cloudflare Access** com o Client ID e o Client Secret: o
app envia os headers `CF-Access-Client-Id`/`CF-Access-Client-Secret` em todas
as requisições.

## App (na sua máquina)

Abra **TmuxLive** pelo menu de aplicativos (ou rode `tmuxlive`). Sem servidores
salvos, o app mostra os três passos (instalar o servidor, expor com HTTPS,
pegar o token) e o botão **Adicionar servidor**, que testa a conexão antes de
salvar (ou salva mesmo assim, se o servidor estiver fora do ar agora).

- **O traço de conexão:** cada servidor, cada aba e a borda do terminal mostram
  o estado do link por um traço desenhado: contínuo (seguro), aberto no meio
  (sem HTTPS: o token trafega aberto), tracejado em movimento (conectando ou
  reconectando) e cortado (fora do ar).
- **Abrir:** clique numa sessão, janela ou painel; a seta só expande. Cada
  sessão abre numa aba; fechar a aba não encerra a sessão.
- **Conexão caída:** a aba fica, com o último quadro, e reconecta sozinha
  (1, 2, 4, 8 e depois a cada 15 s) ou pelo botão **Reconectar agora**.
- **Ações:** botão **⋯** ou botão direito em servidores, sessões, janelas e
  painéis. Encerrar algo pede confirmação com o nome e o servidor, e o Enter
  cancela.
- **Terminal:** arraste para selecionar, duplo clique seleciona uma palavra,
  Ctrl+Shift+C/V copia e cola, e o Ctrl+V vai para o programa. A roda do mouse
  rola o histórico do painel (copy-mode do tmux; requer tmuxlive-server 0.5+).

| Atalho | Ação |
|---|---|
| Ctrl+Shift+P | ir para qualquer sessão, em qualquer servidor |
| Ctrl+Shift+T | nova sessão no servidor atual |
| Ctrl+Shift+W | fechar a aba (a sessão continua) |
| Ctrl+PgUp / Ctrl+PgDn | aba anterior / próxima |
| Ctrl+Shift+= / − / 0 | fonte maior, menor, padrão |
| F1 | ajuda |

No macOS, use Cmd no lugar de Ctrl nos atalhos com Shift.

A interface está em português e inglês: segue o idioma do sistema ou a escolha
no seletor da barra de status. Os servidores, o idioma e o tamanho da fonte
ficam em `client.toml`, no diretório de configuração do sistema
(`~/.config/tmuxlive` no Linux, `~/Library/Application Support/tmuxlive` no
macOS, `%APPDATA%\tmuxlive` no Windows), com permissão 600 e uma cópia da
versão anterior em `client.toml.bak`. Se o arquivo não puder ser lido, o app
não grava nada até ele ser corrigido. Um `client.toml` antigo (com
`url`/`token` no topo) é convertido sozinho.

Símbolos, CJK e ícones de Nerd Fonts usam as fontes instaladas no sistema.

### Cores da barra do tmux

O verde padrão da barra de status do tmux destoa do app. Um tema discreto, no `~/.tmux.conf` da VPS:

```
set -g status-style "bg=#14181f,fg=#9aa4b0"
set -g window-status-current-style "fg=#dfe4ea,bold"
set -g pane-active-border-style "fg=#55667c"
set -g pane-border-style "fg=#363f4c"
```

## API HTTP

O app usa esta API, e ela também pode ser chamada direto (ex.: `curl`).
Envie `Authorization: Bearer <token>` em todas as chamadas.

```
GET    /api/info                         versão do tmux e do servidor
GET    /api/tree                         sessões com janelas e painéis
GET    /api/sessions
POST   /api/sessions                     {name, cwd?, command?}  → {id}
PATCH  /api/sessions/{sid}               {name}
DELETE /api/sessions/{sid}
GET    /api/sessions/{sid}/windows
POST   /api/sessions/{sid}/windows       {name?, cwd?, command?} → {id}
PATCH  /api/windows/{wid}                {name}
POST   /api/windows/{wid}/select
DELETE /api/windows/{wid}
GET    /api/windows/{wid}/panes
POST   /api/panes/{pid}/split            {horizontal?, cwd?, command?} → {id}
POST   /api/panes/{pid}/select
POST   /api/panes/{pid}/zoom
DELETE /api/panes/{pid}
POST   /api/panes/{pid}/keys             {keys, literal?=true, enter?=false}
POST   /api/panes/{pid}/scroll           {lines}  > 0 volta no histórico (copy-mode)
GET    /api/panes/{pid}/capture          ?lines=0&escapes=false  → texto
GET    /ws/attach/{sid}                  ?cols=&rows=  WebSocket do terminal
```

No WebSocket, mensagens binárias levam os bytes do teclado e trazem a saída do
terminal. Mensagens de texto `{"type":"resize","cols":N,"rows":N}` ajustam o tamanho.
