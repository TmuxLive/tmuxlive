# TmuxLive

Gerencie as sessões **tmux** da sua VPS a partir do seu computador.
Monorepo Rust com dois programas:

| Crate | Binário | Onde roda |
|---|---|---|
| `crates/server` | `tmuxlive-server` | na VPS, junto do tmux |
| `crates/client` | `tmuxlive` | na sua máquina |
| `crates/proto` | — | tipos compartilhados (API e protocolo do terminal) |

O cliente tem uma **TUI** interativa: árvore de sessões, janelas e painéis à
esquerda e, à direita, a prévia do painel selecionado, onde a sessão também
abre ao vivo para você trabalhar sem sair da TUI. Há ainda subcomandos no
estilo do tmux para scripts.

## Instalação

Instruções completas em **https://tmuxlive.github.io/tmuxlive/**.

| Onde | Cliente `tmuxlive` | Servidor `tmuxlive-server` | Atualização |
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
```

### Auto-update

- **Instalação independente** (`install.sh`, MSI no Windows): o programa se
  atualiza sozinho. O cliente verifica uma vez por dia ao abrir a TUI (a versão
  nova vale na próxima execução); o servidor verifica a cada 6 h e se reinicia
  quando não há terminais abertos, sem derrubar as sessões tmux.
- **Por gerenciador de pacotes** (apt, dnf, AUR, Flatpak, Homebrew): o
  gerenciador atualiza; o programa só avisa que há versão nova. O servidor se
  reinicia sozinho depois de um `apt upgrade`/`dnf upgrade`.
- Comando manual: `tmuxlive update` / `tmuxlive-server update`.
- Desligar: `auto_update = false` no `client.toml`, `TMUXLIVE_NO_AUTO_UPDATE=1`
  ou `tmuxlive-server --no-auto-update`.
- **Segurança:** só são aceitas versões mais novas cujo `SHA256SUMS` tenha
  assinatura Ed25519 válida (chave pública embutida no binário,
  `keys/release-signing.pub`) e cujo pacote bata com o manifesto.

### Publicar uma versão (mantenedores)

1. Uma única vez: `bash scripts/setup-release-secrets.sh` (gera as chaves,
   cria os secrets, o tap do Homebrew, o acesso ao AUR e ativa o Pages) e
   commite `keys/release-signing.pub` e `keys/packages.asc`.
2. Atualize `version` no `Cargo.toml` da raiz e publique a tag:
   `git tag v0.4.0 && git push origin v0.4.0`.

O workflow `Release` compila Linux (x86_64/ARM, estático), macOS e Windows,
gera deb/rpm/Arch/MSI/Flatpak, publica a release com o `SHA256SUMS` assinado,
os repositórios no Pages, a fórmula do Homebrew e os pacotes do AUR.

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
sessão de propósito, use `x` na TUI ou `tmuxlive kill <sessão>`.

Isso é feito com `remain-on-exit on` e um hook `pane-died` no servidor tmux
(valem para todas as sessões dele). Use `--no-exit-guard` para desligar.

**Segurança:** quem tem o token tem um shell na VPS. O servidor escuta só em
`127.0.0.1`. Para acessar de fora, use uma destas opções:

- **Túnel SSH** (mais simples, nada exposto):
  `ssh -N -L 7681:127.0.0.1:7681 usuario@vps` e use `http://127.0.0.1:7681` no cliente
- **Proxy reverso com HTTPS**: veja `deploy/nginx.conf` e use `https://...` no cliente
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

Depois, no cliente:

```sh
tmuxlive login https://tmux.seudominio.com
```

Mantenha o servidor em `127.0.0.1` (o padrão) e feche a porta 7681 no
firewall: o acesso passa a ser só pelo túnel. O servidor manda um ping no
WebSocket a cada 30 s, então terminais parados não caem pelo timeout de
inatividade da Cloudflare (~100 s).

**Cloudflare Access (opcional, recomendado):** para que só quem tem
credencial chegue ao servidor, crie em Zero Trust → Access um *Service Token*
e uma aplicação *Self-hosted* para `tmux.seudominio.com` com uma policy de
ação **Service Auth** incluindo esse token. O cliente envia os headers
`CF-Access-Client-Id`/`CF-Access-Client-Secret` em todas as requisições:

```sh
tmuxlive login --cf-access-client-id <id>.access https://tmux.seudominio.com
# pede o token do TmuxLive e o Client Secret; os dois ficam no client.toml
```

Também valem `--cf-access-client-secret` ou as variáveis
`TMUXLIVE_CF_ACCESS_CLIENT_ID`/`TMUXLIVE_CF_ACCESS_CLIENT_SECRET`. Um `login`
sem essas opções apaga o service token salvo.

## Cliente (na sua máquina)

```sh
install -Dm755 target/release/tmuxlive ~/.local/bin/
tmuxlive login http://127.0.0.1:7681    # pede o token, testa e salva
tmuxlive                                 # abre a TUI
```

A configuração fica em `client.toml` no diretório de configuração do sistema
(`~/.config/tmuxlive` no Linux, `~/Library/Application Support/tmuxlive` no
macOS, `%APPDATA%\tmuxlive` no Windows), com permissão 600.
`--url`/`--token` ou `TMUXLIVE_URL`/`TMUXLIVE_TOKEN` têm prioridade sobre ela.

### TUI

| Tecla | Ação |
|---|---|
| `↑↓` / `jk` | navegar |
| `Enter` / `a` | abrir a sessão, janela ou painel **na prévia**, ao vivo |
| `Ctrl-q` | com a sessão aberta: voltar à lista (a sessão continua rodando) |
| `n` / `w` | nova sessão / nova janela |
| `s` / `v` | dividir painel em cima-embaixo / lado a lado |
| `z` | zoom no painel |
| `i` | enviar um comando ao painel sem entrar |
| `r` | renomear sessão ou janela |
| `x` | encerrar (pede confirmação) |
| `R` | atualizar · `?` ajuda · `q` sair |

Com a sessão aberta, todas as teclas (inclusive `Ctrl-c` e o prefixo do tmux)
vão para a sessão remota, exceto `Ctrl-q`, que volta à lista. **Não é preciso
digitar `exit` para sair.** O detach do tmux (`Ctrl-b d`) também volta à lista.

### CLI

```sh
tmuxlive ls                          # árvore com IDs ($sessão @janela %painel)
tmuxlive new deploy -c /srv/app      # cria e entra
tmuxlive new build -d -- make -j8    # cria rodando um comando, sem entrar
tmuxlive attach deploy               # tela cheia; sai com Ctrl-b d (ou: tmuxlive a '$3')
tmuxlive rename deploy prod
tmuxlive neww prod -n logs -- journalctl -f
tmuxlive split %4 -H                 # lado a lado
tmuxlive send %4 -e 'git pull && make'
tmuxlive send %4 -k C-c              # nomes de teclas do tmux
tmuxlive capture %4 -n 200           # tela + 200 linhas de histórico
tmuxlive killp %5 · killw @2 · kill prod
tmuxlive info
```

## API HTTP

O cliente usa esta API, e ela também pode ser chamada direto (ex.: `curl`).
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
GET    /api/panes/{pid}/capture          ?lines=0&escapes=false  → texto
GET    /ws/attach/{sid}                  ?cols=&rows=  WebSocket do terminal
```

No WebSocket, mensagens binárias levam os bytes do teclado e trazem a saída do
terminal. Mensagens de texto `{"type":"resize","cols":N,"rows":N}` ajustam o tamanho.
