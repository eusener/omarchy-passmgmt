# Design

## Context

O fluxo hoje (ver proposal.md, "Why"):

- `crates/server/src/identity.rs` → `spawn_attestor` chama `fetch_certificate(ATTEST_TLS_ADDR, host do PUBLIC_URL)`, com timeout de 10 s na conexão TCP e mais 10 s no TLS. O verificador `ObserveOnly` aceita qualquer certificado, e `observe()` o põe na frente da lista (até 5, por 30 dias) e assina a lista de novo. Depois de uma leitura bem-sucedida, o atestador espera 600 s. Só depois de uma falha de conexão ele espera 15 s.
- O host vem de `PUBLIC_URL` em `main.rs`, por `trim_start_matches("https://").split(['/', ':'])`. Isso não trata IPv6 entre colchetes nem normaliza maiúsculas ou o ponto final.
- `Identity::document()` devolve `None` quando a lista está vazia, e `/v1/identity` responde `ApiError::Unavailable` (503, `{"error":"unavailable","message":…}`).
- `crates/core/src/net.rs` → `probe()` transforma qualquer 503 em `NetError::NotReady`. `server_identity::check_attestation` devolve `CertificateNotAttested` quando o hash da conexão não está na lista.
- No daemon, `session.rs:379` transforma `AccountError::Net` em `MethodError(UNAVAILABLE, "servidor inacessível: {e}")`. O desktop mostra o `error.message` do daemon como veio (`desktop/src/daemonclient.cpp:101`), sem mapeamento de códigos no i18n. Foi assim que o usuário viu o erro de "não atestado". `session.rs:85` trata `Http` e `NotReady` como offline na sincronização.
- O `tests/e2e-dokploy.sh` usa um `defaultCertificate` igual ao do domínio (`localhost`), então o SNI errado nunca apareceu. O cadastro e a sincronização reais rodam por `cargo test -p omapasswd --test e2e -- --ignored`, com `OMAPASSWD_E2E_URL` e `OMAPASSWD_E2E_INVITES`.

Evidência coletada em 2026-12-17: o SHA-256 do certificado público é `cf09ed39…` (Let's Encrypt, `CN=passwd.castilho.dev.br`). A lista atestada tem 5 hashes, e o mais novo, `2fbad95f…`, é o "TRAEFIK DEFAULT CERT". No contêiner, `PUBLIC_URL=https://castilho.dev.br`.

## Goals / Non-Goals

**Goals:**
- Recusar, já no servidor, o certificado que não vale para o host público, e dizer por quê em três lugares: log, `/v1/identity` e cliente.
- Encurtar a janela do primeiro deploy, enquanto o certificado do domínio ainda não foi emitido.
- Dar ao administrador um diagnóstico de um comando só.

**Non-Goals:**
- Mudar o modelo de confiança do cliente ou o formato do `IdentityDocument` e da atestação assinada.
- Corrigir automaticamente o `PUBLIC_URL` (por exemplo, pelo `Host`). O host do `PUBLIC_URL` também é o RP ID do segundo fator e vai no link do convite, então trocá-lo em silêncio seria pior.
- Avisar sobre `Host` divergente nas requisições. A ideia foi considerada e retirada na revisão: o `Host` é controlado pelo cliente, com o limite de memória um scanner esconderia o aviso real, e a conferência de nome mais o `admin identity check` já apontam a causa.
- Encurtar o ciclo normal de 10 minutos depois de uma atestação válida.

## Decisions

### 1. Host público normalizado num lugar só

Uma função `public_host(url) -> Result<ServerName>` em `identity.rs` substitui o `split` de `main.rs`. Ela tira o esquema, o caminho e a porta, aceita IPv6 entre colchetes, passa para minúsculas e tira o ponto final. `main.rs` usa a mesma função para o SNI do atestador, para a conferência de nome, para o `admin identity check` e para `state.public_host` (RP ID), que mantém o mesmo valor de hoje nos casos comuns. Um `PUBLIC_URL` inválido gera um erro claro na subida, e o atestador não é iniciado. Com IP, o rustls não envia SNI, como hoje, e a conferência usa o SAN de IP.

### 2. Conferir o nome com `rustls-webpki`; exibir com `x509-parser`

`fetch_certificate` continua aceitando qualquer cadeia no handshake, porque o servidor só observa o proxy dele. Depois do handshake, o certificado folha passa por `webpki::EndEntityCert::try_from(&der)?.verify_is_valid_for_subject_name(&server_name)`. Essa função cobre DNS, IP e curinga pelo SAN e ignora o CN, como os navegadores.

- Dependências: `rustls-webpki = "0.103.16"` e `x509-parser = "0.18.1"` passam a ser diretas em `crates/server/Cargo.toml`. As duas já estão no grafo de produção do servidor: a primeira pelo `rustls`, a segunda pelo `webauthn-rs-core`. O `Cargo.lock` não ganha crate novo.
- O `x509-parser` serve só para exibir sujeito, emissor, SANs e validade no log e no `check`. Ele nunca decide a validade do certificado.
- *Alternativa:* comparar nomes à mão com `x509-parser`. Foi descartada: reimplementaria as regras de curinga e IP que o webpki já acerta.
- *Alternativa:* validar a cadeia por CA. Foi descartada: quebraria o homelab autoassinado.

### 3. Estado do atestador

`Identity` ganha `last_problem: Option<AttestProblem>`, com `Unreachable { addr, error }` e `NameMismatch { requested, subject, sans, sha256 }`.

- A conferência de nome acontece no laço do atestador, antes de `observe`, e o certificado divergente nunca entra em `certs`. `observe`/`observe_hash` mantêm a assinatura atual, que os testes usam com bytes fictícios, e limpam `last_problem`. Um `record_problem()` novo registra o problema.
- Se a lista já tem certificados válidos e uma leitura posterior diverge, a lista e a atestação publicada continuam valendo até os certificados saírem pela regra atual de 30 dias e 5 itens. `last_problem` fica preenchido, e o laço entra no ritmo rápido. Os clientes cujo certificado está na lista seguem funcionando. Os que recebem o certificado divergente veem "não atestado", que é verdade: o proxy está servindo um certificado que não é do domínio. Assim, uma leitura instável isolada, como um reinício do Traefik, não derruba ninguém.
- `/v1/identity`: com um documento publicado, responde 200 como hoje, mesmo com `last_problem`. Sem documento, responde 503 com um destes códigos:
  - `attestation_name_mismatch`, se `last_problem` for `NameMismatch`;
  - `attestation_pending` nos demais casos (nada lido ainda, ou proxy inacessível).
  O `message` traz um texto curto e fixo, sem dados do certificado.

### 4. Ritmo das leituras e do log

O laço fica numa função `run_attestor(identity, source, intervals)`, que recebe `AttestIntervals { ok: 600 s, fast: 15 s, slow: 45 s, fast_window: 5 min }` e uma fonte de certificado injetável (uma trait ou closure que devolve o DER). O `spawn_attestor` usa os valores reais e o `fetch_certificate`. Os testes passam intervalos em milissegundos e uma fonte controlada, e conseguem verificar o ritmo, a troca de certificado e o log sem esperar o tempo real.

- O intervalo é `ok` quando a última leitura atestou um certificado válido. Caso contrário, é `fast` durante os primeiros `fast_window` de problema e `slow` depois.
- Pior caso com o proxy servindo o certificado padrão: `slow` (45 s) mais um handshake bem-sucedido, que leva poucos ms. Isso fica dentro dos 60 s do cenário do Let's Encrypt. Os timeouts de 10+10 s só valem quando o proxy está inacessível, e então não há certificado a atestar.
- No log, `error!` sai quando o problema aparece ou muda: outro tipo, outro SHA-256 recebido ou outro erro de conexão. As repetições usam `debug!`. Na recuperação sai um `info!`. Os testes capturam os eventos com um subscriber de teste do `tracing`.

### 5. Cliente: códigos do 503 e mensagens

`probe()` lê só o campo `error` do corpo do 503 (com falha tolerada e o corpo limitado a 4 KiB) e mapeia:

- `attestation_name_mismatch` → `NetError::ServerMisconfigured`, com o texto fixo do cliente: "o servidor está mal configurado: o certificado dele não vale para o domínio configurado. Avise o administrador do servidor.";
- `attestation_pending`, código desconhecido ou corpo ilegível → `NetError::NotReady`, com o texto atual.

O `message` do servidor nunca é exibido. O 503 chega por um canal ainda não verificado, então um intermediário pode forjá-lo. Isso não abre brecha, porque ele só produz uma das duas mensagens fixas e nenhuma requisição além de `/v1/identity` é feita.

No daemon:
- `session.rs:379`: `AccountError::Net(NetError::ServerMisconfigured)` vira `MethodError(UNAVAILABLE, <texto fixo>)`, sem o prefixo "servidor inacessível". Os demais casos não mudam.
- `session.rs:85`: `ServerMisconfigured` entra no braço offline junto com `NotReady`.
- O desktop não muda, porque ele já mostra o `message` do daemon.

### 6. `admin identity check`

O comando roda na CLI (`identity_command`), sem banco. Ele lê `PUBLIC_URL` e `ATTEST_TLS_ADDR`, usa `public_host`, `fetch_certificate` e a conferência da decisão 2, e imprime:

```
PUBLIC_URL        https://castilho.dev.br   (host: castilho.dev.br)
ATTEST_TLS_ADDR   dokploy-traefik:443
Certificado       CN=TRAEFIK DEFAULT CERT  (emissor: CN=TRAEFIK DEFAULT CERT)
SANs              -
Validade          2026-12-13 → 2027-12-13
SHA-256           2fbad95f…
Resultado         NÃO vale para castilho.dev.br
Confira se DOMAIN (PUBLIC_URL) é o mesmo domínio cadastrado no proxy.
```

Códigos de saída: 0 quando vale, 1 quando não vale e 2 quando falta variável ou o proxy está inacessível. O terminal de contêiner do Dokploy herda o ambiente do serviço, então as variáveis existem lá. O código 2 cobre o `docker exec` num shell sem elas.

### 7. Testes de ponta a ponta

- **`crates/server/tests/identity.rs`:** um servidor TLS local (`tokio-rustls` + `rcgen`) cujo certificado pode ser trocado em tempo de execução. Ele alimenta `run_attestor` com intervalos curtos e cobre: o certificado padrão primeiro e o do domínio depois (cenário do Let's Encrypt), a divergência depois de uma atestação válida, o SAN de IP e o curinga.
- **`crates/omapasswd/tests`:** um teste do daemon que chama `account.register` contra um servidor de teste respondendo 503 `attestation_name_mismatch` (com `message` arbitrário) e confere o `message` exato do `MethodError`. Outro teste cobre a sincronização de uma conta já fixada (offline, sem alerta de identidade).
- **`tests/e2e-dokploy.sh`:** o arquivo `/tls/tls.yaml`, que o script já gera para o provider de arquivo do Traefik, deixa de ter `tls.stores.default.defaultCertificate` e passa a listar o certificado em `tls.certificates`. Assim o Traefik usa o padrão próprio para SNI desconhecido. A primeira rodada não muda: roda o `cargo test -p omapasswd --test e2e`. Na segunda, o script recria o serviço `server` com `PUBLIC_URL=https://errado.localhost` e confere três coisas:
  1. `curl -k https://localhost:$PORT/v1/identity` responde 503 com `"error":"attestation_name_mismatch"`;
  2. `admin identity check` sai com 1;
  3. depois de voltar o `PUBLIC_URL` e recriar o serviço, `/v1/identity` responde 200 em até 60 s.
  A mensagem do cliente fica com o teste do daemon, que é determinístico. O script continua exigindo o mesmo `ctr` (podman ou docker) e acesso à rede local.

## Risks / Trade-offs

- [Certificados autoassinados só com CN deixam de ser atestados] → A mudança está marcada como BREAKING operacional no proposal. O erro no log e o `admin identity check` dizem que falta o SAN, e o `self-hosting.md` mostra o `openssl` com `-addext subjectAltName`.
- [A normalização do host pode mudar o RP ID em configurações exóticas, como maiúsculas ou ponto final no `PUBLIC_URL`] → Isso afetaria chaves de segurança já registradas, que valem por RP ID. Mitigação: um teste garante que `state.public_host` é idêntico ao de hoje em `https://host`, `https://host/` e `https://host:porta`. Uma nota no `self-hosting.md` registra que maiúsculas e ponto final passam a ser normalizados.
- [Leituras a cada 15–45 s contra o proxy durante uma configuração errada longa] → Uma conexão TLS pela rede interna, com custo desprezível, e o log não se repete.
- [Código de erro do 503 forjado por um intermediário] → Só escolhe entre duas mensagens fixas. Nenhuma verificação é afrouxada, e nenhum texto do servidor chega à tela.
- [Clientes antigos] → Continuam vendo `NotReady` para qualquer 503.

## Migration Plan

1. Publicar a versão nova do servidor. A lista de certificados fica só em memória, então os certificados padrão atestados por engano somem na subida.
2. Nenhum cliente precisa de migração. Um cliente só fixa a chave quando o certificado da conexão dele está atestado. Com o certificado do domínio fora da lista, ninguém conseguiu fixar pelo domínio. Quem tivesse chegado pelo certificado padrão teria fixado a mesma chave legítima do servidor, que não muda.
3. Para o deploy afetado: corrigir `DOMAIN=passwd.castilho.dev.br` no Environment do Dokploy e fazer um novo deploy. Isso já resolve com a versão atual.
4. Gerar o convite de novo, ou usar o mesmo código com o endereço digitado à mão, porque o link antigo traz o servidor errado.
5. Rollback: voltar a imagem anterior. Não há migração de banco nem mudança de formato persistido.
