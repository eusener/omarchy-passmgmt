---
change: fix-android-delete-sync-and-overlaps
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-22

Três revisores (intenção, lacunas e riscos, executabilidade). Perguntas repetidas foram juntadas.

- [x] **[bloqueante]** (design D3, tasks 1.5 e 2.1) O que acontece ao salvar um item que saiu da Lixeira ou do cofre?
  - Elephant: A Lixeira não é esvaziada por nenhum programa hoje (`purge_expired_trash` não é chamada). O caso real é o item movido para outro cofre: salvar mostra o erro e mantém o texto na tela. Atualizados: spec `android-app`, D3, tarefas 1.5 e 2.1.
- [x] **[importante]** (design D1) Os aparelhos convergem quando há alteração na fila, ou quando os dois apagam?
  - Elephant: Sim: edição e restauração cifram de novo e não passam por esse ramo; duas exclusões acabam apagadas nos dois. A exigência de data igual saiu da spec: o envio usa a hora do sync, e ela não se sustentava. Atualizados: spec `sync`, D1, tarefa 1.1.
- [x] **[importante]** (design D2) A recuperação pode apagar um item restaurado que ainda não foi baixado? O log é confiável?
  - Elephant: Podia, por alguns instantes. Ela agora roda depois do download. O log só recebe entradas verificadas e com `seq` definitivo. Atualizados: spec `sync`, D2, tarefa 1.4.
- [x] **[importante]** (design D2, Migration Plan) E se o sync falhar depois da marca, se houver volta de versão ou cofre congelado?
  - Elephant: A marca única virou um marcador por cofre, com o último `seq` conferido, que cobre os três casos. Atualizados: spec `sync`, D2, Migration Plan, tarefa 1.4.
- [x] **[importante]** (design D2) Um item com data antiga pode ser destruído logo ao entrar na Lixeira?
  - Elephant: Não hoje: nada chama a limpeza por idade. Registrado na D2 para quem for ligá-la.
- [x] **[importante]** (tasks 1.4) Como montar o estado que a versão antiga deixava?
  - Elephant: Com um sync real, desfazendo no cache só o que a versão antiga não fazia. Atualizada: tarefa 1.4.
- [x] **[importante]** (INTENT, spec sync, tasks) De onde vêm os 10 segundos, e que teste os mede?
  - Elephant: O celular já ouve os avisos do servidor e sincroniza em menos de um segundo. O caso com o app aberto da tarefa 1.1 passa a usar o laço real com esse limite. Atualizados: INTENT, tarefa 1.1.
- [x] **[importante]** (spec android-app, D5) O requisito do teclado vale para todas as telas?
  - Elephant: Não, só para a do cofre: as outras com campo de texto já desviam do teclado. O requisito foi reescrito, e a tarefa 2.3 passa a verificar o aviso.
- [x] **[importante]** (INTENT, spec android-app) Nada coberto vale também em paisagem?
  - Elephant: Não: ali o painel pode ocupar a tela quase toda, e o app não o controla. O critério agora diz "em pé". Atualizados: INTENT, spec, Risks.
- [x] **[importante]** (tasks 2.2) Como se verifica o que fica na tela, pedir de novo, a falta de `Activity` e o progresso?
  - Elephant: Acrescentado à tarefa 2.2.
- [x] **[importante]** (tasks 1.5 e 2.1) Onde se testa que salvar um item da Lixeira o devolve aos outros aparelhos?
  - Elephant: Na tarefa 1.5, com sync e desktop.
- [x] **[importante]** (spec sync, Risks) E se um aparelho antigo editar um item já apagado?
  - Elephant: A edição vence e o item volta em todos. Registrado em Risks, sem exigir versão mínima, que bloquearia o cofre por um caso raro.
- [x] **[menor]** (proposal, D3) Recuperar da Lixeira ao salvar foi pedido?
  - Elephant: Não. É a consequência de não perder o que foi digitado. O app agora avisa, e está na proposal e na D3.
- [x] **[menor]** (INTENT) O que o desktop mostra com o item aberto apagado em outro aparelho?
  - Elephant: Fora do pedido, que é sobre o app Android. Registrado em "Fora de escopo".
- [x] **[menor]** (INTENT) `add-android-app` não deveria estar em `depends_on`?
  - Elephant: Não: o código dela já está na `main`, e faltam só publicação e verificação manual. A ordem de arquivamento não perde requisitos, porque esta change só acrescenta.
- [x] **[menor]** (tasks 1.1, 3.1 e 3.2) Quais casos falham antes? Quais comandos? Quem prepara o APK?
  - Elephant: Acrescentados às tarefas 1.1, 3.1 e 3.2.

## Rodada 2 · 2026-12-22

Um revisor novo conferiu as respostas da rodada 1: estão refletidas nos artefatos. Pontos que sobraram:

- [x] **[importante]** (tasks 1.1) Restaurar deve falhar antes da correção?
  - Elephant: sim, no ponto em que o item deveria sumir. Edição concorrente e os dois apagando já passam. Atualizada: tarefa 1.1.
- [x] **[importante]** (design D3) A edição sobrevive ao fechamento do detalhe?
  - Elephant: o detalhe só trata a exclusão quando volta a ser a tela da frente. Atualizados: D3, tarefa 2.1.
- [x] **[importante]** (design D1) Exclusão e restauração no mesmo download passam pela Lixeira?
  - Elephant: só por dentro do sync, sem aparecer na tela. Ao responder, ficou registrado em Risks um defeito anterior do cursor, fora desta change. Atualizados: D1, Risks.
- [x] **[menor]** (design D5) A API do Compose existe, e o aviso vale para as outras telas?
  - Elephant: a tarefa começa conferindo, e a D5 já traz a alternativa. Sem teclado, nada muda nas outras abas. Atualizada: D5.
- [x] **[menor]** (tasks 1.5) Salvar uma nota está coberto?
  - Elephant: agora está. Atualizada: tarefa 1.5.
- [x] **[menor]** (tasks 3.3) E se a nota que ficou para trás não existir mais no celular?
  - Elephant: a tarefa explica como recriar o caso antes de atualizar.
