---
change: unlock-panel-from-bar
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-21

- [x] **[bloqueante]** (design.md) O id do pedido é a única credencial do painel e aparece no `ps`. Outro processo do usuário pode tomar o pedido?
  - Elephant: pode tomar ou negar, mas não obtém a senha nem destrava com isso. O socket já autoriza por UID, e o modelo de ameaças já trata o malware com o mesmo UID. Artefato atualizado: `design.md` (decisão 4).
- [x] **[bloqueante]** (design.md) Se o painel morre com o `unlock` já enviado, o pedido é negado ou aprovado?
  - Elephant: aprovado. O servidor termina a chamada antes de notar a conexão fechada. Artefatos atualizados: `design.md` (decisão 4), `specs/desktop-app` e `tasks.md` (1.3).
- [x] **[importante]** (design.md) Renovar o prazo a cada pedido deixa um programa em laço prender o painel na tela?
  - Elephant: deixava. O prazo passa a ser de 90 s do primeiro pedido, sem renovação. Artefatos atualizados: `design.md` (decisão 4), `specs/desktop-app` e `tasks.md` (1.2).
- [x] **[importante]** (design.md, tasks.md) Como o limite de 10 s é medido e ajustado, e quem vence se dois painéis subirem?
  - Elephant: conta da última partida, sobe para 15 s por causa dos picos medidos, e vence o primeiro que chamar `prompt.get`. Os tempos são campos de `Prompts`. Artefatos atualizados: `design.md` (decisão 4) e `tasks.md` (1.2).
- [x] **[importante]** (design.md) E se a janela não ficar ativa antes de o teclado passar a sob demanda?
  - Elephant: a troca só ocorre 300 ms depois de ativa, ou em 1 s sem ativação. Artefato atualizado: `design.md` (decisão 5).
- [x] **[importante]** (design.md) O que vale se a consulta ao layer-shell falhar?
  - Elephant: vale o modal, que atende o pedido em qualquer ambiente. Artefatos atualizados: `design.md` (decisão 7), `specs/desktop-app` e `tasks.md` (3.1).
- [x] **[importante]** (design.md) Como ficam as misturas de app e daemon de versões diferentes até o serviço reiniciar?
  - Elephant: o painel é iniciado pelo daemon e usa `prompt.get`, que já existe. Método desconhecido cai na janela principal. Artefato atualizado: `design.md` (decisão 3 e Migration Plan).
- [x] **[importante]** (design.md, tasks.md) E se quem pediu fechar a conexão antes da resposta?
  - Elephant: o daemon não nota, como hoje. O painel segue até a resposta ou o prazo. Artefato atualizado: `design.md` (decisão 4).
- [x] **[importante]** (tasks.md) Quais são os três pontos de `session.rs`, e todos têm teste?
  - Elephant: `finish_unlock`, `unlock_quick` e `open_new`, com um caso para cada. Artefatos atualizados: `design.md` (decisão 4) e `tasks.md` (1.4).
- [x] **[importante]** (tasks.md) Há teste automatizado de que a janela principal não aparece?
  - Elephant: sim, em 1.1, 2.1 e 2.5. A 2.1 agora parte da janela escondida. Artefato atualizado: `tasks.md`.
- [x] **[importante]** (tasks.md) O hash das configurações cobre arquivos novos e outros caminhos?
  - Elephant: agora o comando está escrito, inclui arquivos novos e `~/.local/share/omarchy`. O modal e o acesso rápido não gravam nesses caminhos. Artefato atualizado: `tasks.md` (4.1g).
- [x] **[importante]** (design.md) A mudança de margem no acesso rápido está fora do escopo?
  - Elephant: estava. Margem e monitor passam a valer só para `--prompt`. Fica só o respeito às animações desligadas, porque a animação é compartilhada. Artefatos atualizados: `INTENT.md`, `design.md` (decisão 6) e `tasks.md` (2.3).
- [x] **[importante]** (design.md) `OMAPASSWD_NO_PANEL=1` é uma superfície nova?
  - Elephant: não, já existe e está no README. Artefato atualizado: `design.md` (decisão 7).
- [x] **[importante]** (specs/desktop-app) O terminal e o SSH pedindo para destravar têm requisito?
  - Elephant: faltava. Cenário novo em "Pedidos descem da barra". Artefatos atualizados: `specs/desktop-app` e `tasks.md` (4.1j).
- [x] **[importante]** (design.md, tasks.md) O limite de tempo de abertura está escondido em Riscos e sem desfecho?
  - Elephant: virou critério de sucesso, com medição por script. Fora do limite, o usuário decide. Artefatos atualizados: `INTENT.md`, `design.md` e `tasks.md` (4.1h).
- [x] **[importante]** (tasks.md) As verificações de GUI são vagas ("posição final", "tipo diálogo", "altura da barra")?
  - Elephant: agora dizem a propriedade ou a geometria a comparar. Artefato atualizado: `tasks.md` (2.3, 2.4 e 3.2).
- [x] **[importante]** (tasks.md) Cenários que dependem do compositor têm verificação?
  - Elephant: monitores, foco e barra oculta ficam na verificação manual, porque o teste offscreen não tem compositor. O Wayland sem layer-shell só tem o teste da função de decisão, limite anotado nos riscos. Artefatos atualizados: `design.md` e `tasks.md` (3.1 e 4.1i).
- [x] **[menor]** (specs/desktop-app) Qual tela a janela principal mostra na falha, e há prazo para o `unlock.show`?
  - Elephant: prazo de 3 s, e as telas estão no cenário. Artefatos atualizados: `specs/desktop-app`, `design.md` (decisão 3) e `tasks.md` (2.5).
- [x] **[menor]** (specs/desktop-app) Os requisitos MODIFIED perderam cenários da spec base?
  - Elephant: não. Comparação por script com a spec base: nenhum cenário faltando.
- [x] **[menor]** (specs/desktop-app) "No Wayland" contradiz o requisito do modal?
  - Elephant: sim. Agora diz "onde o ambiente gráfico permite". Artefato atualizado: `specs/desktop-app`.
- [x] **[menor]** (tasks.md) Como testar os métodos opcionais no painel?
  - Elephant: pelo `status` do daemon falso. Artefato atualizado: `tasks.md` (2.2).
- [x] **[menor]** (design.md) O acesso rápido conta como pedido no requisito do modal?
  - Elephant: não. Ele segue como janela comum. Artefatos: `INTENT.md` (fora de escopo) e a tabela da decisão 7.

## Rodada 2 · 2026-12-21

- [x] **[importante]** (tasks.md) Onde ficam os resultados da verificação manual?
  - Elephant: na seção "Verificação manual", criada no fim deste arquivo.
- [x] **[importante]** (specs/desktop-app) A spec não tem o caso do painel que morre depois de enviar a senha.
  - Elephant: cenário novo em "Um painel de desbloqueio por vez". Artefato atualizado: `specs/desktop-app`.
- [x] **[importante]** (tasks.md) O ciclo de teclado tem teste?
  - Elephant: agora sim, num objeto testável sem compositor. Artefatos atualizados: `design.md` (decisão 5) e `tasks.md` (2.3).
- [x] **[menor]** (design.md) A restrição de `unlock.show` ao papel `gui` é proteção real?
  - Elephant: não contra processos do mesmo usuário. Artefato atualizado: `design.md` (decisão 3).
- [x] **[menor]** (tasks.md) O hash cobre o modal e o acesso rápido?
  - Elephant: passa a cobrir. Artefato atualizado: `tasks.md` (4.1g).
- [x] **[menor]** (tasks.md) O título do terminal é visto por alguém?
  - Elephant: entrou na verificação manual. Artefato atualizado: `tasks.md` (4.1j).
- [x] **[menor]** (specs/desktop-app) Negar ou Cancelar?
  - Elephant: Cancelar quando o usuário pediu pelo ícone, Negar nos demais. Artefato atualizado: `specs/desktop-app`.
- [x] **[menor]** (INTENT.md) "Fora do Wayland" não cobre o Wayland sem layer-shell.
  - Elephant: agora diz "onde não há painel". Artefato atualizado: `INTENT.md`.

## Verificação manual

Em 2026-12-21, com o binário local, um daemon isolado (socket e cofre temporários) e o Hyprland 0.57.2. Os itens (a), (b), (d) e (e) foram depois conferidos pelo usuário com o pacote 0.8.1 instalado.

- **(a)** conferido pelo usuário no ícone, no popup, no menu do campo e numa passkey. Antes, com o daemon isolado: `unlock.show` (o que o menu do ícone chama) e `unlock.prompt` (o que a extensão chama) descem o painel; a senha digitada sem clicar, com teclado simulado, destrava, e Esc recusa.
- **(b)** conferido pelo usuário: com o app encerrado por "Sair", o painel desce.
- **(c)** com o foco em DP-1 e depois em eDP-1, o painel desceu no monitor em foco, com `y` 26, igual à base da barra.
- **(d)** conferido pelo usuário: clicar e digitar em outra janela funciona. Antes, com o daemon isolado: o ponteiro sobre outra janela lhe dá o teclado, e o painel segue aberto.
- **(e)** conferido pelo usuário: a janela do sistema recebe o teclado, e o painel espera.
- **(f)** com as animações desligadas, o painel some em 0,01 s, contra 0,2 s. Religadas no fim.
- **(g)** mesmo hash dos arquivos antes e depois do painel e do modal. Janelas com o mesmo `at` e `size` numa medição de cada caso; uma medição anterior, mais longa, acusou diferença, sem causa identificada.
- **(h)** com o pacote 0.8.1 instalado e o daemon real: 0,64, 0,62, 0,36, 0,54, 0,36, 0,55, 0,39, 0,50, 0,33 e 0,55 s. Mediana 0,52 s, máximo 0,64 s; dentro do limite. A primeira foi dez minutos depois de o serviço reiniciar, e não logo após. Com o daemon isolado, sem o `systemd-run`: mediana 0,33 s, máximo 0,77 s.
- **(i)** com a barra oculta, `y` 0.
- **(j)** `omapasswd list` sem terminal e `ssh-add -l` descem o painel, com os títulos do terminal e do SSH.
- **3.3:** com `OMAPASSWD_NO_PANEL=1` e com `QT_QPA_PLATFORM=xcb`, um modal flutuante, centrado e com foco.
- **Sway 1.12 sem tela:** o painel recebe o foco e o mantém depois do ciclo.
