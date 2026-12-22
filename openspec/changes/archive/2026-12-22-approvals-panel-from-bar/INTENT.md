---
change: approvals-panel-from-bar
created: 2026-12-21
depends_on: []
issues: []
alerts: []
---

# Intent: aprovações descem da barra com o app na bandeja

## Pedido original

> crie a proposta para os outros pedidos com o app na bandeja

O pedido responde a esta sugestão, feita ao fim da change `unlock-panel-from-bar`:

> O próximo passo que sugiro é a change para os outros pedidos que ainda se perdem com o app na bandeja: aprovar um terminal, assinar com SSH e verificar uma passkey. Se quiser, peça a proposta.

## Problema

Quem usa o omapasswd no terminal ou como agente SSH, com o app na bandeja, pede uma aprovação e não vê nada: ela vai para a janela principal, que está escondida. O comando ou o `git push` fica parado e falha em 90 segundos. O app inicia na bandeja por padrão, então esse é o caso comum. O pedido de destravar já foi resolvido na change anterior.

## Objetivo

Toda aprovação pedida por um terminal ou por uma conexão SSH aparece na hora, no mesmo painel que desce da barra, esteja o app aberto, na bandeja ou fechado.

## Fora de escopo

- Mudar a verificação de passkeys. A sugestão citava passkeys por engano: a leitura do código mostrou que essa verificação usa a janela de autenticação do sistema e já funciona com o app na bandeja.
- Mudar o que uma aprovação libera, por quanto tempo ela vale ou quais comandos a exigem.
- Mudar os campos ou o comportamento do pedido de destravar.
- Notificações do sistema no lugar do painel.
- Alterar configurações do Omarchy ou do Hyprland.

## Critérios de sucesso

- Com o app na bandeja, `omapasswd list` num terminal novo e um `ssh` com chave do cofre fazem o painel descer, e a resposta chega a quem pediu.
- O mesmo vale com a janela principal aberta e com o app encerrado, e a janela principal nunca mostra o pedido.
- Vários pedidos ao mesmo tempo aparecem um de cada vez, e nenhum é aprovado sem ter sido mostrado, a não ser pela mesma permissão que o usuário acabou de dar.
- Teclas que o usuário já estava digitando quando o painel apareceu não aprovam nada. Um Esc nesse momento pode recusar o pedido, o que é aceito: quem pediu tenta de novo.

## Premissas e restrições

- As aprovações seguem o que já foi decidido para o painel de destravar: visual, monitor, animação, modal onde não há painel e uso livre das outras janelas.
- O painel aparece também com a janela principal aberta. Um só caminho evita depender de saber se a janela está visível.
- O tempo de abertura é o do painel de destravar, medido em 2026-12-21: mediana de 0,52 s.
- A parte de passkey se limita a apagar um trecho sem uso e a corrigir a spec, que dizia que esse pedido desce da barra.
- Um processo do mesmo usuário continua podendo responder pedidos pelo socket, limite já aceito no modelo de ameaças.
