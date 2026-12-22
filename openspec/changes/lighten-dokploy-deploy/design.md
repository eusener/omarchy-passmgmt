# Design

## Context

Motivação em `proposal.md`. O que existe hoje:

- `deploy/Dockerfile` copia o repositório inteiro (`COPY . .`), instala `libssl-dev` e compila com o perfil `release` (thin LTO, `codegen-units = 1`). A imagem final é `debian:bookworm-slim` com `ca-certificates`, `libssl3` e o binário, 96 MB.
- O binário não usa OpenSSL: não há `openssl-sys` no `Cargo.lock`, e o `ldd` mostra só libc, libm e libgcc. O servidor não lê os certificados raiz do sistema: a conexão com o banco é `NoTls`, e a atestação só lê o certificado do proxy.
- `COPY . .` leva o `rust-toolchain.toml`, que faz o rustup baixar rustfmt, clippy e os alvos do Android dentro do build.
- As tags `vX.Y.Z` são criadas por `bin/version-bump`. O `release.yml` só roda numa tag com `RELEASE_ENABLED`; hoje ele é disparado à mão.
- O Dokploy roda `docker compose … up -d --build --remove-orphans` (com `--pull always` se "Pull Images" estiver ligado). Com tag flutuante, há relato de contêiner que não é recriado depois do pull ([Dokploy #6263](https://github.com/Dokploy/dokploy/issues/6263), v0.31.6, em aberto).

Pico de memória do compilador (memória anônima do cgroup, `cargo build --release -p omapasswd-server`, do zero, 2026-12-22):

| Configuração | Pico | Tempo |
|---|---|---|
| 6 processos | 1405 MiB | 113 s |
| 2 processos | 1359 MiB | 147 s |
| 2 processos, sem LTO | 1270 MiB | 205 s |
| 1 processo | 856 MiB | 305 s |

Os tempos são só referência: foram medidos numa máquina de 6 núcleos que fazia outras coisas. Só compilar com um processo reduz bastante o pico.

## Goals / Non-Goals

**Goals:**
- Tirar a compilação da VPS, com versões de imagem imutáveis.
- Manter o build local funcionando com o mesmo Dockerfile.

**Non-Goals:**
- Reduzir o pico da compilação no CI.
- Imagem sem shell (distroless).

## Decisions

**1. Compilar no GitHub Actions e publicar no GHCR.** Alternativas: compilar na VPS com um processo (0,86 GiB por pelo menos 5 minutos a cada Deploy, ao lado do banco e do Traefik, e sem teto garantido, porque o BuildKit ignora `--memory`), ou o Build Server do Dokploy (a documentação diz que não vale para Compose). O GHCR usa o `GITHUB_TOKEN`, sem segredo novo, e é grátis para pacotes públicos.

**2. Workflow próprio, `server-image.yml`.**
- `pull_request` com mudanças em `crates/`, `Cargo.*`, `rust-toolchain.toml`, `deploy/Dockerfile`, `.dockerignore`, `tests/server-image.sh`, `bin/server-image-check` ou no workflow: job `build`, com `contents: read` e `packages: read`, compila e testa.
- `push` de tag `vX.Y.Z` e `workflow_dispatch` com `tag` (para repetir uma publicação que falhou): job `publish`, com `packages: write`. Ele faz checkout de `refs/tags/<tag>`, e o Dockerfile e os scripts saem dessa tag. Branch e commit avulso não são aceitos. Confere, compila, testa e só então envia.
- As conferências ficam num script testável, `bin/server-image-check <tag>`: formato `vX.Y.Z`, igualdade com `VERSION`, e a consulta do manifesto no registro. A consulta usa o `GITHUB_TOKEN`. Só um 404 libera; 200 quer dizer já publicada, e qualquer outra resposta é erro. O que o GHCR responde ao `GITHUB_TOKEN` para um pacote que nunca existiu ainda não foi confirmado (sem login, a resposta não é 404). Por isso o job `build` do PR, com `packages: read`, faz a mesma consulta e mostra o código. Se não for 404, a primeira publicação usa a entrada `first` do disparo manual, que aceita só esse código específico.
- `concurrency` por tag, sem cancelar: a segunda execução espera e então encontra a imagem publicada.
- O teste da imagem é um script, `tests/server-image.sh <imagem>`, usado no CI e localmente. Ele confere o usuário 10001, que `admin identity show` funciona num volume vazio e que `admin identity check` executa pelo `sh`, que a lista do `dpkg-query -W` é igual à da imagem base, que não há `/src` nem `cargo`, que o binário não tem a seção `.symtab`, e que com um PostgreSQL temporário `/healthz` responde `ok` e `/v1/info` traz a versão de `VERSION`.
- Sem cache entre execuções: a compilação é uma camada só, que qualquer mudança em `crates/` invalida. Assim o workflow usa `docker build` puro, sem ações de terceiros, e publica exatamente a imagem testada.
- A imagem leva o rótulo `org.opencontainers.image.source`, que liga o pacote ao repositório.

A publicação na tag não depende de `RELEASE_ENABLED`, ao contrário do `release.yml`. O compose já aponta para a versão nova no commit da tag; se a imagem dependesse de um disparo manual, o compose da `main` ficaria quebrado até lá. O job não usa chaves de assinatura.

**3. Versão fixa no compose:** `image: ghcr.io/eusener/omapasswd-server:${OMAPASSWD_VERSION:-X.Y.Z}`, com o padrão mantido pelo `version-bump`. Alternativa: `latest`, que cairia no problema de o contêiner não ser recriado e esconderia a versão em uso. Com o número, a configuração muda a cada versão e o compose recria o contêiner. Sem a chave `build`, o `--build` do Dokploy não tem o que fazer.

**4. Limites por `deploy.resources.limits`:** `memory: ${SERVER_MEMORY:-1G}` e `cpus: "${SERVER_CPUS:-1.0}"`. O Compose aplica esses limites no `up`. O padrão veio da carga da spec, medida em 2026-12-22 com o contêiner em 2 GB: pico de 693, 746 e 791 MiB em três rodadas (`memory.peak`). A estimativa inicial, 768 MB, chegou a 715 MiB, sem margem. O servidor guarda o corpo inteiro do anexo (50 MiB) e o copia para a mensagem do banco, até uns 180 MiB por envio, e cada login gasta 19 MiB de Argon2. Baixar também passa o anexo inteiro pela memória, e entrou na medição. O servidor não limita envios simultâneos, e só contas autenticadas enviam anexos. Acima disso o contêiner pode ser encerrado e reiniciado, sem afetar o resto da VPS. Limitar a concorrência mudaria o servidor e fica de fora. O `tests/e2e-dokploy.sh` repete a carga e exige 20% de folga. Só no compose do Dokploy: no do Caddy a máquina costuma ser dedicada.

**5. Dockerfile sem `apt-get`.** Saem `libssl-dev`, `pkg-config`, `libssl3` e `ca-certificates`. O binário é compilado com `CARGO_PROFILE_RELEASE_STRIP=symbols`, só nesta imagem, porque o perfil é compartilhado com o app e o FFI (9,3 MB → 7,7 MB na medição, que também estava sem LTO). A base continua `debian:bookworm-slim`, que é quase todo o tamanho: a documentação e o terminal do Dokploy usam `sh`. Alpine diminuiria uns 70 MB, mas trocaria a libc e o alocador; fica de fora.

O Dockerfile aceita o argumento `CARGO_BUILD_JOBS`, vazio por padrão (todos os núcleos), para quem compila localmente numa máquina pequena. O `deploy/compose.yaml` o repassa do `.env`.

**6. `.dockerignore` como lista de permitidos:** ignora tudo e libera `Cargo.toml`, `Cargo.lock` e `crates/`. A compilação do zero com só esses três foi testada e passa. O `rust-toolchain.toml` fica de fora, então a versão do Rust vem só da tag da imagem `rust:`. O `tests/server-image.sh` recusa rodar se as duas versões divergirem.

**7. `tests/e2e-dokploy.sh`** põe `build` e uma imagem local no arquivo sobreposto que ele já gera. O compose de produção fica sem `build`, e o teste roda o código atual. Quem tem ARM pode usar o mesmo recurso, e o guia mostra o trecho.

## Risks / Trade-offs

- [O webhook do Dokploy dispara no push da versão, antes de a imagem existir] → O Deploy falha no download, sem parar o servidor em uso (o compose só tem o serviço `server`). Isso é testado com o comando do Dokploy, com e sem `--pull always`. O guia recomenda desligar o Auto Deploy e fazer o Deploy depois que o workflow termina.
- [O pacote nasce privado no GHCR] → Passo manual único, no plano de migração, com conferência por download sem login.
- [O limite de memória encerra o servidor em pico maior que o previsto] → `restart: unless-stopped` o traz de volta, `SERVER_MEMORY` aumenta o teto, e o guia mostra como reconhecer (`OOMKilled`).
- [Correções da `main` só chegam à VPS numa versão nova] → Aceito. O `bin/version-bump` cria uma versão quando quiser.
- [A queda pode ter outra causa além da memória] → Sem compilação na VPS, o consumo de CPU e disco do build também some. A primeira tarefa registra o que os logs mostrarem, sem bloquear o resto.
- [Quem usa ARM com este compose perde o build] → O guia traz o trecho de build local.

## Migration Plan

A primeira imagem é a da primeira versão criada depois do merge, e não a da última tag: a tag antiga não tem os scripts nem o Dockerfile novo.

1. Antes do merge: desligar o Auto Deploy do compose no Dokploy, anotar a impressão digital da identidade e o commit em uso, e guardar a imagem em uso com outra tag (`docker tag <id> omapasswd-server:antes`).
2. Mesclar. O compose da `main` aponta para a última versão, que não tem imagem: até o passo 4, um Deploy falha sem parar o servidor em uso.
3. Criar a versão com `bin/version-bump` e enviar o commit e a tag. O workflow publica a imagem.
4. Tornar o pacote `omapasswd-server` público no GitHub (ele nasce privado) e conferir o download sem login.
5. Fazer o Deploy. O nome do serviço, o volume `server-data` e as variáveis não mudam.
6. Só depois de conferir tudo, limpar na VPS o cache e as imagens dos builds antigos: `docker builder prune` e `docker image prune`.

**Volta:** entre versões com imagem, definir `OMAPASSWD_VERSION` com a anterior e fazer o Deploy. No primeiro Deploy não há imagem anterior: a volta usa a imagem guardada no passo 1. O compose novo recebe `image: omapasswd-server:antes` pelo editor de compose do Dokploy (Provider "Raw"), sem compilar nada. O commit anotado serve para refazê-la, se for preciso. A limpeza é o último passo por causa disso, e só apaga essa imagem quando o usuário quiser. As migrações do banco só andam para frente: se a versão nova trouxe uma, é preciso restaurar o backup. Esta change não traz nenhuma.
