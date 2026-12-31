---
change: polish-android-visual
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-30

- [x] **[bloqueante]** (design.md, tasks.md) Como implementar e conferir "a aparência do mockup" só com um link externo, sem lista de telas nem do que cada uma deve ter?
  - Elephant: procede. Criado `telas.md`, com a lista fechada de telas, medidas, diferenças intencionais, força do fundo e capturas. O código das telas do mockup foi copiado para `mockups/`.
- [x] **[bloqueante]** (design.md D7, tasks.md 6.x) De onde vêm as 31 regras, os matizes, os SVGs e os casos de teste, se vivem em outra branch?
  - Elephant: procede. Criado `icones.md` com tudo isso, a leitura do texto e do site, e o commit de origem (`8f3bc7a`, já no GitHub).
- [x] **[importante]** (spec, tasks.md 3.3) O teste de contraste cobre "todo texto" e os ícones de ação? O que são os esquemas de amostra?
  - Elephant: não cobria. A D4 lista os pares, e as amostras são dois esquemas cinza com os tons do Material You. As tarefas 3.3 e 6.4 mudaram.
- [x] **[importante]** (tasks.md 6.4) Como se confere que GitHub, banco e e-mail têm ícones diferentes entre si?
  - Elephant: cenário "Contextos diferentes" no spec e verificação na 6.4.
- [x] **[importante]** (tasks.md 5.2 e 5.3) Quais telas o `FontScaleTest` cobre, e quem procura texto cortado nas outras?
  - Elephant: cobertura atual escrita na D8. A 5.3 agora cria uma verificação automática e a roda em todas as telas, nos dois idiomas.
- [x] **[importante]** (INTENT.md) "Nenhum texto cortado" é mais estrito que o spec, que permite reticências em títulos e nomes.
  - Elephant: as reticências já existem hoje; a exceção está no `INTENT.md`.
- [x] **[importante]** (design.md D6) Limitar as abas a 130% atende ao critério, e o usuário aceitou?
  - Elephant: atende, porque o nome aparece inteiro. O limite está no spec e, no `INTENT.md`, como premissa assumida sem perguntar, para o usuário vetar se quiser.
- [x] **[importante]** (spec) O destaque de Item, Gerador, Ajustes e Edição não é testável.
  - Elephant: cenários novos para Gerador e Edição. Item e Ajustes não têm ação principal: o que devem ter está em `telas.md`.
- [x] **[importante]** (design.md D7) Itens antigos, cache, Lixeira e edição: o ícone fica desatualizado? O campo novo quebra outro consumidor?
  - Elephant: não. O resumo é montado a cada leitura, e só o Android o usa. Escrito na D7, com o cenário "Título alterado".
- [x] **[importante]** (design.md D3, D4) O que acontece em menus, folhas, câmera, teclado aberto, lista vazia e erro?
  - Elephant: escrito no fim de `telas.md` e na D4.
- [x] **[importante]** (design.md D4, D6) Qual é o limite de "tela larga", que força o fundo usa com lista e item juntos, e o que o giro preserva numa edição?
  - Elephant: D4 e D6. O limite de 640 dp vale em qualquer janela, e a 5.1 confere o giro durante a edição.
- [x] **[importante]** (tasks.md 3.x) Fundo sob as barras, sem descrição, cores dinâmicas e sem animação contínua não têm verificação.
  - Elephant: incluídos na 3.2 e na 7.3.
- [x] **[importante]** (tasks.md 4.x) Faltam capturas de várias telas, e "telas da conta" não está em tarefa nenhuma.
  - Elephant: capturas novas marcadas em `telas.md` e pedidas nas tarefas 4.2 a 4.4 e 7.1. As telas agora são citadas pelo nome.
- [x] **[menor]** (design.md D1, tasks.md 2.x) O teste confere cantos? E os códigos, chaves e impressões digitais?
  - Elephant: sim, nas tarefas 2.1 e 2.2.
- [x] **[menor]** (tasks.md 1.1 e 7.2) Como montar SDK, emulador e servidor de teste, e o que fazer se falharem?
  - Elephant: escrito na D8.
- [x] **[menor]** (tasks.md 7.3) O que é "de forma repetida", e de onde vêm os 500 itens?
  - Elephant: o critério virou uma comparação com a `main` no mesmo emulador, com itens criados por um teste instrumentado.

## Rodada 2 · 2026-12-30

- [x] **[importante]** (spec) Com lista e detalhe lado a lado, quantos botões preenchidos pode haver?
  - Elephant: um. Os dois painéis contam como uma tela, e o detalhe não tem botão preenchido. A edição abre por cima de tudo, em tela própria.
- [x] **[importante]** (spec, design.md D7) O ícone vale para os ignorados de Segurança, e quem mais usa `kindIcon`?
  - Elephant: vale. O inventário, conferido no código, está na D7.
- [x] **[importante]** (telas.md) Em que variantes saem as capturas, e o que são `locked*` e `settings_*`?
  - Elephant: escrito no começo de `telas.md`.
- [x] **[importante]** (design.md D3, D4) O que é o pior ponto do fundo no teste de contraste?
  - Elephant: o teste usa a mesma função que desenha o fundo, nas duas pontas, três forças e duas luzes. A frase ambígua da D3 foi corrigida.
- [x] **[menor]** (design.md D3) Cartões de canto 24 ou 28?
  - Elephant: variante `hero`, com 28, em três lugares nomeados.
- [x] **[menor]** (design.md D6, tasks.md 5.1) Quem confere os 560 dp, e a câmera e a folha entram no limite?
  - Elephant: a 5.1 confere. A câmera entra; a folha não.
- [x] **[menor]** (design.md D8) A fonte em 200% é conferida em que tamanho de janela?
  - Elephant: celular em todas as telas, e tablet na lista com o detalhe.
- [x] **[menor]** (spec, INTENT.md) 130% é teto ou piso?
  - Elephant: teto. O spec foi corrigido.
