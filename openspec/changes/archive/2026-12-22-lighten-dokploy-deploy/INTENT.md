---
change: lighten-dokploy-deploy
created: 2026-12-22
depends_on: []
issues: []
alerts: []
---

# Intent: deploy leve no Dokploy

## Pedido original

> o build da aplicação no dokploy esta derrubando o servidor, precisamos limitar o consumo de recursos e remover arquivos desnecessarios do container , crie uma no change para essa tarefa

Respostas às perguntas feitas antes da proposta (2026-12-22): a imagem deve ser compilada no **GitHub Actions + GHCR**, e a VPS tem **4 GB** de memória.

## Problema

Cada Deploy no Dokploy compila o servidor em Rust na própria VPS, a mesma que atende o banco, o Traefik e o servidor em uso. A compilação esgota os recursos da máquina e derruba tudo. Além disso, o contêiner do servidor roda sem limite de recursos, e a imagem e o contexto de build levam arquivos que o servidor não usa.

## Objetivo

Fazer um Deploy no Dokploy sem que a VPS sofra: ela só baixa uma imagem pequena e pronta, e o servidor roda dentro de limites definidos.

## Fora de escopo

- Mudar o comportamento, a API ou os dados do servidor.
- Limitar o PostgreSQL, o Traefik ou o próprio Dokploy, que são configurados no painel dele.
- Trocar o build local do `deploy/compose.yaml` (Caddy) por imagem pronta.
- Publicar imagem para ARM.
- Acionar o Deploy do Dokploy a partir do CI.

## Critérios de sucesso

- Um Deploy no Dokploy não compila nada na VPS, e o servidor em uso continua respondendo até ser trocado.
- O contêiner do servidor tem limite de memória e de CPU, ajustável sem editar o repositório, e aguenta o uso normal, incluindo anexos do tamanho máximo.
- A imagem final tem só o sistema base e o binário do servidor, e o contexto de build só o que a compilação lê.
- Quem já usa o Dokploy atualiza sem perder dados, a chave de identidade ou as variáveis.

## Premissas e restrições

- A causa exata da queda não foi confirmada nos logs da VPS. A premissa é falta de memória durante a compilação: medida em 2026-12-22, ela chega a cerca de 1,4 GiB só do compilador, com 6 ou com 2 processos, e a 0,86 GiB com 1.
- Supõe-se que a VPS seja x86-64, o que ainda não foi confirmado. A primeira tarefa confere, antes de mudar o compose.
- "Uso normal" é o de uma família ou equipe pequena. Carga de propósito, por quem já tem conta, fica fora da garantia: o contêiner reinicia, e a VPS continua de pé.
- A change só termina com uma versão nova publicada e instalada na VPS.
- O repositório é público, e a imagem também será. Ela não contém segredos.
- O servidor da VPS passa a mudar por versão publicada, e não mais a cada commit da `main`.
- O usuário precisa fazer à mão o que só ele pode: rodar comandos na VPS, desligar o Auto Deploy, enviar a tag da versão, tornar o pacote público no GitHub e fazer o Deploy.
