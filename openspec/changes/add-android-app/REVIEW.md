---
change: add-android-app
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-18

Três goldfish (intenção, lacunas e riscos, executabilidade) fizeram 24 perguntas; depois de juntar as duplicadas, ficaram 20. Quatro decisões foram tomadas pelo usuário (área de transferência, refatoração do daemon, release bloqueada e bloqueio de tela obrigatório).

- [x] **[bloqueante]** (spec "Área de transferência no celular", tasks 1.4 e 6.2) A spec exige limpar com o app em segundo plano, o que o Android pode não permitir; a 1.4 não tem critério nem gate. O que a spec promete se não der?
  - Elephant: o usuário escolheu "limpar no que der". O requisito foi reescrito: limpa no tempo quando o sistema deixa e ao voltar ao primeiro plano, não apaga o que foi copiado depois e avisa na cópia se o conteúdo pode ficar disponível. A 1.4 agora tem saída objetiva (`mobile/android/docs/clipboard.md` com "limpou"/"não limpou" por caso e o texto do aviso), e a 6.2 segue esse resultado. Artefatos atualizados: `specs/android-app/spec.md`, `design.md` (D7), `tasks.md` (1.4, 6.2), `INTENT.md`.
- [x] **[bloqueante]** (design D3, tasks 4.3) A selagem do `device.json` com `setUnlockedDeviceRequired` conflita com a trava ao apagar a tela? E se a chave do Keystore for perdida (o PIN foi removido)?
  - Elephant: não conflita, porque o arquivo só é aberto depois que o usuário desbloqueou o aparelho e abriu o app. O usuário decidiu exigir bloqueio de tela. Se a selagem ficar ilegível, o app pede nova entrada por QR ou Kit e mantém o `cache.db`. Requisito novo "Aparelho com bloqueio de tela", com dois cenários. Artefatos atualizados: `specs/android-app/spec.md`, `design.md` (D3), `tasks.md` (4.3), `INTENT.md`.
- [x] **[bloqueante]** (tasks 9.2, 9.3, 9.5) Ninguém sem contexto conclui essas tarefas: dependem de segredos, de um modo "sem publicar" e de um aparelho real.
  - Elephant: o `release.yml` já tem `workflow_dispatch` com a entrada `publish`, agora citada na 9.3 e no D13. A 9.2 diz que o usuário cadastra os segredos. A 9.5 diz que é feita pelo usuário com o agente, que o resultado vai para as notas e que sem aparelho real ela fica aberta. Artefatos atualizados: `tasks.md`, `design.md` (D13).
- [x] **[bloqueante]** (tasks 5.x a 7.x) Os testes de UI dependem de um "servidor de teste" que o CI não sobe, e de biometria simulada no emulador.
  - Elephant: os testes do daemon já sobem o servidor real no próprio processo, com um PostgreSQL de teste (`crates/omapasswd/tests/support`). Esse suporte vai para `crates/test-support` (tarefa 2.1) e é usado pelos testes do FFI, e o job `rust` do CI ganha um serviço PostgreSQL. As telas usam um `FakeVaultClient` com relógio injetável, sem servidor. A biometria fica atrás de um `BiometricGate` falso, e a real é conferida na 9.5. Artefatos atualizados: `design.md` (D15 novo, D13), `tasks.md` (2.1, 4.1, 5.x, 9.1).
- [x] **[importante]** (INTENT critério 3) Quem prova que as mudanças offline sincronizam sem perda e que o desktop as vê?
  - Elephant: a tarefa nova 3.4 faz isso com um teste de integração (FFI e uma segunda sessão do `core` na mesma conta, edição concorrente, merge por campo e versão perdedora no histórico), e a 9.5 confere à mão. Artefatos atualizados: `INTENT.md`, `tasks.md` (3.4), `specs/android-app/spec.md` (cenário "Mesmo item editado nos dois lados").
- [x] **[importante]** (INTENT critério 4) Como se verifica que as telas "se comportam como nos mockups", se o link pode mudar?
  - Elephant: testes de captura (Roborazzi) guardam as imagens no repositório, e a tarefa nova 8.3 registra em `mobile/android/docs/mockups.md` a comparação tela a tela. Daí em diante, a fonte de verdade passa a ser o repositório. Artefatos atualizados: `INTENT.md`, `design.md` (D15), `tasks.md` (4.2, 8.3).
- [x] **[importante]** (INTENT fora de escopo) Wi-Fi e SSH entram como itens? Gerar chave Ed25519 é escopo extra?
  - Elephant: entram como dados, com geração e importação de chave SSH, como já existe no desktop para esse tipo de item. Ficou escrito nas premissas do INTENT. Artefato atualizado: `INTENT.md`.
- [x] **[importante]** (INTENT, design D2, tasks 2.x) Ninguém autorizou refatorar o daemon do desktop, e as tarefas são vagas.
  - Elephant: o usuário aprovou mover a lógica para o `core` (registrado no INTENT). As tarefas foram quebradas por área (2.2 a 2.7), cada uma com os arquivos de origem no daemon, `desktop/bin/test` verde e `grep` para provar que não ficou duplicado. Artefatos atualizados: `INTENT.md`, `proposal.md`, `tasks.md`.
- [x] **[importante]** (INTENT critério 2) O INTENT trata os gatilhos de bloqueio como sempre ligados, mas a spec deixa desligar dois; o padrão de 10 minutos não é testado.
  - Elephant: o INTENT agora diz "por padrão" e cita os 10 minutos, e a 5.4 testa a inatividade com relógio falso e o gatilho desligado. Artefatos atualizados: `INTENT.md`, `tasks.md` (5.4).
- [x] **[importante]** (INTENT critério 5, design D13) O fluxo real de tag não é verificado, e uma falha do APK bloquearia a release do desktop. Publicaria um APK sem assinatura?
  - Elephant: o usuário escolheu bloquear a release se o APK falhar. Sem segredos, o job falha e nunca publica APK sem assinatura. A conferência na primeira tag ficou no Workflow follow-up. Artefatos atualizados: `INTENT.md`, `proposal.md`, `design.md` (D13), `tasks.md`.
- [x] **[importante]** (design D4, spec de biometria) O que acontece com a KEK quando a biometria é desativada, a senha muda no desktop ou o `BOOT_COUNT` falha?
  - Elephant: a tabela do D4 ganhou três linhas: `BOOT_COUNT` ilegível conta como reinício; chave de conta trocada faz a KEK e o envelope serem apagados e pede a senha; desativar a biometria ou sair apaga tudo. O requisito e um cenário novo ("Senha trocada no desktop") registram isso, e as tarefas 2.7 e 5.3 testam. Artefatos atualizados: `specs/android-app/spec.md`, `design.md`, `tasks.md`.
- [x] **[importante]** (spec "Entrar no aparelho") O que acontece se a entrada é interrompida, o convite é inválido ou a senha do Kit está errada?
  - Elephant: a entrada escreve numa pasta `.pending` renomeada só no fim, e o dispositivo é registrado só depois da senha. Cinco cenários novos e o D3 descrevem isso, e as tarefas 2.3 e 5.2 testam. Artefatos atualizados: `specs/android-app/spec.md`, `design.md`, `tasks.md`.
- [x] **[importante]** (design D5 e D9) A marca de "saída esperada" pode ficar ligada para sempre. E anexos offline e falta de espaço?
  - Elephant: a marca expira em 5 minutos ou quando o app volta sem resultado, e morre com o processo. Anexo offline entra na fila, e falta de espaço não deixa arquivo parcial. O app que já recebeu o anexo pode continuar lendo o que abriu: isso é inevitável quando se entrega um arquivo a outro app, e a cópia decifrada some ao travar. Artefatos atualizados: `design.md` (D5), `specs/android-app/spec.md` (dois cenários), `tasks.md` (2.4, 6.6).
- [x] **[importante]** (spec "Destravar com a senha mestra") O atraso crescente não tem curva nem dono, e matar o app o zera.
  - Elephant: a curva é a do desktop (`unlock_delay`: 1, 2, 4… até 30 s, a partir da terceira falha), guardada pelo `core` na pasta da conta. Requisito e cenário novo; tarefas 2.2 e 5.3. Artefatos atualizados: `specs/android-app/spec.md`, `design.md` (D5), `tasks.md`.
- [x] **[importante]** (spec de sync) Faltam cenários para celular revogado, conflito de edição, relógio errado, e "poucos segundos" não é testável.
  - Elephant: cenários novos para celular revogado, mesmo item editado nos dois lados e relógio do aparelho errado (aviso do TOTP, como na spec `totp`). "Poucos segundos" virou "até 10 segundos com os avisos do servidor". A janela de 5 minutos do QR é medida pelo servidor, não pelo relógio do celular. Artefatos atualizados: `specs/android-app/spec.md`, `tasks.md` (3.3, 6.3, 7.4).
- [x] **[importante]** (spec vs tasks) Cenários sem tarefa: chave do servidor trocada, fork, cliente desatualizado, Android antigo, atualizar por cima, cofre pessoal, 14 dias, QR expirado, tipo de dispositivo celular.
  - Elephant: cada um tem tarefa agora. Chave trocada, QR expirado e tipo celular ficam na 2.3 e na 5.2; fork, na 7.4; desatualizado, na 6.1; cofre pessoal, na 7.3; 14 dias, na 2.7 e na 5.3; atualizar por cima, na 9.5. O "Android antigo" é garantido pelo `minSdk 34` da 1.3 e não precisa de teste próprio. Artefato atualizado: `tasks.md`.
- [x] **[menor]** (proposal vs D13) O `bin/version-bump` muda ou não?
  - Elephant: não muda. O Gradle lê `VERSION` direto, e a proposta foi corrigida. Artefato atualizado: `proposal.md`.
- [x] **[menor]** (tasks 8.2, 6.2) Onde ficam os registros manuais, e os testes esperam 90 s reais?
  - Elephant: o TalkBack fica registrado em `mobile/android/docs/acessibilidade.md`. Os testes usam relógio injetável e não esperam tempo real. Artefatos atualizados: `tasks.md`, `design.md` (D15).
- [x] **[menor]** (tasks 1.3, 3.4) A 1.3 pede emulador antes de o CI existir, e a antiga 3.4 repetia a 9.5.
  - Elephant: a 1.3 diz que roda num emulador local. A antiga 3.4 virou só o clippy (3.5), e a 3.4 nova é o teste de integração do sync. Artefato atualizado: `tasks.md`.
- [x] **[menor]** (INTENT, spec "Ler QR de 2FA") A sugestão do login pelo emissor é escopo a mais?
  - Elephant: não. Ela está no mockup validado ("Encontrado pelo site do QR") e só usa a busca que já existe. Fica como está.

## Rodada 2 · 2026-12-18

Um goldfish de verificação conferiu as respostas da rodada 1 contra os artefatos e encontrou 8 pontos. Todos foram resolvidos nos artefatos, sem nova decisão do usuário.

- [x] **[importante]** (D4, D6, cenário "Senha trocada no desktop") Como o celular descobre a troca da chave de conta, se só sincroniza destravado?
  - Elephant: offline, o envelope antigo ainda abre a chave de conta antiga, que só decifra a cópia local antiga. A troca é descoberta no primeiro sync depois de destravar: o app trava, apaga a KEK e o envelope e pede a senha nova. O cenário, o requisito, o D4 e a 2.7 foram reescritos assim.
- [x] **[importante]** (INTENT critério, D13, 9.1) Onde o CI roda `cargo test --workspace` e `desktop/bin/test`?
  - Elephant: o job `rust` do `android.yml` agora roda `cargo test --workspace` e o clippy, com PostgreSQL. O `desktop/bin/test` precisa do Qt e continua local em cada passo da seção 2, como hoje; o INTENT diz isso.
- [x] **[importante]** (D3, "Bloqueio de tela removido") Como a nova entrada reaproveita o `cache.db`? E se for outra conta, ou sobrar registro órfão?
  - Elephant: na mesma conta, a renomeação troca só o `device.json`; numa conta diferente, a pasta antiga é apagada depois de confirmação. O registro antigo do aparelho fica na lista e pode ser revogado; o app avisa. D3, cenário e 2.3 atualizados.
- [x] **[importante]** (spec "Destravar com a senha mestra") O atraso começa depois de duas ou de três falhas?
  - Elephant: depois de três, como no `unlock_delay` do daemon (nenhum atraso nas três primeiras tentativas erradas; antes da quarta, 1 s; depois 2, 4… até 30 s). Requisito e 2.2 alinhados com o cenário.
- [x] **[importante]** (criar itens, 2.4, 3.2, 6.4) Quem gera e importa chave SSH, e como funcionam "Código 2FA" e "Senha" no "Novo item"?
  - Elephant: a geração e a importação saem de `daemon/ssh_keys.rs` para o `core` (2.4) e vão ao FFI (3.2). "Código 2FA" abre a leitura de QR, e "Senha" abre o Gerador, com "Salvar como login". Requisito "Cofre, busca e filtros" e tarefas 6.4 e 7.1 atualizados.
- [x] **[importante]** (INTENT critério, 4.2, 8.3) Quem gera as capturas de todas as telas, em que idiomas, e quem julga "confere"?
  - Elephant: a 8.3 completa as capturas de todas as telas do critério, em claro e escuro, pt-BR e inglês, mais cofre e item no tablet. O CI roda `verifyRoborazziDebug`, e o usuário julga cada linha de `docs/mockups.md`. D15 atualizado.
- [x] **[menor]** (privacidade da tela, delta `vault-unlock`, sair da conta) Quais tarefas verificam esses cenários?
  - Elephant: `FLAG_SECURE` é conferido num teste instrumentado (4.3); "Celular com chaves cadastradas" fica na 5.3, e "Segunda conta no celular" na 7.4; sair da conta tem um teste instrumentado com o FFI real que confere que nada ficou (7.4).
- [x] **[menor]** (Risks, proposal, 2.2) O que ainda estava desatualizado?
  - Elephant: o risco da área de transferência agora cita a decisão do usuário. O atraso virou função pura no `core`, e só o FFI persiste a contagem; o daemon continua em memória, então o desktop não muda de comportamento. A proposta diz isso, e a resposta da rodada 1 sobre o atraso fica corrigida aqui.
