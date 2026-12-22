---
change: lighten-dokploy-deploy
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-22

- [x] **[bloqueante]** (design, tasks) Como a última tag, sem os scripts e com o Dockerfile antigo, publica a primeira imagem se o teste a recusa?
  - Elephant: não publica. A primeira imagem é a da primeira versão criada depois do merge. Artefatos atualizados: `design.md` (Migration Plan), `tasks.md` (5.1).
- [x] **[bloqueante]** (design, tasks) Que versão o compose da `main` aponta depois do merge, e quem lança a nova?
  - Elephant: aponta para a última versão, sem imagem, e um Deploy falha sem parar o servidor. O usuário roda o `bin/version-bump` e envia a tag. A change só termina com essa versão na VPS. Artefatos atualizados: `INTENT.md` (premissas), `design.md` (Migration Plan), `tasks.md` (grupo 5).
- [x] **[importante]** (design) Como voltar atrás no primeiro Deploy, se não há imagem anterior?
  - Elephant: apontando o Dokploy para uma branch criada da última tag antiga. A limpeza do cache ficou por último por isso. Artefatos atualizados: `design.md` (Volta), `specs/server-deploy/spec.md` (versão já publicada).
- [x] **[importante]** (design, spec) "Imagem já existe" se confunde com falha de consulta? E duas execuções ao mesmo tempo?
  - Elephant: só um 404 libera, e `concurrency` por tag põe a segunda na espera. Artefatos atualizados: `design.md` (decisão 2), `specs/server-deploy/spec.md` (cenário novo), `tasks.md` (4.1).
- [x] **[importante]** (design) O disparo manual aceita branch ou commit?
  - Elephant: não. Só tag `vX.Y.Z`, e tudo sai do commit dela. Artefato atualizado: `design.md` (decisão 2).
- [x] **[importante]** (spec, tasks) Como se verificam as recusas e o gatilho por tag?
  - Elephant: as recusas viraram um script com testes contra um registro falso, e a tag real é conferida na 5.1. Artefatos atualizados: `specs/server-deploy/spec.md`, `tasks.md` (4.1, 5.1).
- [x] **[importante]** (spec, tasks) Que carga é essa, com qual ferramenta, e é o pior caso?
  - Elephant: três anexos de 50 MiB e dez logins juntos, num teste que fica no repositório. Não é o pior caso: o servidor não limita envios, e isso foi declarado. Ao ler o código, a estimativa subiu, e o padrão passou de 512 para 768 MB. Artefatos atualizados: `INTENT.md` (premissas), `design.md` (decisão 4), `specs/server-deploy/spec.md`, `tasks.md` (3.4).
- [x] **[importante]** (spec, tasks) A falha sem parar o servidor é testada com o comando do Dokploy, inclusive com o Auto Deploy e o "Pull Images"?
  - Elephant: passa a ser, com e sem `--pull always`. O compose só tem o serviço `server`. Artefatos atualizados: `design.md` (Risks), `tasks.md` (3.3).
- [x] **[importante]** (tasks) Como se confirma na VPS que o Deploy não derruba nada?
  - Elephant: com `curl` contínuo de fora e a memória anotada durante o Deploy. Artefato atualizado: `tasks.md` (5.2).
- [x] **[importante]** (tasks, spec) Como se prova que não há pacotes a mais nem símbolos?
  - Elephant: comparando a lista de pacotes com a da imagem base e procurando a `.symtab`. Artefatos atualizados: `design.md` (decisão 2), `tasks.md` (2.2).
- [x] **[importante]** (tasks) Onde fica o `REVIEW.md`, quem executa na VPS, e por que a arquitetura só é conferida no fim?
  - Elephant: o arquivo é este; as tarefas do usuário estão marcadas; e a conferência virou a primeira tarefa. Artefatos atualizados: `INTENT.md`, `tasks.md` (1.1).
- [x] **[menor]** (design) E se um crate passar a ler um arquivo fora do contexto permitido?
  - Elephant: a mudança estaria em `crates/`, que dispara o build do PR, e ele falharia ali. O filtro ganhou os scripts e o `rust-toolchain.toml`. Artefato atualizado: `design.md` (decisão 2).
- [x] **[menor]** (spec, tasks) O comando de administração é `check` ou `show`?
  - Elephant: os dois são conferidos. Artefato atualizado: `design.md` (decisão 2).
- [x] **[menor]** (tasks) O `grep` basta para verificar a documentação?
  - Elephant: não. Trocado por uma lista de itens, que inclui o erro de pacote privado. Artefato atualizado: `tasks.md` (4.3).

## Rodada 2 · 2026-12-22

- [x] **[importante]** (design) Voltar pela última tag antiga recupera o que rodava, se a VPS segue a `main`?
  - Elephant: não garante. A volta passou a usar a própria imagem em uso, guardada com outra tag antes do merge, sem compilar. Artefatos atualizados: `design.md` (Migration Plan e Volta), `tasks.md` (1.2).
- [x] **[importante]** (tasks) O Auto Deploy é desligado antes do merge, se a tarefa está no grupo de depois?
  - Elephant: agora é, numa tarefa própria no grupo 1. Artefato atualizado: `tasks.md` (1.2, 5.1).
- [x] **[importante]** (design, tasks) O GHCR responde 404 para um pacote que nunca existiu?
  - Elephant: sem login, não. Com o `GITHUB_TOKEN`, ainda não se sabe, e o job do PR vai mostrar antes do merge, com uma saída definida se não for 404. Artefatos atualizados: `design.md` (decisão 2), `tasks.md` (4.2).
- [x] **[importante]** (spec, tasks) Baixar anexos entra no que os 768 MB precisam aguentar?
  - Elephant: entra, com cenário e medição próprios. Artefatos atualizados: `specs/server-deploy/spec.md`, `design.md` (decisão 4), `tasks.md` (3.4).
- [x] **[menor]** (spec) Quantos logins e anexos ao mesmo tempo o requisito promete?
  - Elephant: até três transferências e dez logins. Artefato atualizado: `specs/server-deploy/spec.md`.
- [x] **[menor]** (INTENT) A arquitetura x86-64 é fato ou suposição?
  - Elephant: suposição, agora escrita assim. Artefato atualizado: `INTENT.md`.

## Verificação na VPS

### Publicação da 0.9.0 (tarefa 5.1) · 2026-12-22

- O workflow da tag `v0.9.0` falhou na primeira tentativa: as camadas foram enviadas, e o GHCR recusou o manifesto com `denied`. A segunda tentativa, sem nenhuma mudança, publicou a imagem. A causa não foi descoberta.
- O pacote já estava público, sem mudar a visibilidade à mão: o `podman pull` sem credenciais funcionou.
- O `tests/server-image.sh` passou com a imagem baixada do GHCR.
- Repetir a publicação da `v0.9.0` (execução 51150246571) falhou antes de compilar, com "a versão 0.9.0 já foi publicada", e o digest da imagem continuou o mesmo.

### Deploy no Dokploy (tarefas 1.1, 1.2, 5.2 e 5.3)

- Informado pelo usuário em 2026-12-22: depois do Deploy, `/healthz` respondeu `ok`.
- Ainda sem registro: arquitetura e memória da VPS, preparo antes do merge, log do Deploy, versão no ar, limites, identidade, sincronização de um app e limpeza do cache.
- O usuário aceitou que o servidor ficasse fora do ar durante o Deploy e que o Auto Deploy continuasse ligado.
- Não medido, e não dá mais para medir: a impressão digital e o commit de antes do Deploy, o tempo fora do ar e a memória da VPS durante o Deploy. Com o acordo do usuário, as tarefas 1.2 e 5.2 passaram a pedir só o que ainda dá para conferir. A identidade fica verificada por um app que já usava o servidor e sincroniza sem confirmar nada.
- Arquivada em 2026-12-22 por decisão do usuário, com as tarefas 1.1, 1.2, 5.2 e 5.3 abertas: essa conferência na VPS não foi registrada.
