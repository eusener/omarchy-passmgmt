# Tasks

O grupo 1 é a base. O grupo 2 depende dele e o 3 confere o conjunto.

## 1. Daemon: aprovações em fila e sempre no painel

- [x] 1.1 Em `prompts.rs`, trocar `pending` pela fila da decisão 2, com `ask` sempre iniciando o painel e o prazo contado da partida; estender `claim`, `disconnected` e a nova partida depois de 15 s à cabeça. Remover o evento `prompt`, `prompt.pending` e `gui_connections`. Migrar para o `FakePanel` os testes que respondem pelo evento (`tests/prompts.rs`, `cli.rs`, `ssh_agent.rs`, `unlock_panel.rs`). Verificar com testes em `tests/prompts.rs`, com uma GUI conectada e tempos curtos:
  - `cli.approve` e `ssh.sign` executam o comando do painel, e a GUI conectada não recebe nada;
  - dois pedidos: o comando roda uma vez, e a segunda partida só vem depois da primeira resposta; cada um recebe a sua;
  - `prompt.get` e `prompt.answer` com o id do segundo, ainda na fila, não têm efeito, nem `prompt.answer` para o primeiro vindo de uma conexão que não é a do painel;
  - o primeiro expira, recebe a recusa e emite `prompt_closed`; o segundo tem o prazo inteiro;
  - fechar a conexão do painel recusa o pedido e inicia o próximo;
  - o 17º pedido é recusado sem iniciar nada, com a mensagem de pedidos demais no CLI;
  - comando inexistente devolve erro sem prender a fila;
  - cabeça sem painel depois do limite: um pedido novo repete a partida com o mesmo id; antes do limite, não repete. "Com painel" é ter havido um `prompt.get` com o id.
- [x] 1.2 Criar os grupos da decisão 3. Verificar com testes, uma linha da tabela por caso: cinco `cli.approve` do mesmo terminal com uma resposta (permitir e negar); três `ssh.sign` iguais com `remember`, sem `remember` e negados; encaminhados nunca agrupam; dois terminais diferentes não agrupam; depois de negar, um `cli.approve` novo do mesmo terminal inicia outro painel.
- [x] 1.3 Criar `cancel_approvals`, o campo `lock_epoch` e a função `still_granted` (decisão 4), e usá-los em `lock`, `approve_terminal` e `sign`. Verificar com testes: travar com um pedido na tela e um na fila recusa os dois, emite `prompt_closed` e não inicia outro painel; `sign` devolve falha e `ssh_approvals` fica vazio; teste de unidade de `still_granted`: verdadeiro com o cofre aberto e o mesmo contador, falso travado, e falso depois de travar e destravar; pedir com o cofre travado não inicia o painel.
- [x] 1.4 Encerrar o pedido quando quem pediu fecha o socket (decisão 5). Verificar com testes: fechar a conexão do CLI e a do agente SSH emite `prompt_closed` em até 2 s (o intervalo da conferência é de 500 ms, o resto é folga) e inicia o próximo; fechar só a escrita, ou ter dados à espera, não encerra; fechar a de um pedido na fila o retira; o teste existente "painel morre depois de enviar a senha" continua passando.

## 2. App: aprovações só no painel

- [x] 2.1 Remover de `Backend` a fila, `prompt.pending` e o evento `prompt`, e de `Main.qml` o cartão e o escurecimento da janela principal. Migrar os testes de GUI para `--prompt`. Verificar com teste de GUI: a janela principal, visível ou escondida, e o acesso rápido recebem um evento `prompt` e não mostram nada; no `--prompt`, cada tipo mostra os detalhes, responde e encerra, e `prompt_closed` o encerra.
- [x] 2.2 Em `PromptPanel.qml`, aplicar a decisão 6 (sem foco inicial, ordem do Tab, 500 ms) e remover `passkey.verify` (decisão 7), com as traduções. Verificar que `grep -rn passkey.verify crates desktop/src desktop/tests/gui extension/src` só acha o `passkey.prompt.verify` da extensão ou nada, e com testes de GUI, no painel e no modal: espaço, Enter e clique antes dos 500 ms não respondem; Enter sem botão escolhido, depois dos 500 ms, também não; Tab até cada botão de permitir e Enter ou espaço manda a resposta certa; Esc e Negar respondem antes e depois dos 500 ms; um tipo desconhecido mostra o título genérico. Rodar `desktop/tests/i18n_coverage.py`.
- [x] 2.3 Em `main.cpp`, usar para todo `--prompt` o modo de teclado do pedido de destravar. O ciclo dos outros compositores já tem teste de unidade (`KeyboardCycle`), que não muda, e o modal não usa layer-shell. Verificar que nenhum ramo de `main.cpp` depende do tipo do pedido e, no Hyprland com uma aprovação aberta: `hyprctl activewindow` muda ao clicar em outra janela, que recebe o texto digitado, e o painel continua à vista.
- [x] 2.4 Atualizar README (Terminal e SSH), `docs/manual.html` (SSH, Terminal e solução de problemas: fila, Ctrl+C, travar para recusar tudo, e reiniciar o serviço se as aprovações não aparecem depois de atualizar) e `docs/threat-model.md`. Verificar que nenhum trecho diz que a aprovação aparece na janela do app.

## 3. Verificação integrada no Omarchy

- [x] 3.1 Com o pacote local instalado e o serviço e o app reiniciados, anotar cada resultado (letra, o que foi visto, passou ou não) numa seção "Verificação manual", a criar no fim do `REVIEW.md` desta change:
  - **(a)** com o app na bandeja, com a janela aberta e com o app encerrado: `omapasswd list` num terminal novo e `ssh` com uma chave do cofre fazem o painel descer, a resposta chega ao comando, e a janela principal não muda;
  - **(b)** cofre travado e `ssh`: destravar e em seguida a confirmação, sem dois painéis à vista;
  - **(c)** cinco `omapasswd read` em paralelo num terminal novo: um painel;
  - **(d)** dois `ssh` para hosts diferentes: um painel de cada vez; Ctrl+C no primeiro faz o segundo aparecer;
  - **(e)** digitar sem parar num editor enquanto o pedido chega: nada é aprovado;
  - **(f)** travar com o painel aberto: ele sobe e o comando falha;
  - **(g)** login com passkey num site que exige verificação, mais de 5 minutos depois de destravar e com o app na bandeja: aparece a janela do sistema, e o login conclui;
  - **(h)** `OMAPASSWD_NO_PANEL=1`: a aprovação abre no modal.
- [x] 3.2 Rodar as suítes completas: `cargo test --workspace`, `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `desktop/bin/test`, e os testes, o `tsc` e o e2e da `extension/`. Verificar que todas passam.
