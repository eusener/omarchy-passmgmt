# Proposal

## Why

O Dokploy compila o servidor em Rust dentro da VPS de 4 GB a cada Deploy, e isso a derruba. O pico medido do compilador é de cerca de 1,4 GiB. Com um só processo ele cai para 0,86 GiB, mas o build leva quase o triplo do tempo e continua disputando a máquina, e o Docker Compose não oferece um teto de memória para o build. A saída é compilar fora da VPS.

## What Changes

- Um workflow do GitHub Actions compila a imagem do servidor e a publica em `ghcr.io/eusener/omapasswd-server`, uma por versão, quando a tag `vX.Y.Z` é enviada. Em PRs que mexem no servidor, ele só compila e testa a imagem.
- **BREAKING** (para quem faz o deploy): o `deploy/compose.dokploy.yaml` baixa essa imagem em vez de compilar. O servidor passa a mudar por versão, e não a cada commit da `main`. Não há imagem para ARM.
- O `bin/version-bump` atualiza a versão da imagem no compose junto com as outras.
- O contêiner do servidor ganha limites de memória e CPU no Dokploy, ajustáveis por variável.
- A imagem perde o que o servidor não usa (OpenSSL, certificados raiz e símbolos de depuração do binário), e o contexto de build passa a ter só `Cargo.toml`, `Cargo.lock` e `crates/`.
- A documentação descreve o novo deploy, a atualização, a volta de versão e a limpeza do que os builds antigos deixaram na VPS.

## Capabilities

### New Capabilities

- `server-deploy`: como a imagem do servidor é publicada, o que ela contém e como o deploy no Dokploy a usa dentro de limites de recursos.

### Modified Capabilities

Nenhuma.

## Impact

- **Deploy:** `deploy/Dockerfile`, `.dockerignore`, `deploy/compose.dokploy.yaml`, `deploy/.env.dokploy.example`. O `deploy/compose.yaml` (Caddy) continua compilando localmente, com o mesmo Dockerfile mais enxuto e a opção de compilar com um só processo em máquinas pequenas.
- **CI:** novo `.github/workflows/server-image.yml`, com permissão de escrita em pacotes só no job que publica.
- **Versões:** `bin/version-bump` e `tests/test_version_bump.py`.
- **Testes:** `tests/e2e-dokploy.sh` passa a compilar a imagem por um arquivo sobreposto ao compose.
- **Documentação:** `docs/self-hosting.md`, `docs/admin.html` e README.
- **Dependência nova:** o Deploy depende do GitHub Container Registry. Com ele fora do ar, o servidor em uso continua, mas não dá para atualizar.
