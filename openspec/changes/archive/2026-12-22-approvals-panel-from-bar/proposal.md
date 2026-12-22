# Proposal

## Why

Com o app na bandeja, que é o padrão, aprovar um terminal ou uma assinatura SSH não funciona: o pedido vai para a janela principal escondida, e o comando ou o `git push` falha depois de 90 segundos sem explicação. O pedido de destravar já desce da barra em qualquer situação. Falta o mesmo para as aprovações.

## What Changes

- Aprovar um terminal e aprovar uma assinatura SSH sempre abrem o painel que desce da barra (ou o modal, onde não há painel), com o app aberto, na bandeja ou fechado.
- A janela principal e o acesso rápido deixam de mostrar pedidos.
- Vários pedidos formam uma fila, um painel por vez. O prazo de 90 segundos de cada um conta de quando o painel dele é aberto. Com 16 pedidos na fila, os seguintes são recusados na hora.
- Uma permissão que vale para vários pedidos ("Permitir" para um terminal, "Permitir até travar" para uma chave, um host e um terminal) atende os iguais que já estão na fila.
- Travar o cofre recusa todas as aprovações pendentes.
- Se quem pediu desiste (Ctrl+C no `git push`), o pedido sai da tela ou da fila.
- O painel de aprovação deixa de prender o teclado e os cliques, como o de destravar. Os botões que aprovam só respondem meio segundo depois de aparecerem, e Enter sem um botão escolhido não aprova.
- Sai o pedido de confirmar passkey na janela do app, que o serviço nunca envia. A verificação de passkeys continua na autenticação do sistema, sem mudança.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `desktop-app`: os pedidos que descem da barra passam a incluir as aprovações em qualquer estado do app, com fila e proteção contra aprovação acidental; passkey sai da lista.
- `ssh-agent`: a confirmação de uso aparece no painel, e travar o cofre ou desistir encerra o pedido.
- `cli`: a aprovação do terminal aparece no painel, e pedidos simultâneos do mesmo terminal são atendidos juntos.
- `passkey-provider`: a verificação do usuário passa a dizer que usa a autenticação do sistema, como já acontece.

## Impact

- **Daemon:** `daemon/prompts.rs` (fila), `session.rs`, `ssh_agent.rs` e `server.rs`. Na API interna somem o evento `prompt` e o método `prompt.pending`, usados só pelo app deste repositório.
- **App:** `main.cpp`, `Main.qml`, `PromptPanel.qml`, `backend.cpp/.h` e traduções.
- **Testes:** os que respondem pedidos pelo evento `prompt` passam a usar o painel falso.
- **Documentação:** README, `docs/manual.html` e `docs/threat-model.md`.
- **Atualização:** exige reiniciar o serviço e o app, como a versão anterior. Sem dependências novas nem dados a migrar.
