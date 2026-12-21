---
change: unlock-panel-from-bar
created: 2026-12-21
depends_on: []
issues: []
alerts: []
---

# Intent: destravar num painel que desliza da barra

## Pedido original

> Use a skill openspec-propose para propor uma nova change: ao clicar em destravar no icone da topbar ou na extensao do navegador, é esperado que uma interface integrada deslize do topo da tela/bar com os campos para desbloqueio , importante: deve ser integrado ao sistema sem mudar o comportamento padrao do Omarchy, para sistemas não omarchy um modal pode ser exibido

## Problema

Destravar pela barra ou pelo navegador hoje leva à janela principal, ou a lugar nenhum:

- "Destravar" no menu do ícone abre a janela principal inteira, só para digitar uma senha.
- "Destravar" na extensão deveria descer um painel da barra. Com o app na bandeja, que é o padrão desde a 0.8.0, o pedido vai para a janela principal, em geral escondida. Nada aparece, e o pedido expira em 90 segundos.

## Objetivo

Clicar em destravar, no ícone da barra ou na extensão, faz descer do topo da tela um painel com os campos de desbloqueio, com ou sem o app na bandeja.

## Fora de escopo

- O clique simples no ícone da bandeja, que continua abrindo ou escondendo a janela principal.
- Plugin para o shell do Omarchy, ou qualquer mudança na barra, nos atalhos ou nas configurações do usuário.
- Métodos novos de desbloqueio: o painel usa os que já existem (senha mestra, chave de segurança, desbloqueio rápido).
- O destino dos outros pedidos (aprovar terminal, assinatura SSH, passkey). Eles têm o mesmo defeito com o app na bandeja, a tratar em outra change.
- App Android.
- O acesso rápido, que mantém a posição, o foco e a janela comum de hoje onde não há painel. A única diferença é respeitar as animações desligadas, porque a animação é a mesma do painel.

## Critérios de sucesso

- Com o cofre travado e o app na bandeja, "Destravar" no menu do ícone e na extensão faz descer o painel, e a janela principal não aparece.
- O mesmo pedido da extensão funciona com o app fechado.
- Destravar pelo painel destrava tudo (app, extensão, terminal), e o painel sobe de volta.
- Nenhum arquivo de configuração do Omarchy ou do Hyprland é criado ou alterado, e a barra, as janelas e os atalhos seguem como antes.
- O painel aparece rápido: mediana de até 1,5 s do clique ao painel, e nenhum caso acima de 3 s em dez aberturas.
- Onde não há como descer da barra, aparece um modal pequeno com os mesmos campos.

## Premissas e restrições

- "Clicar em destravar no ícone da topbar" é a entrada "Destravar" do menu do ícone.
- A escolha entre painel e modal é pelo que o ambiente permite, não pelo nome do sistema: um Wayland que aceite superfícies presas à borda da tela, como o Sway, também recebe o painel.
- O painel desce sempre do topo, mesmo com a barra em outra borda.
- A senha mestra é digitada num processo do omapasswd, nunca dentro do processo do shell do Omarchy, que roda plugins de terceiros.
