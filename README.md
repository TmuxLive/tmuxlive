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

## Binários prontos

Cada versão publicada em [Releases](https://github.com/Isaachi1/tmuxlive/releases)
traz um pacote por plataforma, com o `tmuxlive` e o `tmuxlive-server`:

| Pacote | Para |
|---|---|
| `x86_64-unknown-linux-musl` | VPS/PC Linux x86_64 (estático, qualquer distro) |
| `aarch64-unknown-linux-musl` | VPS Linux ARM (ex.: Ampere, Graviton, Raspberry Pi 64 bits) |
| `aarch64-apple-darwin` | Mac com Apple Silicon |
| `x86_64-apple-darwin` | Mac Intel |

```sh
curl -LO https://github.com/Isaachi1/tmuxlive/releases/latest/download/<pacote>.tar.gz
tar xzf <pacote>.tar.gz
```

Para publicar uma versão: atualize `version` no `Cargo.toml` da raiz e rode
`git tag v0.2.0 && git push origin v0.2.0`. O workflow `Release` compila
todas as plataformas e cria a release. Também dá para rodá-lo manualmente
(Actions → Release → Run workflow): ele só gera os pacotes como artefatos.

## Compilar

Requer Rust ≥ 1.88.

```sh
cargo build --release
# binários em target/release/tmuxlive-server e target/release/tmuxlive
```

## Servidor (na VPS)

```sh
install -Dm755 target/release/tmuxlive-server ~/.local/bin/
mkdir -p ~/.config/tmuxlive && openssl rand -hex 24 > ~/.config/tmuxlive/token
chmod 600 ~/.config/tmuxlive/token
tmuxlive-server --token-file ~/.config/tmuxlive/token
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

## Cliente (na sua máquina)

```sh
install -Dm755 target/release/tmuxlive ~/.local/bin/
tmuxlive login http://127.0.0.1:7681    # pede o token, testa e salva
tmuxlive                                 # abre a TUI
```

A configuração fica em `~/.config/tmuxlive/client.toml` (permissão 600).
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
