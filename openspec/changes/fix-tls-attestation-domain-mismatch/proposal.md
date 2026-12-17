# Proposal

## Why

Depois do deploy no Dokploy, "Criar conta" falha sempre com "o certificado TLS desta conexão não está atestado pelo servidor". O diagnóstico em `passwd.castilho.dev.br` mostrou a causa. O `DOMAIN` do Environment (`castilho.dev.br`) difere do domínio cadastrado em Domains (`passwd.castilho.dev.br`), então o atestador pede o certificado com o SNI errado. O Traefik responde com o "TRAEFIK DEFAULT CERT", e o servidor atesta esse certificado sem nenhum aviso. Hoje o servidor aceita atestar qualquer certificado que o proxy devolva. Com isso, um erro de configuração de uma linha vira uma falha silenciosa no servidor e um erro de TLS opaco no cliente, que parece interceptação.

## What Changes

- **O atestador só atesta certificados válidos para o host do `PUBLIC_URL`**, conferindo o nome pelo SAN (DNS ou IP, com curinga). Um certificado com outro nome, como o padrão do Traefik ou o de outro domínio, é descartado e gera um erro no log. O log diz o nome pedido, o sujeito e os SANs recebidos, e o que corrigir (`DOMAIN`/`PUBLIC_URL`).
- **Nova tentativa rápida**: enquanto não há certificado válido atestado, por falha de conexão ou nome divergente, o atestador tenta de novo a cada 15 s nos primeiros 5 minutos e depois a cada 45 s. Hoje, depois de qualquer leitura bem-sucedida, ele espera 10 minutos. Isso cobre o primeiro deploy, quando o Let's Encrypt ainda não emitiu o certificado e o proxy serve o padrão.
- **`/v1/identity` explica o 503**: sem atestação válida, a resposta traz um código (`attestation_pending` ou `attestation_name_mismatch`). O cliente mostra, no cadastro e na sincronização, uma mensagem fixa escolhida só pelo código: o servidor está mal configurado ou ainda preparando o certificado, em vez de "servidor inacessível: … não atestado". O texto enviado pelo servidor nunca é exibido.
- **Host público normalizado**: o host do `PUBLIC_URL` (minúsculas, sem porta nem ponto final, IPv6 entre colchetes) é calculado num lugar só e usado no SNI, na conferência de nome, no `check` e no RP ID.
- **Novo comando `omapasswd-server admin identity check`**: mostra `PUBLIC_URL`, `ATTEST_TLS_ADDR`, o certificado que o proxy apresenta para o host (sujeito, emissor, SANs, validade e SHA-256) e se ele vale para o domínio. Sai com 0 quando vale, 1 quando não vale e 2 quando falta configuração ou o proxy não responde.
- **Documentação e testes**: a página do Dokploy no `self-hosting.md` passa a exigir que `DOMAIN` seja igual ao domínio de Domains, com uma seção de diagnóstico. O `tests/e2e-dokploy.sh` deixa de depender de um `defaultCertificate` igual ao do domínio e cobre o caso do domínio errado.
- **BREAKING (operacional)**: certificados sem SAN para o host, aceitos hoje só pelo CN, deixam de ser atestados. Como os proxies e as CAs atuais emitem SAN, isso deve afetar só certificados autoassinados antigos ou feitos à mão.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `vault-crypto`: novas requisições que complementam "Chave de identidade do servidor", que continua igual: atestar só certificados válidos para o host público, tentar de novo rápido sem atestação válida e mostrar no cliente o motivo da falta de atestação.
- `accounts`: nova requisição de administração: o diagnóstico da atestação (`admin identity check`).

## Impact

- **Servidor** (`crates/server`): `identity.rs` (atestador: verificação de nome, intervalo de nova tentativa, estado do último problema), `lib.rs` e `error.rs` (503 com código), `main.rs` (`admin identity check` e o host normalizado). Novas dependências diretas: `rustls-webpki` e `x509-parser`. As duas já estão no grafo de produção (pelo rustls e pelo webauthn-rs), sem crate novo no `Cargo.lock`.
- **Núcleo do cliente** (`crates/core/src/net.rs`): lê o código do 503 e devolve novas variantes de `NetError`. **Daemon**: mensagens do cadastro e da sincronização em `session.rs`. O desktop não muda, porque já mostra o texto do daemon.
- **Protocolo**: o corpo do 503 de `/v1/identity` ganha um código de erro. Clientes antigos continuam tratando o 503 como "ainda não pronto".
- **Deploy e docs**: `docs/self-hosting.md` (Dokploy e solução de problemas), `deploy/.env.dokploy.example` e `tests/e2e-dokploy.sh`.
- **Correção imediata do usuário**, fora do código: no Environment do Dokploy, definir `DOMAIN=passwd.castilho.dev.br` e fazer um novo deploy. O link de cadastro do convite também usa o `PUBLIC_URL`, então convites gerados antes da correção trazem o servidor errado no link. O código do convite continua válido.
