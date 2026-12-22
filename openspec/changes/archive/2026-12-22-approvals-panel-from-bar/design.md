# Design

## Context

Motivação em `proposal.md`. O que existe hoje, depois da change `unlock-panel-from-bar`:

- **Roteamento:** `Prompts` (`daemon/prompts.rs`) tem dois caminhos. `request_unlock` sempre inicia `omapasswd-gui --prompt <id>`. `ask`, usado por `cli.approve` (`session.rs`) e `ssh.sign` (`ssh_agent.rs`), só inicia o painel quando `gui_connections == 0`; com qualquer GUI conectada, emite o evento `prompt`. O app na bandeja mantém uma conexão.
- **App:** `--prompt` já mostra as aprovações no painel e no modal, mas no modo de teclado exclusivo, que no Hyprland desvia também os cliques. A janela principal e o acesso rápido mostram o evento `prompt` num cartão por cima do conteúdo, com fila própria em `Backend`.
- **Conexão:** `claim` e `disconnected` ligam o pedido de destravar à conexão do painel. As aprovações não têm isso: um painel morto deixa quem pediu esperando 90 s.
- **Trava:** `Daemon::lock` limpa as aprovações lembradas, mas não as pendentes. `sign` guarda uma cópia da chave antes de perguntar, então hoje aprovar depois de o cofre travar ainda assina.
- **Passkey:** `reverify` usa `pkcheck` e não passa por `Prompts`. Nenhum código do daemon emite `passkey.verify`; o ramo só existe em `PromptPanel.qml` e nos testes.
- **Conexão de quem pediu:** `server.rs::handle` e `ssh_agent.rs::handle` esperam a resposta sem olhar o socket, e não notam que o cliente saiu.

## Goals / Non-Goals

**Goals:**
- Um só caminho para todo pedido, com o ciclo de vida no daemon.
- Reusar o painel, o modal e o protocolo `prompt.get` / `prompt.answer` / `prompt_closed`.

**Non-Goals:**
- Um painel que mostre vários pedidos numa lista.
- Reaproveitar o mesmo processo entre pedidos.
- Autenticar quem responde além do UID (ver Risks).

## Decisions

### 1. Aprovações sempre abrem o painel

`ask` deixa de olhar `gui_connections` e sempre executa o comando do painel. Somem o evento `prompt`, o método `prompt.pending`, `gui_connections`, e no app a fila de `Backend`, o cartão e o escurecimento da janela principal.

A alternativa era a janela principal responder quando está visível e o painel nos outros casos. O daemon teria de saber se a janela está visível, em qual workspace e se alguém olha para ela, e erraria de novo do mesmo jeito.

### 2. Fila no daemon, um processo por pedido

`Inner.pending` vira uma fila (`VecDeque<Approval>`). Só a cabeça tem painel. Cada `Approval` guarda o pedido, o canal de resposta, o grupo (decisão 3), a conexão do painel e a hora da partida.

| Evento | Ação |
|---|---|
| Chega um pedido, fila vazia | entra e inicia o painel |
| Chega um pedido, fila com 1 a 15 | entra no fim |
| Chega um pedido, fila com 16 | recusa na hora: o CLI recebe `DENIED` com "há pedidos de aprovação demais esperando resposta", e o agente SSH responde falha e registra o motivo no log |
| Resposta, prazo, desistência ou queda do painel da cabeça | encerra o pedido e inicia o painel do próximo |
| Desistência de quem está no meio da fila | sai em silêncio |
| O comando do painel não inicia | erro para aquele pedido e segue para o próximo |
| Cofre trava | recusa todos (decisão 4) |

- **Encerrar** a cabeça emite `prompt_closed {id}`, e o painel que ainda estiver aberto fecha. Um painel que ainda não conectou não recebe o evento, mas o `prompt.get` dele volta `NOT_FOUND`, e ele sai sem ter aparecido, porque a superfície só é mostrada com o pedido em mãos.
- **Quem chega primeiro vence:** resposta, prazo, desistência, queda e trava retiram a cabeça sob a mesma trava. O segundo evento não acha nada e não tem efeito. Se a resposta vence a desistência, a permissão é gravada: o usuário a deu.
- **O limite de 16** conta só as aprovações. O pedido de destravar é um só e fica fora da fila.
- **Prazo:** 90 s a partir da partida do painel. Contar da chegada faria um pedido aparecer já perto de expirar. A espera máxima é de 16 × 90 s, e só acontece sem ninguém para responder. O tempo é um campo de `Prompts`, como `unlock_timeout`, para os testes.
- **Painel que não conecta:** um pedido novo que chega com a cabeça sem painel conectado há 15 s ou mais inicia o painel dela de novo, com o mesmo id, como no de destravar. O prazo não recomeça. Antes dos 15 s, o pedido novo só entra na fila.
- **Limite de 16:** evita que um programa em laço acumule pedidos sem fim. É folgado para `git fetch` em paralelo.
- **`claim` e `disconnected`** passam a valer para a cabeça. Painel conectado é a conexão que chamou `prompt.get` com o id dela, e só essa conexão pode responder à aprovação: `prompt.answer` recebe a conexão de `server.rs`, e de qualquer outra devolve `delivered: false`. `prompt.get` de um id que está na fila mas não é a cabeça recebe `NOT_FOUND`, e `prompt.answer` também não o alcança: nada é aprovado sem ter ido para a tela.
- **Dois painéis nunca se cruzam:** um pedido de destravar só existe com o cofre travado, e uma aprovação só com ele destravado (decisão 4). Se o cofre trava com o painel de aprovação ainda iniciando, ele encontra `NOT_FOUND` e não aparece. Na troca normal, um sobe (170 ms) enquanto o outro ainda está iniciando (cerca de 0,5 s).

Manter o mesmo processo e trocar o conteúdo evitaria o meio segundo entre pedidos, mas traria de volta uma fila no app e um cartão que muda sob o ponteiro. A pausa ajuda a perceber que é outro pedido.

### 3. Grupos: uma permissão atende os iguais

Cada pedido leva um grupo opcional, calculado no daemon e nunca enviado ao painel:

| Pedido | Grupo | A resposta vale para o grupo quando |
|---|---|---|
| `cli.approve` | o `TerminalId` | sempre, permitir ou negar |
| `cli.approve` sem terminal identificado | nenhum | nunca |
| `ssh.sign` | chave, host e terminal, os mesmos de `ssh_approvals` | permitir com `remember` |
| `ssh.sign` encaminhado ou sem terminal | nenhum | nunca |

Ao encerrar a cabeça, o daemon entrega a mesma resposta aos pedidos do grupo que estão na fila, na mesma trava. Negar uma assinatura não nega as outras: cada uma pode ser de um programa diferente. Prazo esgotado, desistência e queda do painel valem só para a cabeça.

Um pedido igual que chega logo depois da resposta, antes de a permissão ser gravada, ainda pergunta de novo, no CLI e no SSH. É raro e seguro. A recusa não é lembrada: um comando posterior do mesmo terminal pergunta outra vez, como hoje.

O grupo não alarga o que uma aprovação já cobre. `TerminalId` é o mesmo identificador de `cli_approvals`: sessão, TTY e hora de início do líder, que resiste à reutilização de PID. Outro usuário não passa do UID, e um processo em segundo plano da mesma sessão de terminal já é coberto pela aprovação de hoje.

### 4. Travar recusa o que está pendente

- `Daemon::lock` chama `prompts.cancel_approvals()` com a sessão presa, e todos recebem a recusa.
- `ask` registra o pedido com a sessão presa e recusa se o cofre já estiver travado, como `ask_unlock` faz. Assim nenhum pedido entra depois da limpeza.
- Depois da resposta, `approve_terminal` e `sign` prendem a sessão de novo e conferem `locked()` antes de gravar a aprovação. `sign` também confere antes de assinar, porque a cópia da chave sobrevive à trava. O caso "travou e destravou nesse intervalo" é coberto por um campo novo em `Session`, `lock_epoch: u64`, que `lock` incrementa. `ask` o lê ao registrar e o devolve com a resposta. A conferência é uma função só, `still_granted(&Session, epoch)`, testável sem depender de tempo.
- Um pedido que estava na fila quando o cofre travou já foi recusado por `cancel_approvals`; ele não sobrevive a um novo desbloqueio.

### 5. Quem pediu desistiu

Enquanto espera uma aprovação, o daemon confere a cada 500 ms se o socket de quem pediu foi fechado, com `poll` e `POLLHUP`, sem bloquear e sem ler dados. Conferido num par de sockets Unix no Linux: `POLLHUP` só aparece com a conexão fechada de vez. Dados à espera e um cliente que fechou só a escrita não contam como desistência; `POLLRDHUP` contaria este último. Se foi, o pedido é encerrado e o futuro de `ask` é descartado. Vale só para a espera da aprovação: cancelar qualquer método na queda da conexão quebraria o desbloqueio cujo painel morre depois de enviar a senha.

`ask` recebe o descritor do socket de quem chamou, vindo de `server.rs` e `ssh_agent.rs`. Um guarda no futuro retira o pedido se ele for descartado por outro motivo. Um `select!` com leitura consumiria dados do protocolo.

### 6. Teclado: mesmo modo do painel de destravar

O ramo `unlock` de `main.cpp` passa a valer para todo `--prompt`: sob demanda no Hyprland, e exclusivo e depois sob demanda nos outros. O modo exclusivo permanente contraria "Aberto, MUST NOT impedir o uso de outras janelas", da spec atual.

O painel recebe o foco ao aparecer, e as teclas em andamento vão para ele. Por isso, em `PromptPanel.qml`:

- nenhum botão recebe o foco inicial, e não há ação padrão para Enter;
- a ordem do Tab é Negar, Permitir até travar, Permitir;
- os botões de permitir têm `enabled: armed`, e `armed` liga 500 ms depois de o cartão ficar visível, com o relógio reiniciado a cada pedido. O tempo da animação (240 ms) está incluído;
- Negar e Esc funcionam desde o início: errar para esse lado é seguro.

"À vista" é a janela visível (`Window.visible`) com o pedido em mãos, igual no painel, no modal e sem animação. Depois dos 500 ms, quem continua digitando segue sem aprovar: espaço e Enter não têm botão escolhido, e o primeiro Tab leva ao Negar.

Rótulos atuais, que não mudam: "Permitir" no terminal; "Permitir uma vez" e "Permitir até travar" no SSH.

### 7. Sai o `passkey.verify`

O ramo com senha mestra em `PromptPanel.qml`, os textos e os testes dele são removidos. Se um dia for enviado, um tipo desconhecido cai no título genérico já existente. A spec de `passkey-provider` passa a dizer que a verificação é pela autenticação do sistema.

## Risks / Trade-offs

- [Um programa em laço pede sem parar, e a cada recusa aparece outro painel] → já é possível hoje. Travar o cofre recusa tudo de uma vez, e o manual diz isso.
- [Um processo do mesmo usuário responde pelo socket ou simula cliques] → não muda. Está em "Malware com o mesmo UID" no `docs/threat-model.md`, que troca "aprovação na GUI" por "aprovação no painel".
- [Com a janela principal aberta, a aprovação demora cerca de meio segundo a mais] → em troca, ela aparece sempre no mesmo lugar.
- [No Hyprland com foco seguindo o ponteiro, passar o mouse em outra janela tira o teclado do painel] → aqui não há senha em jogo; os botões seguem clicáveis.
- [Sem sessão gráfica, como num acesso remoto, o painel não abre e o pedido expira em 90 s] → igual a hoje.
- [App antigo aberto depois de atualizar] → o daemon novo não depende dele. App novo com daemon antigo só acontece se o usuário reiniciar o app e não o serviço: o daemon manda o evento `prompt`, que o app ignora, e a aprovação expira em 90 s, como hoje com o app na bandeja. O `post_upgrade` já manda reiniciar o serviço, e o manual ganha uma linha em solução de problemas. Manter o caminho antigo no app só para esse intervalo não compensa.

## Migration Plan

Sem dados a migrar. O pacote atualiza app e daemon juntos; o usuário reinicia o serviço e o app. Para voltar, instala-se a versão anterior.
