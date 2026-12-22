---
change: approvals-panel-from-bar
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-21

- [x] **[importante]** (desktop-app, design 6) Quem continua digitando depois dos 500 ms pode aprovar? E um Esc acidental recusa?
  - Elephant: não aprova, porque não há botão escolhido e o primeiro Tab leva ao Negar. O Esc acidental recusa, e isso é aceito. Artefatos atualizados: `INTENT.md` (critérios), `design.md` (decisão 6).
- [x] **[importante]** (INTENT, tasks) Uma resposta mandada antes de o painel aparecer conta como "mostrado"?
  - Elephant: agora não. Só a conexão que buscou o pedido com `prompt.get` pode responder à aprovação. Um processo do mesmo usuário ainda pode se passar pelo painel, limite já aceito. Artefatos atualizados: `design.md` (decisão 2), `tasks.md` (1.1).
- [x] **[importante]** (design 3, cli) Depois de negar, o que acontece com um novo comando do mesmo terminal? E com um que chega antes de a aprovação ser gravada?
  - Elephant: nos dois casos pergunta de novo, no CLI e no SSH. A recusa não é lembrada, como hoje. Artefatos atualizados: `design.md` (decisão 3), `specs/cli/spec.md`, `tasks.md` (1.2).
- [x] **[importante]** (desktop-app, design 2) O painel que ainda não conectou fica órfão se o pedido é encerrado?
  - Elephant: não. O `prompt.get` dele volta `NOT_FOUND`, e ele sai sem aparecer. Artefatos atualizados: `design.md` (decisão 2), `specs/desktop-app/spec.md` (cenário novo).
- [x] **[menor]** (proposal, passkey-provider) A parte de passkey é escopo pedido ou extra?
  - Elephant: é correção. A spec atual diz que esse pedido desce da barra, o que nunca ocorreu, e o código do ramo não tem uso. O comportamento não muda. Artefato atualizado: `INTENT.md` (premissas).
- [x] **[menor]** (ssh-agent) Travar e destravar entre a resposta e o uso não tem cenário.
  - Elephant: ganhou um. Artefato atualizado: `specs/ssh-agent/spec.md`.
- [x] **[importante]** (tasks 1.1) O que acontece com um pedido novo antes dos 15 s, e o que é "painel conectado"?
  - Elephant: só entra na fila; conectado é ter chamado `prompt.get` com o id. Artefatos atualizados: `design.md` (decisão 2), `tasks.md` (1.1).
- [x] **[importante]** (tasks 1.4) Como o limite de 2 s se liga aos 500 ms, e quem vence a corrida entre resposta e desistência?
  - Elephant: 500 ms é o intervalo da conferência, e o resto é folga. Vence quem retirar a cabeça primeiro, sob a mesma trava. Artefatos atualizados: `design.md` (decisão 2), `tasks.md` (1.4).
- [x] **[importante]** (tasks 2.3) O modo de teclado só é verificado no Hyprland?
  - Elephant: o ciclo dos outros compositores já tem teste de unidade e não muda; o modal não usa layer-shell. Artefato atualizado: `tasks.md` (2.3).
- [x] **[importante]** (design 4, tasks 1.3) `lock_epoch` não aparece nas tarefas, e o teste do intervalo não é determinístico.
  - Elephant: o contador e a função `still_granted` entraram na tarefa, com teste de unidade que não depende de tempo. Artefatos atualizados: `design.md` (decisão 4), `tasks.md` (1.3).
- [x] **[importante]** (desktop-app, design 6) O Negar funciona antes dos 500 ms, e quais são os rótulos reais?
  - Elephant: funciona. Os rótulos vêm de `pt-BR.json` e não mudam. O título na spec do CLI foi igualado ao do app. Artefatos atualizados: `design.md` (decisão 6), `specs/desktop-app/spec.md`, `specs/cli/spec.md`, `tasks.md` (2.2).
- [x] **[menor]** (tasks 3.1 g) Como se confere que `passkey.verify` saiu e que nada o emite?
  - Elephant: hoje a busca em `crates/` não acha nenhum uso. A tarefa ganhou a busca e o teste do título genérico. Artefato atualizado: `tasks.md` (2.2).
- [x] **[menor]** (tasks 3.1) Onde e como anotar a verificação manual, e quem confere a mediana de 0,52 s?
  - Elephant: numa seção no fim deste arquivo, com letra, o que foi visto e resultado. O tempo é premissa medida na change anterior, com o mesmo processo, e não critério desta. Artefato atualizado: `tasks.md` (3.1).
- [x] **[importante]** (design 2 e 4) Na troca entre destravar e aprovar, como se evitam dois painéis?
  - Elephant: cada um só existe num estado do cofre, e o que perdeu o pedido não aparece. Artefato atualizado: `design.md` (decisão 2).
- [x] **[importante]** (design 5) Um cliente que fecha só a escrita, ou que manda mais dados, conta como desistência?
  - Elephant: não deve contar, e com `POLLRDHUP` contaria. Trocado por `POLLHUP`, conferido num par de sockets Unix. Artefatos atualizados: `design.md` (decisão 5), `tasks.md` (1.4).
- [x] **[importante]** (design 3, cli) O grupo por `TerminalId` pode aprovar algo de outro programa?
  - Elephant: ele cobre o mesmo que uma aprovação de terminal já cobre hoje, e resiste à reutilização de PID. Artefato atualizado: `design.md` (decisão 3).
- [x] **[importante]** (design 4) E se o cofre travar e destravar com o pedido ainda na fila?
  - Elephant: o pedido já foi recusado ao travar, e registrar com a sessão presa fecha a janela. Artefato atualizado: `design.md` (decisão 4).
- [x] **[importante]** (design, Migration) O que ocorre com versões misturadas durante a atualização, e quem avisa?
  - Elephant: app antigo com daemon novo funciona. App novo com daemon antigo repete o problema de hoje até reiniciar o serviço, como o pacote já pede. Artefatos atualizados: `design.md` (Risks), `tasks.md` (2.4, linha no manual).
- [x] **[menor]** (design 2) Qual a mensagem acima de 16 pedidos, e o de destravar conta?
  - Elephant: mensagem própria no CLI, falha com registro no log no SSH; destravar não conta. Artefatos atualizados: `design.md` (decisão 2), `specs/desktop-app/spec.md`, `tasks.md` (1.1).
- [x] **[menor]** (design 6) Quando começam os 500 ms no modal e sem animação?
  - Elephant: quando a janela fica visível com o pedido em mãos, igual em todos. Artefato atualizado: `design.md` (decisão 6).

## Verificação manual

2026-12-21, no Hyprland 0.57.2, com os binários deste repositório, um daemon isolado e um cofre descartável. O pacote instalado e o cofre real não foram usados: a tarefa 3.1 continua aberta até a repetição com eles.

- **(a)** Passou em parte. `omapasswd list` e `ssh` com chave do cofre fazem o painel descer (y 26, abaixo da barra), com o foco do teclado; Tab e Enter aprovam, Esc nega. Com a janela principal aberta, a geometria e a imagem dela não mudam. Falta com o app instalado na bandeja.
- **(b)** Passou. Travado e `ssh`: a confirmação aparece 0,4 s depois de destravar, com no máximo um painel à vista.
- **(c)** Passou, com `omapasswd list`. Cinco comandos em paralelo: um painel, e os cinco concluíram.
- **(d)** Passou. Dois `ssh` para servidores diferentes: um painel; Ctrl+C no primeiro e o segundo aparece em 0,5 a 0,7 s.
- **(e)** Passou. Texto digitado sem parar enquanto o painel descia: nada foi aprovado nem negado.
- **(f)** Passou. Travar com um pedido na tela e outro na fila: o painel some em 0,2 s, os dois comandos falham e nenhum outro painel abre.
- **(g)** Não verificado: precisa do navegador e do cofre real.
- **(h)** Passou. `OMAPASSWD_NO_PANEL=1`: modal flutuante de 480 × 166, com foco, e nenhuma camada.
- **Teclado (2.3)** Passou. Com o ponteiro em outra janela, ela recebe o texto e o painel continua à vista; de volta ao painel, o Esc nega.

Uma ocorrência sem causa confirmada: na primeira rodada, um `ssh` foi aprovado antes de o teste enviar o Enter. Os cliques não estavam sendo registrados, e pode ter sido alguém usando o computador. Em 14 repetições só com Tab, nada foi aprovado.

A captura do pedido SSH mostrou o PID em notação científica ("3.38779e+06"), defeito anterior a esta change. Corrigido em `PromptPanel.qml`, com teste.

2026-12-22: ao arquivar a change, o usuário informou que a tarefa 3.1 está concluída. Os resultados de (a) com o app instalado e de (g) não foram detalhados aqui.
