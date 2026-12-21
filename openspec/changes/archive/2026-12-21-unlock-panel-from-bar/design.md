# Design

## Context

Motivação em `proposal.md`. O que existe hoje:

- **Painel:** `omapasswd-gui --prompt <id>` já desce da barra como superfície layer-shell (`main.cpp`, `panelMode`), com `PromptPanel` e `UnlockView` em modo `embedded`. O namespace é `omapasswd`.
- **Roteamento:** `Prompts::ask` (`daemon/prompts.rs`) só inicia o painel quando `gui_connections == 0`. Com qualquer GUI conectada, manda o evento `prompt`. O app na bandeja mantém uma conexão, e nada em `main.cpp` ou `Main.qml` mostra a janela quando o evento chega. Daí o pedido perdido.
- **Ícone:** `trayUnlock` emite `showWindowRequested` (`tray.cpp`).
- **Servidor do daemon:** `server.rs::handle` atende uma chamada por vez em cada conexão, e durante a chamada não entrega eventos.
- **Fora do Wayland:** o `--prompt` abre a janela de 1168×720. `platformName() == "wayland"` também é verdade no GNOME, que não tem layer-shell.
- **Prazo:** o daemon desiste em 90 s, mas não avisa o painel, que fica aberto.
- **Partida medida** em 2026-12-21, com a 0.8.0 instalada, `--prompt` com id inexistente e tela offscreen: em geral 0,5 a 1,5 s. Duas execuções levaram 8,5 s e mais de 10 s, sem causa confirmada. O daemon, sondado depois, respondeu em até 3 ms.

## Goals / Non-Goals

**Goals:**
- Um só caminho para destravar, da bandeja, da extensão, do terminal e do SSH.
- Reusar o painel e os componentes atuais.

**Non-Goals:**
- Mudar o roteamento de `cli.approve`, `ssh.sign` e `passkey.verify`.
- Manter um painel pré-carregado para abrir mais rápido.

## Decisions

### 1. Painel em processo próprio, não plugin do shell

O painel continua no `omapasswd-gui --prompt`. Um plugin do Omarchy ficaria mais próximo da barra, mas a senha mestra passaria pelo processo do shell, sem sandbox e com plugins de terceiros, e seria preciso alterar o `shell.json` do usuário. Uma segunda janela no processo da bandeja abriria mais rápido, mas não serviria com o app fechado e criaria dois caminhos.

### 2. Pedido de destravar sempre abre o painel

Para `kind == "unlock"`, `Prompts` ignora `gui_connections` e sempre executa `launch_command`. O evento `prompt` não é emitido para esse tipo, e `prompt.pending` o omite. O `Backend` da janela principal e do acesso rápido descarta `unlock` se ele chegar. Os outros tipos seguem como estão.

### 3. `unlock.show` para a bandeja

A bandeja não pode chamar `unlock.prompt` na conexão da janela: a chamada espera até 90 s e, nesse tempo, a conexão não recebe eventos nem respostas. O método novo `unlock.show` abre (ou reaproveita) o painel com `requested_by: "gui"` e responde na hora:

- `{"locked": false}` se o cofre já está destravado;
- `{"shown": true}` se o painel foi iniciado ou já estava aberto;
- erro se o comando não pôde ser iniciado.

Só o papel `gui` pode chamá-lo: ele não entra nas listas `CLI` e `NATIVE_HOST` de `roles.rs`. Isso limita o que a extensão e o terminal pedem, mas não é proteção contra um processo do mesmo usuário (decisão 4). No erro, sem resposta em 3 s ou com `accountCount == 0`, a bandeja emite `showWindowRequested`, como hoje. Método desconhecido (daemon antigo) é tratado como qualquer outro erro.

### 4. Um pedido, vários interessados

O pedido de destravar pendente guarda uma lista de esperas em vez de uma só. O estado dele:

| Situação ao chegar outro pedido | Ação |
|---|---|
| Nenhum pendente | cria e inicia o painel |
| Pendente, painel já conectado | junta-se e emite `prompt_focus {id}` |
| Pendente, sem painel, última partida há menos de 15 s | junta-se |
| Pendente, sem painel, última partida há 15 s ou mais | junta-se e inicia o painel de novo com o mesmo id; a contagem dos 15 s recomeça |

- **Prazo:** 90 s contados do primeiro pedido, iguais para todos, sem renovação. Se renovasse, um programa pedindo em laço manteria o painel na tela para sempre. Os dois tempos são campos de `Prompts`, com os valores padrão em constantes, e os testes criam `Prompts` com valores curtos.
- **Painel conectado** é a conexão que chamou `prompt.get` com esse id. Antes disso, conta como sem painel. `server.rs` guarda o id na conexão. Vale a primeira que chamar: outra que peça o mesmo id recebe `NOT_FOUND`, e um painel duplicado se fecha sozinho, seja o da primeira partida ou o da segunda.
- **O id não é credencial.** Ele aparece no `ps` do próprio usuário. Outro processo do mesmo usuário pode tomar o pedido ou negá-lo, mas não obtém a senha, e aprovar não destrava nada: `unlock.prompt` confere a sessão depois da resposta. O socket já autoriza por UID, e esse processo já poderia se declarar `gui`. O caso "Malware com o mesmo UID" do `docs/threat-model.md` não muda.
- **Conexão encerrada** sem resposta conta como negada. Um painel morto não prende o próximo pedido. Se ele morreu com o `unlock` já enviado, `server.rs` termina a chamada antes de notar a conexão fechada. O desbloqueio aprova o pedido primeiro, e a negação não acha mais nada pendente.
- **Quem pediu desistiu** (o navegador fechou): o daemon não nota, como hoje, e o painel segue até a resposta ou o prazo. Destravar continua útil para o resto.
- **Fim do pedido** por resposta, prazo ou cofre destravado emite `prompt_closed {id}`. O painel fecha ao recebê-lo, ou quando a chamada de desbloqueio em andamento terminar.
- **Cofre destravado:** os três pontos de `session.rs` que emitem `unlocked` passam a aprovar o pedido pendente: `finish_unlock` (senha mestra e chave de segurança), `unlock_quick` e `open_new` (cadastro e primeiro acesso). Assim, destravar pela janela principal ou pelo terminal também atende a extensão.
- **Título:** vale o `requested_by` do primeiro pedido.

A alternativa, um painel por pedido, empilharia cartões iguais no mesmo lugar.

### 5. Teclado: foco ao abrir, sem prender o resto

O painel precisa do foco ao aparecer e não pode ficar em modo exclusivo, que no Hyprland desvia também os cliques de todos os monitores. O caminho depende do compositor, conforme o que foi medido na implementação:

- **Hyprland:** o painel nasce com `KeyboardInteractivityOnDemand`, e o Hyprland lhe dá o foco quando ele aparece. O plano original, exclusivo e depois sob demanda como no `KeyboardPanel` do Omarchy, não serve: na troca, o Hyprland devolve o foco à janela sob o ponteiro. O Omarchy não sofre com isso porque a superfície dele cobre a tela inteira. `prompt_focus` esconde e mostra a superfície para recuperar o foco.
- **Outros (medido no Sway):** o painel abre com `KeyboardInteractivityExclusive` e passa a `OnDemand` 300 ms depois de a janela ficar ativa, ou em 1 s se ela não ficar. O foco se mantém. `prompt_focus` repete o ciclo.

O ciclo fica num objeto próprio, que recebe "abriu", "ficou ativa" e "foco pedido" e diz o modo do teclado, para ser testado sem compositor. Nos dois casos a janela do polkit pode receber o teclado no desbloqueio rápido.

O painel de destravar não fecha ao perder o foco, ao contrário do acesso rápido: perderia a senha digitada e fecharia sob o polkit. Os outros pedidos continuam exclusivos.

### 6. Descer da barra

Os dois primeiros itens valem só para `--prompt`; o acesso rápido fica como está.

- `setWantsToBeOnActiveScreen(true)` deixa o compositor escolher o monitor em uso. Sem isso, vale o monitor que o Qt atribui à janela.
- A margem de 8 px sai da superfície e entra no conteúdo, com `margins` 0. A superfície encosta na barra, e o cartão surge da borda dela em vez de 8 px abaixo.
- `Theme` passa a ler `animations:enabled` no `hyprctl --batch` que já faz. Com as animações desligadas, `Main.qml` usa duração 0, também no acesso rápido, que usa a mesma animação. Fora do Hyprland, as animações ficam ligadas.
- A zona exclusiva continua 0, que respeita a barra sem reservar espaço.
- A regra de blur continua opcional e manual. Sem ela, vale a tinta mais forte que já existe.

### 7. Detecção de layer-shell e modal

`main.cpp` consulta o registro do Wayland por `zwlr_layer_shell_v1`, numa fila própria sobre o `wl_display` do Qt (`QNativeInterface::QWaylandApplication`). O `LayerShellQt` não expõe essa informação. Usa a `wayland-client`, que o Qt já carrega: `LIBS += -lwayland-client` e `wayland` em `depends`.

| Ambiente | `--prompt` | `--quick` |
|---|---|---|
| Wayland com layer-shell | painel | painel |
| Wayland sem layer-shell, X11, `OMAPASSWD_NO_PANEL=1` | modal | janela comum, como hoje |

O modal usa o mesmo conteúdo compacto do painel, numa janela `Qt.Dialog | Qt.WindowStaysOnTopHint` de 480 px, com a altura do conteúdo, centrada e sem animação. Vale para todos os `--prompt`, que usam o mesmo componente. No Wayland, ficar acima, centrar e tomar o foco dependem do compositor.

Se a consulta falhar, vale "sem layer-shell": um modal à toa ainda atende o pedido, e um painel que o compositor recusa não aparece. A consulta é uma ida e volta ao compositor, sem prazo próprio, porque um compositor que não responde já trava a abertura do Qt.

`OMAPASSWD_NO_PANEL=1` já existe e está no README. Só muda o que o `--prompt` abre com ela.

A decisão fica numa função pura (`plataforma`, `temLayerShell`, `variável` → modo), testável sem compositor.

### 8. Textos por origem

| `requested_by` | Título | Botão de recusa |
|---|---|---|
| `gui` | Cofre travado | Cancelar |
| `native-host` | A extensão do navegador pediu para destravar o cofre | Negar |
| `cli` | O terminal pediu para destravar o cofre | Negar |
| `ssh` | Uma conexão SSH pediu para destravar o cofre | Negar |
| outro | Um programa pediu para destravar o cofre | Negar |

Sem conta no dispositivo, o painel troca os campos por "Entre numa conta para usar o omapasswd" e o botão "Abrir o omapasswd", que inicia `omapasswd-gui` e nega o pedido.

### 9. Mostrar antes do status

Em modo `--prompt`, o `Backend` chama `prompt.get` antes de `status`. O `status` espera a trava da sessão, que o sync segura durante a rede. O painel aparece com a senha mestra, e os outros métodos entram quando o `status` chega.

## Risks / Trade-offs

- [O processo leva de 0,5 a 1,5 s para abrir, com picos vistos de 8 a 10 s] → `prompt.get` primeiro (decisão 9), o segundo clique não duplica o painel (decisão 4), e a tarefa 4.1 mede a partida real. Se passar do limite do `INTENT.md`, a causa é procurada e o resultado vai ao usuário, que decide entre corrigir nesta change ou aceitar.
- [No GNOME, a janela pode abrir sem foco, só com um aviso] → limite do compositor, anotado no manual.
- [No Hyprland com o foco seguindo o ponteiro, que é o padrão, mover o mouse sobre outra janela leva o teclado para ela, e o resto da senha iria para lá] → é a consequência de não prender o teclado. O painel continua aberto, e passar o ponteiro sobre ele devolve o foco. O manual explica.
- [O painel fica aberto sob a tela de bloqueio] → não recebe teclado ali e fecha pelo prazo.
- [Sem um compositor Wayland sem layer-shell à mão, esse caso só é testado pela função de decisão] → o modal em si é verificado no X11 (XWayland).
- [App antigo aberto depois de atualizar o pacote] → o daemon novo não depende dele para abrir o painel. Só o "Destravar" do menu antigo segue abrindo a janela até o app reiniciar.

## Migration Plan

Sem dados a migrar. O pacote atualiza o app e o daemon juntos, e o usuário reinicia o serviço, como o `post_upgrade` já pede. Com daemon antigo e painel novo, `prompt.get` funciona como hoje. Com daemon antigo e app novo na bandeja, `unlock.show` falha e a bandeja abre a janela principal, o comportamento atual. Para voltar, basta instalar a versão anterior.
