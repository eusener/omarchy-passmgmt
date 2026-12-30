---
change: add-gpui-desktop
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-30

- [x] **[bloqueante]** (design D6, D12) Que combinações de versão o usuário terá, se o pacote novo exige o omapasswd "na mesma versão" e nada é publicado?
  - Elephant: `bin/install-next` instala os dois do mesmo código e reinicia o serviço; a dependência passa a ser de versão mínima; um daemon antigo ignora a escolha e volta ao app atual. Artefato atualizado: `design.md` (D12), `INTENT.md`, `tasks.md` (6.1).
- [x] **[bloqueante]** (design D6; tarefa 4.5) Que falhas, além de não criar a janela, levam o pedido ao app atual?
  - Elephant: todas as que acontecem antes de o painel aparecer. O app novo só busca o pedido depois do primeiro quadro, e o daemon abre o atual após 5 s. Depois de aparecer, vale a regra atual: morrer recusa. Artefato atualizado: `design.md` (D6), spec ("Volta ao app atual quando o painel não aparece"), `tasks.md` (2.3, 4.5).
- [x] **[bloqueante]** (design D5; tarefa 1.5) Quais critérios reprovam o protótipo, qual é o segundo compositor e o que acontece se só ele falhar?
  - Elephant: tabela com seis critérios e limites; o segundo é o Sway aninhado, já instalado; se só ele falhar, o modal vale fora do Hyprland. Os limites são proposta minha. Artefato atualizado: `design.md` (D5), `tasks.md` (1.3 a 1.5).
- [x] **[bloqueante]** (spec "Painéis do app portável"; tasks 4.x, 5.10) Onde estão os requisitos citados de `desktop-app` e os efeitos dos atalhos, e o que vale em conflito?
  - Elephant: em `openspec/specs/desktop-app/spec.md`, agora citado; copiá-los criaria duas versões. As exceções estão listadas, e os atalhos, descritos. Artefato atualizado: spec (Purpose, "Painéis", "Teclado e leitor de tela"), `design.md` (D5).
- [x] **[importante]** (INTENT, spec) Gestão de cofres, anexos, histórico e a lista de configurações entram ou ficam no app atual?
  - Elephant: os mockups não os desenham; ficam no atual. As opções de Configurações estão na spec, e os valores, no código dos mockups. Artefato atualizado: `INTENT.md`, spec ("Funções que ficam no app atual"), `tasks.md` (5.8, 5.9).
- [x] **[importante]** (tasks 7.x) Qual tarefa comprova a janela principal com o daemon real?
  - Elephant: faltava. Artefato atualizado: `tasks.md` (7.2), `design.md` (D13).
- [x] **[importante]** (design D2; tarefa 3.7) A busca de texto prova que as telas não têm código de Linux?
  - Elephant: impede o código próprio, com `cfg(` proibido e lista de dependências permitidas; não prova que compila em outro sistema. O critério do INTENT agora diz isso, e o protótipo tenta compilar para Windows. Artefato atualizado: `INTENT.md`, `design.md` (D2), `tasks.md` (1.4, 3.7).
- [x] **[importante]** (spec "Editar, criar e apagar itens"; design D10) O que acontece se o item for apagado, a permissão mudar, a gravação falhar ou o serviço cair no meio da edição, e o que "salvar a sua" sobrescreve?
  - Elephant: cada caso ganhou regra; "salvar a sua" grava só os campos editados. Travar descarta a edição, como já estava. Artefato atualizado: spec ("Item mudado durante a edição", "Falha ao salvar", "Desbloqueio na janela"), `design.md` (D10), `tasks.md` (5.4, 5.5).
- [x] **[importante]** (design D3, D11) Que proteções valem para o processo novo, e como o daemon autoriza um segundo cliente?
  - Elephant: segredos só chegam ao revelar ou editar e são limpos ao travar, cair a conexão ou trocar de item. A autorização é a de hoje: o socket do usuário. Artefato atualizado: `design.md` (D3, D11), `tasks.md` (3.8).
- [x] **[importante]** (tasks 3 a 5) Quem cobre janela única, servidor inacessível, prazo de 1 segundo, ícone igual em todas as telas e troca de tema num painel aberto?
  - Elephant: cada um foi para uma tarefa. Artefato atualizado: `tasks.md` (3.3, 3.4, 4.3, 5.1, 5.7), `design.md` (D7), spec ("Modo claro e escuro", "Falhas visíveis").
- [x] **[importante]** (design D2) De onde vêm monitor em uso, detecção do compositor, animações e aviso de falha gráfica?
  - Elephant: fontes descritas por trait. Artefato atualizado: `design.md` (D2), `tasks.md` (3.1).
- [x] **[importante]** (tasks 6.3, 7.3) Como a change termina se depende de push e de uma semana sem problemas?
  - Elephant: o push espera a autorização do usuário; um problema grave é corrigido e a semana recomeça. Artefato atualizado: `tasks.md` (6.3, 7.4).
- [x] **[menor]** (INTENT) "Amplie para o app todo" inclui o app atual e os ícones de navegação?
  - Elephant: vale para o app novo inteiro, inclusive navegação e botões, como nos mockups. Artefato atualizado: `INTENT.md` (Premissas).
- [x] **[menor]** (spec "Escolha do app do segundo plano") Como voltar atrás sem conta ou com o cofre travado?
  - Elephant: sem conta não há escolha a desfazer pela interface; removendo o pacote, tudo volta ao app atual. Travado, os pedidos continuam funcionando no app escolhido, e as Configurações abrem depois de destravar. Não exigiu mudança.
- [x] **[menor]** (design D9) O que ocorre com idioma inválido, `LC_ALL` e preferências corrompidas?
  - Elephant: definidos. Artefato atualizado: `design.md` (D7, D9), spec ("Idioma", "Modo claro e escuro").
- [x] **[menor]** (tasks 4.2, 5.2) Como se mede "rolagem fluida", e de onde vêm os 500 ms?
  - Elephant: trocado por medidas; os 500 ms vêm de "Aprovar exige um gesto deliberado", em `desktop-app`. Artefato atualizado: `tasks.md` (5.2).

Achados do elephant durante a revisão, já corrigidos:

- [x] **[bloqueante]** (design D10) Salvar o item como veio de `get` preserva a senha?
  - Elephant: não. Sem `reveal: true`, os segredos vêm como `••••••` e seriam gravados assim. Artefato atualizado: `design.md` (D10), spec (cenário "Editar um campo e manter a senha"), `tasks.md` (5.4).
- [x] **[importante]** (design D3) O outro app fica sabendo de um item salvo?
  - Elephant: só depois do sync com o servidor; e uma cópia velha das configurações podia desfazer a de outro app. Artefato atualizado: `design.md` (D3, D6), `tasks.md` (2.2, 2.5).
- [x] **[importante]** (INTENT) Bandeja, início com a sessão e arredondamento dos painéis?
  - Elephant: o usuário decidiu: bandeja e início também no app novo, e 20 px fixos. Uma escolha só define o app do segundo plano, para nunca haver dois ícones. Artefato atualizado: todos.

## Rodada 2 · 2026-12-30

- [x] **[bloqueante]** (design D6; tasks 2.3) Qual painel fica quando o novo e o atual disputam o pedido, e o que ocorre se o novo morrer logo depois de buscá-lo?
  - Elephant: fica o primeiro a buscar, em qualquer ordem; se ele cair nos primeiros 5 s sem resposta, abre o atual em vez de recusar. Artefato atualizado: `design.md` (D6), spec ("Volta ao app atual quando o painel não aparece"), `tasks.md` (2.3).
- [x] **[importante]** (design D5) O usuário aceita os limites que reprovam o protótipo?
  - Elephant: sim. O usuário aprovou a tabela de D5 e o plano em 2026-12-30. Artefato atualizado: `INTENT.md` (Premissas).
- [x] **[importante]** (spec "Funções que ficam no app atual") A ação leva à função pedida ou só abre o app atual?
  - Elephant: só abre a janela; o app atual não aceita um destino, e mudar isso não vale o custo agora. A falta do binário é explicada. Artefato atualizado: spec, `tasks.md` (5.9).
- [x] **[importante]** (spec "Falha ao salvar") Com o serviço caído, a edição fica ou é descartada?
  - Elephant: é descartada, como ao travar; a edição só fica quando o serviço recusa a gravação. Artefato atualizado: spec ("Falha ao salvar", "Desbloqueio na janela"), `design.md` (D4).
- [x] **[importante]** (design D6) Como voltar ao app atual se o novo não abre?
  - Elephant: `omapasswd-next --use-current`, citado na mensagem de erro. Artefato atualizado: `design.md` (D6), spec ("Escolha do app do segundo plano"), `tasks.md` (5.11).
- [x] **[importante]** (design D6; tasks 2.4, 2.5) O app atual mostra o ícone quando assume por falha do novo?
  - Elephant: sim, com `--fallback`; um nome D-Bus comum impede dois ícones. Artefato atualizado: `design.md` (D6), spec, `tasks.md` (2.5).
- [x] **[menor]** (tasks 3.4) Onde se mede o prazo de 1 segundo do tema?
  - Elephant: na própria tarefa. Artefato atualizado: `tasks.md` (3.4).
- [x] **[menor]** (design D7) As cores dos mockups já são as finais?
  - Elephant: sim, e o teste de contraste manda sobre elas. Artefato atualizado: `design.md` (D7).
