# Tasks

As tarefas marcadas com **(usuário)** dependem de acesso à VPS, ao painel do Dokploy ou à conta do GitHub: o agente dá o comando, e o usuário executa e cola a saída. "Anotar" é escrever na seção "Verificação na VPS", a criar no fim do `REVIEW.md` desta change.

## 1. Antes de mudar o compose

- [ ] 1.1 **(usuário)** Na VPS, rodar `uname -m`, `free -m` e `journalctl -k | grep -i oom`, e anotar as saídas. Verificar: a arquitetura é `x86_64`; se não for, parar e rever a proposta. A falta de registro de OOM não bloqueia o resto.
- [ ] 1.2 **(usuário)** Conferir o que o passo 1 do Migration Plan preparava, já depois do Deploy. Verificar e anotar: se `docker image ls omapasswd-server` mostra a tag `antes`, ou que a volta rápida à versão compilada na VPS não existe mais. O Auto Deploy pode ficar ligado, por decisão do usuário. (Ajustada em 2026-12-22: o Deploy foi feito sem registro da impressão digital e do commit de antes.)

## 2. Imagem enxuta

- [x] 2.1 Trocar o `.dockerignore` por uma lista de permitidos (`Cargo.toml`, `Cargo.lock`, `crates/`) e tirar do `deploy/Dockerfile` todo `apt-get`, com o binário sem símbolos e o argumento `CARGO_BUILD_JOBS`, repassado pelo `deploy/compose.yaml` e descrito no `deploy/.env.example` (decisões 5 e 6). Verificar: `docker build -f deploy/Dockerfile .` conclui com e sem `--build-arg CARGO_BUILD_JOBS=1`, e a saída do BuildKit mostra menos de 5 MB de contexto numa cópia com `target/` e `mobile/` compilados.
- [x] 2.2 Criar `tests/server-image.sh <imagem>` com as conferências das decisões 2 e 6, limpando tudo no fim. Verificar: passa com a imagem da 2.1 e falha com a imagem antiga, por causa dos pacotes a mais e dos símbolos.
- [x] 2.3 Rodar `tests/e2e.sh`, para conferir que o `deploy/compose.yaml` continua compilando e funcionando. Corrigir em `docs/self-hosting.md` a memória pedida: 1 GB basta para rodar, mas compilar pede cerca de 1,5 GB livres, ou 1 GB com `CARGO_BUILD_JOBS=1`. Verificar: o script termina em "e2e: ok".

## 3. Compose do Dokploy

- [x] 3.1 Em `deploy/compose.dokploy.yaml`, trocar `build` pela imagem com versão (decisão 3) e adicionar os limites (decisão 4). Documentar `OMAPASSWD_VERSION`, `SERVER_MEMORY` e `SERVER_CPUS` no `deploy/.env.dokploy.example`. Verificar com `docker compose config`: não há `build`, a imagem é a da versão do `VERSION`, e as três variáveis mudam o resultado.
- [x] 3.2 Fazer o `bin/version-bump` atualizar a versão da imagem no compose e incluí-lo no commit de versão. Verificar com um teste novo em `tests/test_version_bump.py`: o padrão muda, e a mudança está no commit da tag.
- [x] 3.3 Fazer o `tests/e2e-dokploy.sh` compilar por arquivo sobreposto (decisão 7) e conferir com `docker inspect` os limites padrão. Com o servidor no ar, rodar sem o arquivo de build o comando do Dokploy (`up -d --build --remove-orphans`), com e sem `--pull always`, e `OMAPASSWD_VERSION=0.0.0`: os dois devem falhar, com `/healthz` respondendo `ok` durante e depois. Verificar: o script termina em "e2e dokploy: ok".
- [x] 3.4 Acrescentar ao `crates/omapasswd/tests/e2e.rs` um teste de carga ignorado por padrão, rodado pelo `tests/e2e-dokploy.sh`: com uma conta criada por convite, envia três anexos de 50 MiB e faz dez logins ao mesmo tempo, e depois baixa um deles três vezes em paralelo. O script confere depois `RestartCount` 0 e `OOMKilled` falso, e imprime o pico (`memory.peak` do cgroup). Verificar: todos os pedidos concluem, e o pico fica abaixo de 80% do limite. Se passar disso, subir o padrão no compose, no exemplo e na spec. Anotar o pico na decisão 4.

## 4. Publicação

- [x] 4.1 Criar `bin/server-image-check` (decisão 2), com testes em `tests/test_server_image_check.py` contra um registro falso em HTTP local, e incluí-los no `just check`. Verificar: os testes cobrem tag fora do formato, tag diferente de `VERSION`, 404 (libera), 200 (já publicada), 401, 500 e sem conexão (recusam).
- [x] 4.2 Criar `.github/workflows/server-image.yml` (decisão 2). Verificar: no PR desta change, o job `build` passa com o `tests/server-image.sh`, o `publish` não roda, e o log mostra o código do GHCR para o pacote inexistente. Se não for 404, implementar a entrada `first` antes do merge.
- [x] 4.3 Atualizar `docs/self-hosting.md` (seção Dokploy e "Atualizar"), `docs/admin.html` (requisitos, arquivos, Deploy, Atualizar e erros) e README (Versões e Testes). Verificar que o guia do Dokploy cobre, item a item: de onde vem a imagem; Auto Deploy desligado e esperar o workflow; erro de download por imagem inexistente ou pacote privado; escolher e voltar versão; limites e como reconhecer `OOMKilled`; limpeza do cache antigo; build local em ARM; e que nenhum trecho dele diz que o Dokploy compila a imagem.

## 5. Primeira versão na VPS (depois do merge)

- [x] 5.1 **(usuário)** Seguir os passos 2 a 4 do Migration Plan. Verificar: o workflow da tag passa, `docker pull` da imagem nova funciona sem login, `tests/server-image.sh` passa com ela, e repetir o workflow para a mesma tag falha dizendo que a versão já foi publicada.
- [ ] 5.2 **(usuário)** Conferir o Deploy já feito. Anotar e verificar: o log do Deploy não mostra compilação; `/healthz` responde `ok`, e a imagem em uso ou `/v1/info` traz a versão nova; os outros serviços da VPS estão no ar; um app que já usava o servidor sincroniza sem confirmar nada, o que mostra que a identidade é a mesma; e `docker inspect` mostra os limites. (Ajustada em 2026-12-22: o tempo fora do ar e a memória durante o Deploy não foram medidos, e o usuário aceitou a queda.)
- [ ] 5.3 **(usuário)** Limpar o cache e as imagens antigas (passo 6). Verificar: `docker system df` mostra o cache de build menor, e o servidor continua no ar.
