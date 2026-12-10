# TmuxLive strings in English.
# Every key here must exist in ../pt-BR/main.ftl (a test checks this).

## Sidebar

sidebar-title = Servers
sidebar-filter = Filter servers and sessions
sidebar-empty = No servers yet.
server-add-tooltip = Add server
server-connecting = Connecting…
server-default-mark = default
server-default-name = server
server-retry = Try now
server-down-retry = Down · retrying in { $secs } s
server-no-sessions = No sessions
button-new-session-tooltip = New session on { $server }
session-open-mark = open
session-tooltip = { $windows ->
        [one] 1 window
       *[other] { $windows } windows
    } · { $panes ->
        [one] 1 pane
       *[other] { $panes } panes
    }
session-windows = { $windows ->
        [one] 1 window
       *[other] { $windows } windows
    }
pane-label = Pane { $index } · { $command }
menu-more = More actions

## Menus

menu-new-session = New session…
menu-refresh = Refresh now
menu-edit = Edit server…
menu-make-default = Make default
menu-remove = Remove server…
menu-open = Open
menu-new-window = New window…
menu-active-pane = Active pane ({ $command })
menu-rename = Rename…
menu-kill-session = Kill session…
menu-close-window = Close window…
menu-close-pane = Close pane…
menu-split-vertical = Split: top and bottom
menu-split-horizontal = Split: side by side
menu-zoom = Zoom or restore pane
menu-send-command = Send command…

## Text prompts

prompt-new-session = New session on { $server }
prompt-new-window = New window
prompt-rename-session = Rename session
prompt-rename-window = Rename window
prompt-send-command = Send a command to { $command }
field-name = Name
field-name-optional = Name (optional)
field-name-hint = generated from the URL
field-command = Command (runs in the pane, as if you typed it and pressed Enter)
button-create-session = Create session
button-create-window = Create window
button-rename = Rename
button-send = Send

## Confirmations

confirm-remove-server-title = Remove server?
confirm-remove-server = “{ $name }” will be removed from this app's list. The server and its sessions are not affected.
button-remove-server = Remove server
confirm-kill-session-title = Kill session?
confirm-kill-session = Kill “{ $name }” on { $server }? { $panes ->
        [one] Its pane and the processes in it will be terminated
       *[other] Its { $panes } panes and the processes in them will be terminated
    } (running: { $commands }). To just leave, close the tab: the session keeps running.
button-kill-session = Kill session
confirm-close-window-title = Close window?
confirm-close-window = Close window “{ $name }” on { $server }? The processes in it will be terminated.
button-close-window = Close window
confirm-close-pane-title = Close pane?
confirm-close-pane = Close the { $command } pane on { $server }? The process in it will be terminated.
button-close-pane = Close pane
button-cancel = Cancel

## Tabs and terminal

tab-close-tooltip = Close tab (the session keeps running on the server)

tab-connecting = Connecting to { $server } · { $session }…
tab-lost = Connection lost. The session is still running on the server.
tab-reconnecting-in = Retrying in { $secs } s.
tab-reconnecting-now = Reconnecting…
button-reconnect-now = Reconnect now
copied = Selection copied
hint-click-terminal = Click the terminal to type

## Central area

open-title = Open a session
open-hint = Ctrl+Shift+P searches every server. Closing a tab does not end the session.
open-none = No sessions on the online servers.
button-new-session-on = New session on { $server }
welcome-title = Connect your first server
welcome-intro = TmuxLive talks to tmuxlive-server on your VPS over HTTPS, without SSH.
welcome-step-install = Install the server on the VPS, as the user who owns the tmux sessions:
welcome-step-expose = Expose it over HTTPS: Cloudflare Tunnel, a reverse proxy or an SSH tunnel. Do not open port 7681 to the internet.
welcome-step-token = Get the access token on the VPS:
button-add-server = Add server
button-copy = Copy
config-error-title = The configuration could not be read
config-error-body = To protect your saved servers, TmuxLive will not write anything until the file is fixed. The previous version is kept in client.toml.bak.
config-locked = The configuration could not be read; nothing was saved.
button-try-again = Try again

## Server dialog

dialog-add-server = Add server
dialog-edit-server = Edit server
field-url = Server URL
field-url-hint = https://tmux.yourdomain.com
field-url-help = The HTTPS address of the server's tunnel or proxy.
warn-http = No HTTPS: anyone on the network can see the token, which grants a shell on the VPS. Use HTTPS, a Cloudflare Tunnel or an SSH tunnel.
field-token = Access token
field-token-help = On the VPS:
button-show = Show
button-hide = Hide
cf-access-section = Cloudflare Access (optional)
cf-access-help = Only if the server sits behind Cloudflare Access with a Service Token.
cf-client-id-hint = Client ID (….access)
cf-client-secret-hint = Client Secret
button-test-save = Test and save
button-save-anyway = Save anyway
details = Details

## Quick switcher

palette-title = Go to a session
palette-hint = Part of a server or session name
palette-empty = No sessions found.

## Status bar

status-servers = { $online } of { $total } { $total ->
        [one] server online
       *[other] servers online
    }
link-secure = Secure connection
link-exposed = No HTTPS: the token travels unencrypted
link-connecting = Connecting…
link-reconnecting = Reconnecting…
link-down = Down
dismiss = Dismiss
help-button = Help
help-tooltip = Shortcuts, configuration and updates (F1)
font-size-tooltip = Terminal font size
language-tooltip = Interface language
language-system = Automatic (system)
version-check-tooltip = Check for updates
update-available-short = Update available

## Help

help-title = Help
help-shortcuts = Shortcuts
help-key-palette = Go to any session
help-key-new-session = New session on the current server
help-key-close-tab = Close the tab (the session keeps running)
help-key-cycle = Previous / next tab
help-key-copy-paste = Copy the selection / paste
help-key-font = Larger, smaller, default font
help-key-help = Open and close this help
help-mouse = Drag to select text; double-click selects a word. The mouse wheel scrolls the pane history. Ctrl+C copies when text is selected and interrupts the program when nothing is; Ctrl+V pastes (Ctrl+Shift+C/V and Shift+Insert also work). To switch panes, click one in the sidebar or use the tmux prefix (with tmux mouse on, clicking in the terminal works too).
help-config = Saved servers in
help-docs = Documentation

## Notices

toast-save-config-failed = Could not save the configuration: { $error }
toast-empty-text = Type a name or command; nothing was done.
action-session-created = session “{ $name }” created
action-window-created = window created
action-session-renamed = session renamed
action-window-renamed = window renamed
action-command-sent = command sent
action-session-killed = session killed
action-window-closed = window closed
action-pane-closed = pane closed
action-pane-split = pane split
action-zoom-toggled = pane zoomed or restored
server-removed = server “{ $name }” removed
server-now-default = “{ $name }” is now the default server
server-added = server “{ $name }” added
server-updated = server “{ $name }” updated
server-name-taken = A server named “{ $name }” already exists.
cf-access-incomplete = The Cloudflare Access service token needs both the Client ID and the Client Secret.

## Updates

update-checking = Checking for updates…
update-check-label = Updates
update-up-to-date = TmuxLive { $version } is the latest version
update-installed = Updated to { $version }. Reopen TmuxLive to use it.
update-available = Version { $version } available ({ $method }): { $hint }
update-hint-reopen = reopen TmuxLive
install-deb = .deb package (apt)
install-rpm = .rpm package (dnf/zypper)
install-arch = Arch package (pacman/AUR)
install-flatpak = Flatpak
install-homebrew = Homebrew
install-standalone = standalone binary

## Explained errors (likely cause and action)

err-refused = The server did not respond. Check that tmuxlive-server and the tunnel (or proxy) are running on the VPS.
err-timeout = The server took too long to respond. Check the network and the tunnel.
err-dns = Address not found. Check the server URL.
err-tls = The secure connection failed (certificate). Check the URL and the proxy or tunnel certificate.
err-token = Token rejected. Copy the token again on the VPS: cat ~/.config/tmuxlive/token
err-access-token = Cloudflare Access rejected the service token. Check the Client ID, the Client Secret and the Service Auth policy.
err-access-login = This server is protected by Cloudflare Access. Edit the server and fill in the service token.
err-old-server = This VPS runs an older tmuxlive-server without this feature. Update the server.

## Connection and configuration errors (details)

error-attach-refused = the server refused the terminal ({ $status }): { $body }
error-attach-failed = could not open the remote terminal
error-cf-id-invalid = invalid Cloudflare Access Client ID
error-cf-secret-invalid = invalid Cloudflare Access Client Secret
error-url-invalid = invalid URL: { $url }
error-url-scheme = The URL must start with http:// or https://
error-no-connection = no connection to { $url }
error-ws-url = could not build the WebSocket URL
error-server-not-found = Server “{ $name }” not found.
error-name-empty = The server name cannot be empty.
error-name-invalid = Invalid server name: { $name }
error-config-dir = could not find the configuration directory
error-config-invalid = invalid file: { $path }
error-config-read = reading { $path }
error-config-write = writing { $path }
error-runtime = could not start the runtime

## Critique round 2

tab-ended-killed = session “{ $session }” was killed on the server
tab-ended-detached = “{ $session }” was detached (by another client or the tmux prefix); the session keeps running on the server
tab-closed = Tab closed · { $session } keeps running on { $server }
tab-reconnected = { $label } reconnected; nothing was lost.
tab-typing-paused = What you type now does not reach the server.
default-tooltip = The default server gets new sessions from Ctrl+Shift+T when no tab is open.
session-offline-tooltip = Server down: the tab opens and connects when it comes back.
warn-http-ack = I understand the token travels unencrypted on this connection
button-save-http = Test and save without HTTPS
language-auto-short = Auto · { $code }
palette-footer = ↑↓ choose · Enter open · Esc close
palette-more = +{ $n } (refine the search)
help-legend = The connection line
help-key-split = Split the pane: side by side / top and bottom
help-key-new-window = New window in the tab's session
help-key-rename = Rename the tab's session
help-key-zoom = Zoom or restore the pane
help-key-send = Send a command to the pane
help-key-rail = Go to the server list (Tab moves, Enter opens)

button-reopen = Reopen
field-session-name = Name (optional; left empty, it becomes “{ $name }”)
save-http-needs-ack = Tick the confirmation above to save a connection without HTTPS.
server-reconnecting-retry = Reconnecting · retrying in { $secs } s

link-exposed-short = No HTTPS
help-group-sessions = Sessions and tabs
help-group-panes = Panes and windows
help-group-view = Text and help
menu-go-tab = Go to tab
error-detail-toggle = Click to see the technical message
error-technical = Technical message: { $detail }

## AI

ai-button = AI
ai-button-on = AI · on
ai-button-tooltip = AI settings
ai-settings-title = AI settings
ai-settings-intro = AI runs in the app, never on the server, and is off by default. The local provider works offline and sends nothing anywhere.
ai-enable = Enable AI
ai-provider = Provider
ai-provider-local = Local (offline)
ai-provider-ollama = Ollama (local)
ai-provider-openai = OpenAI
ai-provider-anthropic = Anthropic
ai-endpoint = Endpoint URL
ai-endpoint-hint = The provider endpoint URL, e.g. https://example.com/v1
ai-api-key = API key
ai-api-key-hint = Stored in the system keyring, never in the config file
ai-api-key-saved = API key saved
ai-api-key-clear = Clear key
ai-api-key-cleared = API key cleared
ai-key-save-failed = Could not save the API key
ai-fetch-models = Fetch models
ai-models-fetching = Fetching models…
ai-model = Model (optional)
ai-model-hint = Model name for the provider
ai-model-select = Model
diagnosis-explanation = AI explanation
ai-redact = Redact aggressively (also hide text that does not look like a secret)
ai-redact-help = Secrets are always redacted before anything reaches a provider, even with this off.
ai-max-capture = Maximum capture characters
ai-max-capture-hint = How much terminal output is sent to the provider, at most
ai-saved = AI settings saved
button-save = Save

## Copilot

copilot-title = Copilot
copilot-toggle = Copilot
copilot-toggle-tooltip = Show or hide the copilot panel
copilot-question-hint = Ask about this terminal, or a goal for a command…
copilot-explain = Explain
copilot-suggest = Suggest a command
copilot-busy = Thinking…
copilot-need-goal = Type a goal first, e.g. “rerun the failing tests”.
copilot-proposed = Proposed command
copilot-risk-safe = Safe
copilot-risk-needs-confirmation = Needs confirmation
copilot-risk-destructive = Destructive — check it before approving
copilot-approve-send = Approve and send
copilot-dismiss = Dismiss

## Diagnosis

diagnosis-title = Diagnosis
diagnosis-toggle = Diagnose
diagnosis-toggle-tooltip = Diagnose the active pane
diagnosis-run = Diagnose again
diagnosis-busy = Diagnosing…
diagnosis-none = No problems found in the active pane.
diagnosis-findings = { $count ->
        [one] 1 problem found
       *[other] { $count } problems found
    }
diagnosis-next-step = Suggested next step
diagnosis-kind-oom = Out of memory
diagnosis-kind-disk-full = Disk full
diagnosis-kind-service-failed = Service failed to start
diagnosis-kind-port-in-use = Port already in use
diagnosis-kind-cert-expired = Certificate expired
diagnosis-kind-generic = Error in output
## Semantic search

search-toggle = Search
search-toggle-tooltip = Search pane captures across servers and sessions
search-title = Search panes
search-hint = What are you looking for? e.g. “failing tests”
search-indexing = Indexing panes…
search-indexed = Indexed { $n } { $n ->
        [one] pane
       *[other] panes
    }
search-reindex = Re-index
search-empty-query = Type above to search the indexed pane captures.
search-no-results = No pane matches that search.
search-footer = ↑↓ choose · Enter open · Esc close
help-key-search = Search pane captures

## Watchdog

watchdog-title = Watchdog alerts
watchdog-toggle = Alerts
watchdog-toggle-count = Alerts ({ $n })
watchdog-toggle-tooltip = Show watchdog alerts
watchdog-status = { $n ->
        [one] 1 alert
       *[other] { $n } alerts
    }
watchdog-checking = Checking the open terminals…
watchdog-check-now = Check now
watchdog-capture-failed = Could not capture any pane; the watchdog will retry.
watchdog-empty = No alerts. The watchdog watches the open terminals for common errors and reports them here.
watchdog-occurrences = { $n ->
        [one] 1 occurrence
       *[other] { $n } occurrences
    }
watchdog-first-seen = First seen { $when }
watchdog-last-seen = Last seen { $when }
watchdog-ago-now = just now
watchdog-ago-mins = { $n ->
        [one] 1 min ago
       *[other] { $n } min ago
    }
watchdog-ago-hours = { $n ->
        [one] 1 h ago
       *[other] { $n } h ago
    }
watchdog-open = Open session
watchdog-dismiss = Dismiss
watchdog-clear-all = Clear all
watchdog-session-gone = Session “{ $session }” on { $server } is no longer open.
## Natural-language commands

nl-toggle = Command
nl-toggle-tooltip = Type a command in plain words (AI)
nl-title = Command in plain words
nl-hint = Type what you want in plain words. Nothing runs until you confirm the plan below.
nl-placeholder = e.g. create a session called deploy on prod
nl-examples = Try: “create a session called deploy on prod”, “kill session deploy on prod”, “rename session deploy to release on prod”, “list sessions on prod”, “open session deploy on prod”.
nl-unknown = I couldn't understand that. Name the action, the session and the server.
nl-will-run = This will run:
nl-risk-label = Risk
nl-run = Run
nl-confirm-kill = Kill session “{ $session }” on { $server }
nl-server-unknown = Unknown server “{ $server }”: add it first.
nl-session-not-found = Session “{ $session }” not found on { $server }.
nl-listed = Sessions on { $server } refreshed
nl-plan-create = Create session “{ $name }” on { $server }
nl-plan-run-command = run “{ $command }” in it
nl-plan-list = List sessions on { $server }
nl-plan-rename = Rename session “{ $session }” to “{ $new }” on { $server }
nl-plan-kill = Kill session “{ $session }” on { $server }
nl-plan-open = Open session “{ $session }” on { $server }
nl-plan-send = Send “{ $keys }” to pane { $pane }
help-key-nl-command = Command in plain words (AI)
