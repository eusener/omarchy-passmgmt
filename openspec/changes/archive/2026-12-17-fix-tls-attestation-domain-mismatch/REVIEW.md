---
change: fix-tls-attestation-domain-mismatch
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-17

- [x] **[importante]** (design.md 2/3, spec vault-crypto) Se já há certificado válido atestado e uma leitura posterior diverge, o laço espera 600 s ou 15/60 s? "Atestação válida" é a última leitura ou a lista? O comportamento não tinha cenário.
  - Elephant: o intervalo depende da última leitura. A lista continua publicada até sair pela regra de 30 dias e 5 itens, e o ritmo passa para rápido. Artefatos atualizados: `design.md` (decisões 3 e 4), novo cenário "Certificado divergente depois de uma atestação válida" na spec `vault-crypto`, teste na task 1.5.
- [x] **[importante]** (tasks 1.4, spec "Nova tentativa rápida") Como testar os limites de 60 s, a falta de repetição no log e a recuperação sem esperar o tempo real? O limite de 60 s é atingível com os timeouts de 10+10 s?
  - Elephant: os intervalos e a fonte de certificado passam a ser injetáveis (`run_attestor` com `AttestIntervals`), e o log é capturado por um subscriber de teste. O intervalo lento caiu de 60 s para 45 s. Os timeouts só valem com o proxy inacessível, quando não há certificado a atestar. Artefatos: `design.md` (decisão 4), spec (45 s e cenário "Recuperação"), task 1.5.
- [x] **[importante]** (INTENT, critério 2; tasks 2.3) Qual é o caminho real até a tela de "Criar conta"? A task do desktop era condicional, e nada verificava a UI.
  - Elephant: o desktop mostra o `error.message` do daemon como veio (`daemonclient.cpp:101`), sem i18n de códigos. Hoje o daemon prefixa "servidor inacessível: …" (`session.rs:379`). O novo erro passa a ter texto fixo sem esse prefixo, e o teste do daemon confere o texto exato de `account.register`. Artefatos: `design.md` (Context e decisão 5), task 2.3, premissa no `INTENT.md`, `proposal.md` (Impact).
- [x] **[importante]** (design 6, spec accounts, INTENT) O aviso de Host divergente era escopo a mais, usava um cabeçalho controlado pelo cliente (injeção no log) e, com o limite de 16, um scanner esconderia o aviso real.
  - Elephant: concordo. O aviso foi retirado: ele não está nos critérios, e a conferência de nome mais o `admin identity check` já apontam a causa. Artefatos: `proposal.md`, spec `accounts`, `design.md` (Non-Goals), `tasks.md` (antiga 3.2 removida), `INTENT.md` (fora de escopo).
- [x] **[importante]** (design 1, tasks 1.2) O `PUBLIC_URL` com porta, IPv6, maiúsculas ou ponto final é normalizado igual em todos os usos?
  - Elephant: a nova função `public_host()` é usada no SNI, na conferência, no `check` e no RP ID, e um teste garante que o RP ID não muda nos casos comuns. Artefatos: `design.md` (decisão 1 e risco do RP ID), cenário "Endereço público com porta ou maiúsculas", task 1.2.
- [x] **[importante]** (tasks 4.2, design 7) Faltava dizer como o e2e faz o cadastro, que arquivo do Traefik muda, o que a segunda rodada compara e o que o ambiente precisa.
  - Elephant: o cadastro real roda por `cargo test -p omapasswd --test e2e`. Muda o `/tls/tls.yaml` (`defaultCertificate` → `tls.certificates`), e a segunda rodada confere o 503 por `curl -k` e o `check` com saída 1. A mensagem do cliente fica com o teste determinístico do daemon. O ambiente exige `ctr` (podman ou docker). Artefatos: `design.md` (decisão 7), task 4.2.
- [x] **[importante]** (tasks 1.1, design 1) A escolha do parser x509 ficou aberta, e "sem crate novo no lock" podia falhar.
  - Elephant: o `x509-parser` 0.18.1 já é dependência de produção pelo `webauthn-rs-core`, e o `rustls-webpki` pelo rustls (conferido com `cargo tree -i`). As duas viram diretas sem crate novo. Artefatos: `design.md` (decisão 2), task 1.1, `proposal.md` (Impact).
- [x] **[importante]** (Migration Plan) Clientes que confiaram na atestação errada ficam em mau estado?
  - Elephant: não. Um cliente só fixa a chave se o certificado da conexão estiver atestado. Com o certificado do domínio fora da lista, ninguém fixou pelo domínio, e quem chegasse pelo certificado padrão fixaria a mesma chave legítima. Artefato: `design.md` (Migration Plan, item 2).
- [x] **[importante]** (spec vault-crypto) O que acontece com contas já configuradas durante o erro (sincronização)?
  - Elephant: ficam offline com a mesma mensagem, sem alerta de identidade e sem apagar estado. Artefatos: cenário "Conta já configurada conecta durante o erro", `design.md` (decisão 5), teste na task 2.3.
- [x] **[menor]** (design 4) O cliente exibe o `message` do servidor (phishing por um 503 forjado)? O texto citava um comando que o usuário final não roda.
  - Elephant: o cliente usa só o código, com corpo limitado a 4 KiB, e mostra texto fixo que manda avisar o administrador. Artefatos: cenário "Texto do servidor ignorado", decisão 5, task 2.2.
- [x] **[menor]** (spec accounts, tasks 3.1) Faltavam testes para o proxy inacessível e as variáveis ausentes, e os códigos de saída eram vagos.
  - Elephant: os códigos são 0, 1 e 2, com o cenário "Configuração ausente". A task 3.1 testa os quatro casos. Artefatos: spec `accounts`, `design.md` (decisão 6), task 3.1.
- [x] **[menor]** (tasks 5.1) O SAN de IP e o curinga não passavam por nenhum teste de integração.
  - Elephant: a nova task 1.6 cobre os dois com um TLS local e o `fetch_certificate` real.
- [x] **[menor]** (INTENT, depends_on) `depends_on: []` está correto?
  - Elephant: sim. Não há outra change ativa, e `build-omapasswd-v1` já foi arquivada. Registrado nas premissas do `INTENT.md`.
