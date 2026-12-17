# Tasks

## 1. Conferência de nome e ritmo do atestador (servidor)

- [x] 1.1 Declarar `rustls-webpki = "0.103.16"` e `x509-parser = "0.18.1"` em `crates/server/Cargo.toml` (design, decisão 2). Verificar com `cargo build -p omapasswd-server` e `git diff Cargo.lock`: nenhum crate novo, só as arestas novas.
- [x] 1.2 Criar `public_host(url)` em `identity.rs` (decisão 1) e usá-la em `main.rs` para o atestador e para `state.public_host`, com erro claro na subida para `PUBLIC_URL` inválido. Verificar com testes unitários: `https://host`, `https://host/`, `https://host:8443`, `https://Host.Example.` → `host.example`, `https://[::1]:443` e `https://10.0.0.5`. `state.public_host` não muda nos três primeiros casos.
- [x] 1.3 Criar `cert_valid_for(der, &ServerName)` com o webpki e `cert_summary(der)` com o `x509-parser` (sujeito, emissor, SANs, validade, SHA-256). Verificar com testes unitários usando certificados do `rcgen`: nome exato, curinga, SAN de IP, nome divergente e só CN, este recusado.
- [x] 1.4 Acrescentar `AttestProblem` e `last_problem` em `Identity`, com `record_problem()` e `problem()`. `observe`/`observe_hash` limpam o problema e mantêm a assinatura (decisão 3). Verificar com teste em `crates/server/tests/identity.rs`: depois de um `NameMismatch` sem certificados, `document()` é `None` e `problem()` traz o nome pedido; depois de `observe`, `problem()` é `None`.
- [x] 1.5 Extrair o laço para `run_attestor(identity, source, AttestIntervals)` com a fonte de certificado injetável (decisão 4) e fazer `spawn_attestor` usar os valores reais (600 s, 15 s, 45 s, 5 min). Regras: conferir o nome antes de `observe`; intervalo `ok` só depois de uma leitura que atestou; `error!` só quando o problema aparece ou muda, e `info!` na recuperação. Verificar com testes que usam intervalos em ms, uma fonte controlada e um subscriber de teste do `tracing`:
  - certificado padrão e depois o do domínio: atestado na leitura seguinte, dentro de `slow`;
  - divergência persistente por muitas leituras: um único `error!`;
  - divergência depois de uma atestação válida: a lista continua publicada, e o ritmo passa para rápido;
  - recuperação: um único `info!`, e o intervalo volta a `ok`.
- [x] 1.6 Teste de integração em `crates/server/tests/identity.rs` com um servidor TLS local (`tokio-rustls` + `rcgen`) e `fetch_certificate` real: um certificado com SAN de IP e `PUBLIC_URL` com IP é atestado, e um certificado curinga vale para o subdomínio. Verificar com `cargo test -p omapasswd-server --test identity`.
- [x] 1.7 Atualizar o comentário de topo de `identity.rs` e a seção de atestação de `docs/crypto.md` com a regra do nome pelo SAN e o ritmo de nova tentativa. Verificar relendo que os dois descrevem o comportamento implementado.

## 2. Motivo do 503 em `/v1/identity` e no cliente

- [x] 2.1 Em `crates/server/src/error.rs`, criar `ApiError::AttestationPending` (503 `attestation_pending`) e `ApiError::AttestationNameMismatch` (503 `attestation_name_mismatch`), com `message` fixo. O handler `identity_document` de `lib.rs` responde 200 com documento publicado e, sem documento, um dos dois conforme `problem()` (decisão 3). Verificar com teste de rota em `crates/server/tests/identity.rs` nos três estados: sem leitura, com nome divergente e com atestação válida mais problema posterior (200).
- [x] 2.2 Em `crates/core/src/net.rs`, fazer `probe()` ler só o campo `error` do 503, com o corpo limitado a 4 KiB e falha tolerada, e criar `NetError::ServerMisconfigured` com o texto fixo da decisão 5. Verificar com testes em `crates/core` contra um servidor HTTP local com cada variante (código de nome divergente com `message` arbitrário, pendente, desconhecido, corpo vazio). O texto exibido nunca contém o `message` recebido, e nenhuma requisição além de `/v1/identity` é feita.
- [x] 2.3 No daemon (`crates/omapasswd/src/daemon/session.rs`), mapear `AccountError::Net(ServerMisconfigured)` para `MethodError(UNAVAILABLE, <texto fixo>)` sem o prefixo "servidor inacessível" (linha ~379) e incluir `ServerMisconfigured` no braço offline de `connect` (linha ~85). Verificar com dois testes em `crates/omapasswd/tests`: `account.register` contra o servidor de teste com nome divergente devolve exatamente o texto fixo; uma conta já fixada fica offline com o mesmo texto, sem alerta de identidade e com os arquivos locais intactos.
- [x] 2.4 Confirmar que a interceptação continua recusada: `interceptor_certificate_is_refused` e os testes de `crates/omapasswd/tests/adversarial.rs` passam sem mudanças. Verificar com `cargo test -p omapasswd-core server_identity` e `cargo test -p omapasswd --test adversarial`.

## 3. Diagnóstico do administrador

- [x] 3.1 Implementar `omapasswd-server admin identity check` em `crates/server/src/main.rs` (`identity_command`) com a saída da decisão 6 e os códigos 0, 1 e 2. Atualizar a mensagem de uso para `[show|rotate|check]`. Verificar com testes de integração que rodam o binário (`env!("CARGO_BIN_EXE_omapasswd-server")`) contra o TLS local da 1.6 em quatro casos: certificado certo (0), certificado errado (1), porta fechada (2) e sem `ATTEST_TLS_ADDR` (2).
- [x] 3.2 Documentar `admin identity check` em `docs/admin.html` e no `docs/self-hosting.md`. Verificar que o comando e os códigos de saída documentados são os implementados.

## 4. Deploy, documentação do Dokploy e e2e

- [x] 4.1 Em `docs/self-hosting.md` (Dokploy) e `deploy/.env.dokploy.example`, deixar explícito que `DOMAIN` precisa ser idêntico ao domínio cadastrado em Domains. Criar a seção "Servidor mal configurado / certificado não atestado" com `admin identity check`, a comparação por `openssl s_client -servername` e o certificado sem SAN (`-addext subjectAltName`). Registrar que convites gerados com o `DOMAIN` errado têm link errado, mas o código continua válido. Verificar relendo o passo a passo contra o `compose.dokploy.yaml`.
- [x] 4.2 Ajustar `tests/e2e-dokploy.sh` como na decisão 7: tirar o `defaultCertificate` do `/tls/tls.yaml` e passar a usar `tls.certificates`. Acrescentar a segunda rodada (recriar `server` com `PUBLIC_URL=https://errado.localhost`, conferir o 503 `attestation_name_mismatch` por `curl -k` e `admin identity check` com saída 1) e a volta ao `PUBLIC_URL` certo, com `/v1/identity` em 200 em até 60 s. Verificar rodando `tests/e2e-dokploy.sh` numa máquina com podman ou docker: as duas rodadas terminam em "e2e dokploy: ok".

## 5. Verificação integrada

- [x] 5.1 Rodar `cargo test --workspace`, `cargo clippy --workspace -- -D warnings` e `tests/e2e.sh` (Caddy, `DOMAIN=localhost`, CA interna com SAN `localhost`), e confirmar que o fluxo com Caddy continua atestando, cadastrando e sincronizando.
- [x] 5.2 Registrar a mudança operacional (certificados só com CN deixam de ser atestados; o host do `PUBLIC_URL` é normalizado) numa nota em `docs/self-hosting.md`, já que o projeto não tem changelog. Validar a change com `openspec validate fix-tls-attestation-domain-mismatch --strict`.

## Workflow follow-up

- No servidor do usuário: corrigir `DOMAIN=passwd.castilho.dev.br` no Environment do Dokploy, fazer um novo deploy, conferir com `omapasswd-server admin identity check` (depois desta versão) ou com `curl https://passwd.castilho.dev.br/v1/identity`, e gerar um convite novo (o link do anterior aponta para `castilho.dev.br`).
- Arquivar a change depois da implementação e da revisão.
