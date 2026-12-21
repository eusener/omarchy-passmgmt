# Tasks

O grupo 1 é a base. Os grupos 2 e 3 dependem dele e mexem nos mesmos arquivos do app, então seguem em ordem.

## 1. Daemon: ciclo de vida do pedido de destravar (decisões 2, 3 e 4)

- [x] 1.1 Em `prompts.rs`, fazer o pedido `unlock` sempre iniciar o painel, sem emitir o evento `prompt`, e omiti-lo de `prompt.pending`. Verificar em `crates/omapasswd/tests/prompts.rs`, com uma GUI conectada e `OMAPASSWD_PROMPT_CMD` falso: `unlock` executa o comando e a GUI não recebe `prompt`; `ssh.sign` continua indo para a GUI.
- [x] 1.2 Juntar pedidos de destravar numa lista de esperas, com a tabela da decisão 4, `prompt_focus`, `prompt_closed` e o prazo sem renovação. Os tempos (90 s e 15 s) são campos de `Prompts`, e os testes usam valores curtos. Verificar com testes:
  - dois pedidos executam o comando uma vez, e uma resposta atende os dois;
  - com o painel conectado, o segundo pedido gera `prompt_focus`;
  - sem painel depois do limite, o comando roda de novo com o mesmo id;
  - o prazo esgotado emite `prompt_closed` e recusa todos, e um segundo pedido no meio não o estende.
- [x] 1.3 Em `server.rs`, ligar o pedido à conexão que chamou `prompt.get`. Verificar com testes: fechar essa conexão sem responder recusa as esperas, e o pedido seguinte inicia outro painel; uma segunda conexão com o mesmo id recebe `NOT_FOUND`; fechar a conexão logo depois de enviar um `unlock` correto aprova as esperas em vez de recusá-las.
- [x] 1.4 Aprovar o pedido pendente nos três pontos de `session.rs` que emitem `unlocked`. Verificar com teste: com `unlock.prompt` esperando numa conexão `native-host`, destravar por outra conexão faz a primeira receber `{"locked": false}` e emite `prompt_closed`. Um caso para cada ponto: `unlock`, `unlock.quick` (com `Authorizer::Fixed(true)`) e `open_new`. A chave de segurança passa por `finish_unlock`, o mesmo ponto do `unlock`.
- [x] 1.5 Criar `unlock.show` (decisão 3). Verificar com testes: responde sem esperar o usuário; na mesma conexão, `ping` responde e o evento `unlocked` chega com o painel aberto; comando inexistente devolve erro; os papéis `cli` e `native-host` recebem `NOT_ALLOWED`.

## 2. App: painel de desbloqueio (decisões 5, 6, 8 e 9)

- [x] 2.1 No `Backend`: em modo `--prompt`, chamar `prompt.get` antes de `status`; tratar `prompt_closed` e `prompt_focus` do próprio id; descartar `unlock` fora do modo `--prompt`; criar `showUnlock()`. Ajustar os testes de GUI que mandam `unlock` à janela principal. Verificar com testes contra o `fakedaemon.h`: o painel fecha com `prompt_closed`, espera a chamada em andamento, e a janela principal, escondida como na bandeja, continua escondida e não mostra o pedido.
- [x] 2.2 Em `PromptPanel.qml`, `UnlockView.qml` e `Main.qml`: títulos e botões por origem, Esc como recusa e o estado sem conta. Traduções em `i18n/`. Verificar com testes de GUI: uma linha por `requested_by`, Esc nega sem chamar `unlock`, senha errada mantém o painel com o erro, foco inicial no campo, chave de segurança e desbloqueio rápido visíveis só quando o `status` os oferece, e sem conta não há campo de senha. Rodar `desktop/tests/i18n_coverage.py`.
- [x] 2.3 Em `main.cpp` e `Main.qml`: monitor em uso, cartão saindo da borda da barra e o ciclo de teclado da decisão 5 no pedido de destravar. Verificar com teste do objeto do ciclo de teclado: exclusivo ao abrir, sob demanda 300 ms depois de ativa, sob demanda em 1 s sem ativação, e o ciclo de novo com `prompt_focus`. No Hyprland, onde o painel já nasce sob demanda, conferir com `hyprctl layers` que a superfície `omapasswd` do pedido tem `y` igual ao `y` mais a altura da `omarchy-bar` do mesmo monitor. A do acesso rápido tem o mesmo `y` de antes da mudança (8 px abaixo) e ainda fecha ao perder o foco.
- [x] 2.4 Ler `animations:enabled` no `Theme` e usar duração 0 com as animações desligadas. Verificar com teste do `Theme` e um `hyprctl` falso (ligado, desligado, ausente), e com teste de GUI: sem animação, logo após `revealPanel()` o deslocamento do quadro é 0 e a opacidade é 1, e `finish()` encerra no mesmo ciclo de eventos.
- [x] 2.5 Ligar "Destravar" do menu da bandeja a `showUnlock()`. Verificar em `omapasswd_tests.cpp`: a ação chama `unlock.show` e não emite `showWindowRequested`; com erro, sem resposta em 3 s ou sem conta, emite. O clique no ícone continua emitindo `toggleWindowRequested`.
- [x] 2.6 Atualizar o README ("Bandeja e início com a sessão" e "Acesso rápido") e o `docs/manual.html` (seções da bandeja, da extensão e solução de problemas). Verificar que nenhum trecho ainda diz que "Destravar" abre a janela do app.

## 3. App: modal onde não há painel (decisão 7)

- [x] 3.1 Criar a consulta a `zwlr_layer_shell_v1` e a função que escolhe painel, modal ou janela. Ligar a `wayland-client` no `.pro` do app e no dos testes, e acrescentar `wayland` ao `depends` do `PKGBUILD`. Verificar com teste de tabela da função (cada linha da decisão 7 e a consulta com falha) e, no Hyprland, que a consulta devolve verdadeiro e o painel aparece.
- [x] 3.2 Criar o modal no `Main.qml` com o conteúdo do painel. Verificar com teste de GUI: `width` 480 e `height` igual à do conteúdo, `flags` com `Qt.Dialog` e `Qt.WindowStaysOnTopHint`, foco no campo, e fecha ao destravar, negar ou com Esc. O `--quick` sem painel continua como janela comum.
- [x] 3.3 Documentar o modal no README e no manual, com o limite de foco do GNOME. Verificar abrindo um pedido real com `OMAPASSWD_NO_PANEL=1` e com `QT_QPA_PLATFORM=xcb`: o modal aparece como o texto descreve.

## 4. Verificação integrada no Omarchy

- [x] 4.1 Com o pacote local instalado e o serviço reiniciado, anotar cada resultado na seção "Verificação manual" do `REVIEW.md`:
  - **(a)** menu do ícone, popup da extensão, menu no campo e passkey, com o app na bandeja: o painel desce, digitar sem clicar funciona, e a janela principal não aparece;
  - **(b)** popup da extensão com o app encerrado por "Sair": o painel desce;
  - **(c)** dois monitores: o painel desce no monitor em uso;
  - **(d)** com o painel aberto, clicar e digitar em outra janela funciona;
  - **(e)** desbloqueio rápido: a janela do sistema recebe o teclado, e o painel espera;
  - **(f)** `omarchy toggle animations off`: sem deslizar; religar no fim;
  - **(g)** `find ~/.config/omarchy ~/.config/hypr ~/.local/share/omarchy -type f -print0 | sort -z | xargs -0 sha256sum`, antes e depois de (a) a (e), do modal (3.3) e do `omapasswd quick`, dá a mesma saída, o que inclui arquivos novos (pasta ausente fica de fora), e `hyprctl clients -j` mostra as janelas com o mesmo `at` e `size`;
  - **(h)** dez aberturas por script (chama `unlock.show`, consulta `hyprctl layers` a cada 20 ms até a superfície `omapasswd` aparecer e fecha o painel), a primeira logo após reiniciar o serviço: anotar mediana e máximo. Dentro do limite do `INTENT.md`, passa. Fora dele, anotar a causa encontrada e levar ao usuário, que decide;
  - **(i)** com a barra oculta: o painel desce da borda do topo;
  - **(j)** `ssh` com uma chave do cofre travado, e um comando do `omapasswd` que leia o cofre com a entrada em `/dev/null`: o painel desce com o título do SSH e com o do terminal.
- [x] 4.2 Rodar as suítes completas: `cargo test --workspace`, `desktop/bin/test`, e os testes e o e2e da `extension/`. Verificar que todas passam.
