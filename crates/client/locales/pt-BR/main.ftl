# Textos do TmuxLive em português do Brasil.
# Toda chave daqui precisa existir em ../en/main.ftl (há um teste para isso).

## Trilho lateral

sidebar-title = Servidores
sidebar-filter = Filtrar servidores e sessões
sidebar-empty = Nenhum servidor ainda.
server-add-tooltip = Adicionar servidor
server-connecting = Conectando…
server-default-mark = padrão
server-default-name = servidor
server-retry = Tentar agora
server-down-retry = Fora do ar · nova tentativa em { $secs } s
server-no-sessions = Nenhuma sessão
button-new-session-tooltip = Nova sessão em { $server }
session-open-mark = aberta
session-tooltip = { $windows ->
        [one] 1 janela
       *[other] { $windows } janelas
    } · { $panes ->
        [one] 1 painel
       *[other] { $panes } painéis
    }
session-windows = { $windows ->
        [one] 1 janela
       *[other] { $windows } janelas
    }
pane-label = Painel { $index } · { $command }
menu-more = Mais ações

## Menus

menu-new-session = Nova sessão…
menu-refresh = Atualizar agora
menu-edit = Editar servidor…
menu-make-default = Tornar padrão
menu-remove = Remover servidor…
menu-open = Abrir
menu-new-window = Nova janela…
menu-active-pane = Painel ativo ({ $command })
menu-rename = Renomear…
menu-kill-session = Encerrar sessão…
menu-close-window = Fechar janela…
menu-close-pane = Fechar painel…
menu-split-vertical = Dividir: em cima e embaixo
menu-split-horizontal = Dividir: lado a lado
menu-zoom = Ampliar ou restaurar painel
menu-send-command = Enviar comando…

## Pedidos de texto

prompt-new-session = Nova sessão em { $server }
prompt-new-window = Nova janela
prompt-rename-session = Renomear sessão
prompt-rename-window = Renomear janela
prompt-send-command = Enviar comando para { $command }
field-name = Nome
field-name-optional = Nome (opcional)
field-name-hint = gerado a partir da URL
field-command = Comando (roda no painel, como se você digitasse e apertasse Enter)
button-create-session = Criar sessão
button-create-window = Criar janela
button-rename = Renomear
button-send = Enviar

## Confirmações

confirm-remove-server-title = Remover servidor?
confirm-remove-server = “{ $name }” sai da lista deste app. O servidor e as sessões nele não são afetados.
button-remove-server = Remover servidor
confirm-kill-session-title = Encerrar sessão?
confirm-kill-session = Encerrar “{ $name }” em { $server }? { $panes ->
        [one] O painel e os processos nele serão finalizados
       *[other] Os { $panes } painéis e os processos neles serão finalizados
    } (rodando: { $commands }). Para só sair, feche a aba: a sessão continua.
button-kill-session = Encerrar sessão
confirm-close-window-title = Fechar janela?
confirm-close-window = Fechar a janela “{ $name }” em { $server }? Os processos nela serão finalizados.
button-close-window = Fechar janela
confirm-close-pane-title = Fechar painel?
confirm-close-pane = Fechar o painel { $command } em { $server }? O processo nele será finalizado.
button-close-pane = Fechar painel
button-cancel = Cancelar

## Abas e terminal

tab-close-tooltip = Fechar aba (a sessão continua rodando no servidor)

tab-connecting = Conectando a { $server } · { $session }…
tab-lost = Conexão perdida. A sessão continua rodando no servidor.
tab-reconnecting-in = Nova tentativa em { $secs } s.
tab-reconnecting-now = Reconectando…
button-reconnect-now = Reconectar agora
copied = Seleção copiada
hint-click-terminal = Clique no terminal para digitar

## Área central

open-title = Abrir uma sessão
open-hint = Ctrl+Shift+P busca em todos os servidores. Fechar uma aba não encerra a sessão.
open-none = Nenhuma sessão nos servidores online.
button-new-session-on = Nova sessão em { $server }
welcome-title = Conecte seu primeiro servidor
welcome-intro = O TmuxLive fala com o tmuxlive-server na sua VPS por HTTPS, sem SSH.
welcome-step-install = Instale o servidor na VPS, como o usuário dono das sessões tmux:
welcome-step-expose = Exponha o servidor com HTTPS: Cloudflare Tunnel, proxy reverso ou túnel SSH. Não abra a porta 7681 na internet.
welcome-step-token = Pegue o token de acesso na VPS:
button-add-server = Adicionar servidor
button-copy = Copiar
config-error-title = Não foi possível ler a configuração
config-error-body = Para não perder seus servidores salvos, o TmuxLive não vai gravar nada até o arquivo ser corrigido. A versão anterior fica guardada em client.toml.bak.
config-locked = A configuração não pôde ser lida; nada foi gravado.
button-try-again = Tentar de novo

## Diálogo de servidor

dialog-add-server = Adicionar servidor
dialog-edit-server = Editar servidor
field-url = URL do servidor
field-url-hint = https://tmux.seudominio.com
field-url-help = O endereço HTTPS do túnel ou do proxy do servidor.
warn-http = Sem HTTPS: quem estiver na rede pode ver o token, que dá acesso a um shell na VPS. Use HTTPS, um Cloudflare Tunnel ou um túnel SSH.
field-token = Token de acesso
field-token-help = Na VPS:
button-show = Mostrar
button-hide = Ocultar
cf-access-section = Cloudflare Access (opcional)
cf-access-help = Só se o servidor estiver atrás do Cloudflare Access com um Service Token.
cf-client-id-hint = Client ID (….access)
cf-client-secret-hint = Client Secret
button-test-save = Testar e salvar
button-save-anyway = Salvar mesmo assim
details = Detalhes

## Busca rápida

palette-title = Ir para uma sessão
palette-hint = Parte do nome do servidor ou da sessão
palette-empty = Nenhuma sessão encontrada.

## Barra de status

status-servers = { $online } de { $total } { $total ->
        [one] servidor online
       *[other] servidores online
    }
link-secure = Conexão segura
link-exposed = Sem HTTPS: o token trafega aberto
link-connecting = Conectando…
link-reconnecting = Reconectando…
link-down = Fora do ar
dismiss = Dispensar
help-button = Ajuda
help-tooltip = Atalhos, configuração e atualizações (F1)
font-size-tooltip = Tamanho da fonte do terminal
language-tooltip = Idioma da interface
language-system = Automático (sistema)
version-check-tooltip = Verificar atualizações
update-available-short = Atualização disponível

## Ajuda

help-title = Ajuda
help-shortcuts = Atalhos
help-key-palette = Ir para qualquer sessão
help-key-new-session = Nova sessão no servidor atual
help-key-close-tab = Fechar a aba (a sessão continua)
help-key-cycle = Aba anterior / próxima
help-key-copy-paste = Copiar a seleção / colar
help-key-font = Fonte maior, menor, padrão
help-key-help = Abrir e fechar esta ajuda
help-mouse = Arraste para selecionar texto; duplo clique seleciona uma palavra. A roda do mouse rola o histórico do painel. Ctrl+C copia quando há texto selecionado e interrompe o programa quando não há; Ctrl+V cola (Ctrl+Shift+C/V e Shift+Insert também funcionam). Para trocar de painel, clique nele no trilho ou use o prefixo do tmux (com mouse ligado no tmux, o clique no terminal também funciona).
help-config = Servidores salvos em
help-docs = Documentação

## Avisos

toast-save-config-failed = Não foi possível salvar a configuração: { $error }
toast-empty-text = Digite um nome ou comando; nada foi feito.
action-session-created = sessão “{ $name }” criada
action-window-created = janela criada
action-session-renamed = sessão renomeada
action-window-renamed = janela renomeada
action-command-sent = comando enviado
action-session-killed = sessão encerrada
action-window-closed = janela fechada
action-pane-closed = painel fechado
action-pane-split = painel dividido
action-zoom-toggled = painel ampliado ou restaurado
server-removed = servidor “{ $name }” removido
server-now-default = “{ $name }” agora é o servidor padrão
server-added = servidor “{ $name }” adicionado
server-updated = servidor “{ $name }” atualizado
server-name-taken = Já existe um servidor chamado “{ $name }”.
cf-access-incomplete = O service token do Cloudflare Access precisa do Client ID e do Client Secret.

## Atualizações

update-checking = Verificando atualizações…
update-check-label = Atualizações
update-up-to-date = TmuxLive { $version } é a versão mais recente
update-installed = Atualizado para { $version }. Reabra o TmuxLive para usar.
update-available = Versão { $version } disponível ({ $method }): { $hint }
update-hint-reopen = reabra o TmuxLive
install-deb = pacote .deb (apt)
install-rpm = pacote .rpm (dnf/zypper)
install-arch = pacote do Arch (pacman/AUR)
install-flatpak = Flatpak
install-homebrew = Homebrew
install-standalone = binário independente

## Erros explicados (causa provável e ação)

err-refused = O servidor não respondeu. Veja se o tmuxlive-server e o túnel (ou o proxy) estão rodando na VPS.
err-timeout = O servidor demorou demais para responder. Confira a rede e o túnel.
err-dns = Endereço não encontrado. Confira a URL do servidor.
err-tls = A conexão segura falhou (certificado). Confira a URL e o certificado do proxy ou do túnel.
err-token = Token recusado. Copie de novo o token na VPS: cat ~/.config/tmuxlive/token
err-access-token = O Cloudflare Access recusou o service token. Confira o Client ID, o Client Secret e a policy Service Auth.
err-access-login = Este servidor está protegido pelo Cloudflare Access. Edite o servidor e preencha o service token.
err-old-server = O tmuxlive-server desta VPS é antigo e não tem esta função. Atualize o servidor.

## Erros de conexão e configuração (detalhes)

error-attach-refused = o servidor recusou o terminal ({ $status }): { $body }
error-attach-failed = falha ao abrir o terminal remoto
error-cf-id-invalid = Client ID do Cloudflare Access inválido
error-cf-secret-invalid = Client Secret do Cloudflare Access inválido
error-url-invalid = URL inválida: { $url }
error-url-scheme = A URL deve começar com http:// ou https://
error-no-connection = sem conexão com { $url }
error-ws-url = não foi possível montar a URL do WebSocket
error-server-not-found = Servidor “{ $name }” não encontrado.
error-name-empty = O nome do servidor não pode ser vazio.
error-name-invalid = Nome de servidor inválido: { $name }
error-config-dir = não foi possível descobrir o diretório de configuração
error-config-invalid = arquivo inválido: { $path }
error-config-read = lendo { $path }
error-config-write = gravando { $path }
error-runtime = não foi possível iniciar o runtime

## Rodada 2 da crítica

tab-ended-killed = a sessão “{ $session }” foi encerrada no servidor
tab-ended-detached = “{ $session }” foi desanexada (por outro cliente ou pelo prefixo do tmux); a sessão continua no servidor
tab-closed = Aba fechada · { $session } continua rodando em { $server }
tab-reconnected = { $label } reconectada; nada foi perdido.
tab-typing-paused = O que você digitar agora não chega ao servidor.
default-tooltip = O servidor padrão recebe as sessões novas do Ctrl+Shift+T quando não há aba aberta.
session-offline-tooltip = Servidor fora do ar: a aba abre e conecta quando ele voltar.
warn-http-ack = Entendo que o token trafega aberto nesta conexão
button-save-http = Testar e salvar sem HTTPS
language-auto-short = Auto · { $code }
palette-footer = ↑↓ escolher · Enter abrir · Esc fechar
palette-more = +{ $n } (refine a busca)
help-legend = O traço de conexão
help-key-split = Dividir o painel: lado a lado / em cima e embaixo
help-key-new-window = Nova janela na sessão da aba
help-key-rename = Renomear a sessão da aba
help-key-zoom = Ampliar ou restaurar o painel
help-key-send = Enviar um comando ao painel
help-key-rail = Ir para a lista de servidores (Tab percorre, Enter abre)

button-reopen = Reabrir
field-session-name = Nome (opcional; sem nome, vira “{ $name }”)
save-http-needs-ack = Marque a confirmação acima para salvar uma conexão sem HTTPS.
server-reconnecting-retry = Reconectando · nova tentativa em { $secs } s

link-exposed-short = Sem HTTPS
help-group-sessions = Sessões e abas
help-group-panes = Painéis e janelas
help-group-view = Texto e ajuda
menu-go-tab = Ir para a aba
error-detail-toggle = Clique para ver a mensagem técnica
error-technical = Mensagem técnica: { $detail }

## IA

ai-button = IA
ai-button-on = IA · ativada
ai-button-tooltip = Configurações de IA
ai-settings-title = Configurações de IA
ai-settings-intro = A IA roda no app, nunca no servidor, e vem desligada por padrão. O provedor local funciona offline e não envia nada para lugar nenhum.
ai-enable = Ativar IA
ai-provider = Provedor
ai-provider-local = Local (offline)
ai-provider-ollama = Ollama (local)
ai-provider-openai = OpenAI
ai-provider-anthropic = Anthropic
ai-endpoint = URL do endpoint
ai-endpoint-hint = A URL do endpoint do provedor, ex.: https://example.com/v1
ai-api-key = Chave de API
ai-api-key-hint = Guardada no keyring do sistema, nunca no arquivo de config
ai-api-key-saved = Chave de API salva
ai-api-key-clear = Apagar chave
ai-api-key-cleared = Chave de API apagada
ai-key-save-failed = Não foi possível salvar a chave de API
ai-fetch-models = Buscar modelos
ai-models-fetching = Buscando modelos…
ai-model = Modelo (opcional)
ai-model-hint = Nome do modelo para o provedor
ai-model-select = Modelo
diagnosis-explanation = Explicação da IA
ai-redact = Redigir com rigor (esconder também texto que não parece segredo)
ai-redact-help = Segredos são sempre redigidos antes de chegarem ao provedor, mesmo com isto desligado.
ai-max-capture = Máximo de caracteres da captura
ai-max-capture-hint = Quanto da saída do terminal vai para o provedor, no máximo
ai-saved = Configurações de IA salvas
button-save = Salvar

## Copiloto

copilot-title = Copiloto
copilot-toggle = Copiloto
copilot-toggle-tooltip = Mostrar ou esconder o painel do copiloto
copilot-question-hint = Pergunte sobre este terminal, ou um objetivo para um comando…
copilot-explain = Explicar
copilot-suggest = Sugerir um comando
copilot-busy = Pensando…
copilot-need-goal = Digite um objetivo primeiro, ex.: “rodar os testes que falharam”.
copilot-proposed = Comando proposto
copilot-risk-safe = Seguro
copilot-risk-needs-confirmation = Precisa de confirmação
copilot-risk-destructive = Destrutivo — confira antes de aprovar
copilot-approve-send = Aprovar e enviar
copilot-dismiss = Descartar

## Diagnóstico

diagnosis-title = Diagnóstico
diagnosis-toggle = Diagnosticar
diagnosis-toggle-tooltip = Diagnosticar o painel ativo
diagnosis-run = Diagnosticar novamente
diagnosis-busy = Diagnosticando…
diagnosis-none = Nenhum problema encontrado no painel ativo.
diagnosis-findings = { $count ->
        [one] 1 problema encontrado
       *[other] { $count } problemas encontrados
    }
diagnosis-next-step = Próximo passo sugerido
diagnosis-kind-oom = Sem memória
diagnosis-kind-disk-full = Disco cheio
diagnosis-kind-service-failed = Falha ao iniciar o serviço
diagnosis-kind-port-in-use = Porta já em uso
diagnosis-kind-cert-expired = Certificado expirado
diagnosis-kind-generic = Erro na saída
## Busca semântica

search-toggle = Buscar
search-toggle-tooltip = Buscar nas capturas dos painéis de todos os servidores e sessões
search-title = Buscar nos painéis
search-hint = O que você procura? ex.: “testes falhando”
search-indexing = Indexando painéis…
search-indexed = { $n } { $n ->
        [one] painel indexado
       *[other] painéis indexados
    }
search-reindex = Reindexar
search-empty-query = Digite acima para buscar nas capturas indexadas.
search-no-results = Nenhum painel corresponde a essa busca.
search-footer = ↑↓ escolher · Enter abrir · Esc fechar
help-key-search = Buscar nas capturas dos painéis

## Watchdog

watchdog-title = Alertas do watchdog
watchdog-toggle = Alertas
watchdog-toggle-count = Alertas ({ $n })
watchdog-toggle-tooltip = Ver alertas do watchdog
watchdog-status = { $n ->
        [one] 1 alerta
       *[other] { $n } alertas
    }
watchdog-checking = Verificando os terminais abertos…
watchdog-check-now = Verificar agora
watchdog-capture-failed = Não foi possível capturar nenhum painel; o watchdog tentará de novo.
watchdog-empty = Nenhum alerta. O watchdog observa os terminais abertos em busca de erros comuns e os mostra aqui.
watchdog-occurrences = { $n ->
        [one] 1 ocorrência
       *[other] { $n } ocorrências
    }
watchdog-first-seen = Visto pela primeira vez { $when }
watchdog-last-seen = Visto pela última vez { $when }
watchdog-ago-now = agora mesmo
watchdog-ago-mins = { $n ->
        [one] há 1 min
       *[other] há { $n } min
    }
watchdog-ago-hours = { $n ->
        [one] há 1 h
       *[other] há { $n } h
    }
watchdog-open = Abrir sessão
watchdog-dismiss = Dispensar
watchdog-clear-all = Limpar tudo
watchdog-session-gone = A sessão “{ $session }” em { $server } não está mais aberta.
## Comandos em linguagem natural

nl-toggle = Comando
nl-toggle-tooltip = Digite um comando em palavras simples (IA)
nl-title = Comando em palavras simples
nl-hint = Escreva o que você quer em palavras simples, em inglês. Nada executa até você confirmar o plano abaixo.
nl-placeholder = ex.: create a session called deploy on prod
nl-examples = Tente: “create a session called deploy on prod”, “kill session deploy on prod”, “rename session deploy to release on prod”, “list sessions on prod”, “open session deploy on prod”.
nl-unknown = Não entendi. Diga a ação, a sessão e o servidor.
nl-will-run = Isto vai executar:
nl-risk-label = Risco
nl-run = Executar
nl-confirm-kill = Encerrar a sessão “{ $session }” em { $server }
nl-server-unknown = Servidor desconhecido “{ $server }”: adicione-o primeiro.
nl-session-not-found = Sessão “{ $session }” não encontrada em { $server }.
nl-listed = Sessões em { $server } atualizadas
nl-plan-create = Criar a sessão “{ $name }” em { $server }
nl-plan-run-command = rodar “{ $command }” nela
nl-plan-list = Listar as sessões em { $server }
nl-plan-rename = Renomear a sessão “{ $session }” para “{ $new }” em { $server }
nl-plan-kill = Encerrar a sessão “{ $session }” em { $server }
nl-plan-open = Abrir a sessão “{ $session }” em { $server }
nl-plan-send = Enviar “{ $keys }” ao painel { $pane }
help-key-nl-command = Comando em palavras simples (IA)
