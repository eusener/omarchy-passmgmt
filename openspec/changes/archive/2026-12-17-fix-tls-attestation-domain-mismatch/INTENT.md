---
change: fix-tls-attestation-domain-mismatch
created: 2026-12-17
depends_on: []
---

# Intent: erro de TLS ao criar conta depois do deploy

## Pedido original

> ao clicar em criar conta no cliente após efetuar o deploy no servidor e gerar o convite estou recebendo um erro de tls do servidor

## Problema

O administrador fez o deploy do servidor no Dokploy, gerou um convite e, ao clicar em "Criar conta" no app, recebe "o certificado TLS desta conexão não está atestado pelo servidor". O erro não some com o tempo.

O diagnóstico feito em 2026-12-17 contra `passwd.castilho.dev.br` mostrou a causa. No Environment do Dokploy, `DOMAIN` (e portanto `PUBLIC_URL`) é `castilho.dev.br`, enquanto o domínio cadastrado em Domains, que é o que o cliente usa, é `passwd.castilho.dev.br`. Com isso:

- o servidor pede ao Traefik o certificado com o nome errado (SNI `castilho.dev.br`);
- o Traefik não tem certificado para esse nome e devolve o "TRAEFIK DEFAULT CERT";
- o servidor atesta esse certificado sem reclamar;
- o cliente recebe o certificado do Let's Encrypt de `passwd.castilho.dev.br`, que não está na atestação, e recusa a conexão.

Nada aponta a configuração errada. O servidor não registra nenhum erro, o `/v1/identity` responde 200, e o cliente mostra uma mensagem que parece interceptação. O link de cadastro do convite também sai com o servidor errado.

## Objetivo

Um erro de configuração como esse deve ser apontado pelo servidor, com a causa e o que corrigir, em vez de virar um "erro de TLS" opaco no cliente. Depois de corrigida a configuração, criar a conta deve funcionar.

## Fora de escopo

- Corrigir o Environment do Dokploy deste usuário. É uma ação manual dele: `DOMAIN=passwd.castilho.dev.br` e novo deploy.
- Afrouxar a verificação do cliente, por exemplo aceitar CA pública ou certificado não atestado. O modelo de confiança pela chave fixada continua igual.
- Tirar a dependência de `DOMAIN`/`PUBLIC_URL`, por exemplo inferindo o domínio pelo cabeçalho Host.
- Trocar o proxy (Traefik ou Caddy) ou o mecanismo de atestação por outro.
- Avisar sobre `Host` divergente nas requisições. A ideia foi retirada na revisão: o cabeçalho é controlado pelo cliente e não está nos critérios.

## Critérios de sucesso

- Com `PUBLIC_URL` apontando para um nome que não está no certificado servido pelo proxy, o servidor não atesta esse certificado e registra no log um erro com o nome pedido, o certificado recebido e a variável a corrigir.
- Nessa situação, o cliente mostra ao clicar em "Criar conta" uma mensagem que diz que o servidor está mal configurado, e não que o certificado não está atestado.
- O administrador tem um comando no contêiner que mostra `PUBLIC_URL`, `ATTEST_TLS_ADDR`, o certificado que o proxy apresenta e se ele vale para o domínio.
- Logo depois do primeiro deploy, enquanto o Let's Encrypt ainda não emitiu o certificado, o servidor tenta de novo em segundos, não em 10 minutos.
- Com a configuração correta, criar a conta funciona como hoje. O e2e do Dokploy cobre os dois casos: a configuração correta e o domínio errado.
- A documentação do Dokploy deixa claro que `DOMAIN` precisa ser igual ao domínio de Domains e mostra como diagnosticar.

## Premissas e restrições

- A causa confirmada é o `DOMAIN` divergente. A change também precisa cobrir o caso vizinho, o certificado do Let's Encrypt ainda não emitido logo depois do deploy, porque o sintoma é o mesmo.
- Certificados sem SAN (só CN) são raros e já recusados pelos navegadores. Exigir que o nome bata pelo SAN é aceitável para homelab: Caddy, Traefik, Let's Encrypt, mkcert e o `openssl` com `-addext` geram SAN.
- A mensagem de erro de configuração chega ao cliente por um canal ainda não verificado. Ela serve só para diagnóstico, é escolhida pelo código (nunca é texto do servidor) e não pode afrouxar nenhuma verificação.
- `depends_on` vazio: não há outra change ativa (`build-omapasswd-v1`, de onde vêm o atestador, o `self-hosting.md` e o `e2e-dokploy.sh`, já foi arquivada).
- A mensagem do cliente chega à tela pelo `message` do daemon, que o desktop mostra como veio. Por isso a verificação "ao clicar em Criar conta" é feita no daemon (`account.register`).
