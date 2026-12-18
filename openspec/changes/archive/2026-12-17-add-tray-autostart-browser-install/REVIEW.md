---
change: add-tray-autostart-browser-install
---

# Revisão elephant-goldfish

## Rodada 1 · 2026-12-17

- [x] **[bloqueante]** (tasks.md 1.1, design.md decisão 5) Se o Chrome ou o Chromium recusar o `external_crx`, o que acontece com o resto da change, e um resultado parcial conta como parar? Qual é o critério objetivo de "recusou"?
  - Elephant: o usuário decidiu:
    - um clique único de ativação conta como sucesso;
    - o navegador que recusar usa a política gerenciada (`ExtensionInstallForcelist`), mesmo com "Gerenciado pela sua organização";
    - a escolha é por navegador, sem parar a change.

    O critério de aceito está escrito na 1.1: sem modo desenvolvedor, ativa em até um clique, persiste depois de reabrir, fala com o host. A bandeja (grupos 2 e 3) não depende do resultado. Artefatos atualizados:
    - `INTENT.md` (premissas e critério);
    - spec `browser-extension` (requisito "Mecanismo de instalação por navegador");
    - `design.md` (decisão 5, com mecanismos A e B e a tabela em Open Questions);
    - `tasks.md` (ordem e grupo 1);
    - `proposal.md`.
- [x] **[bloqueante]** (design.md decisões 5 e 7) As pastas `/usr/share/{google-chrome,chromium}/extensions/` são mesmo as lidas? O Chrome pode desativar a extensão por vir de fora da loja. O que é "aparece ativa"?
  - Elephant: é exatamente o que a tarefa 1.1 verifica, antes do código do grupo 4. "Ativa" está definida no critério de aceito, e desativada sem opção de ativar conta como recusada, o que leva ao mecanismo B. Artefatos atualizados: `tasks.md` 1.1 e `design.md` decisão 5.
- [x] **[importante]** (spec desktop-app, design.md decisão 4) Ícone desligado e início com a sessão ligado: o `--tray` sai, abre janela ou fica invisível?
  - Elephant: sai com 0, sem janela, e fica escrito na spec. Artefatos atualizados: requisito "Início com a sessão" com o cenário "Ícone desligado e início ligado", `design.md` decisão 3 e `tasks.md` 2.4 e 3.4(g).
- [x] **[importante]** (design.md decisões 3 e 4) Corrida entre o autostart e o `StatusNotifierWatcher` da barra; e se a barra reiniciar?
  - Elephant:
    - o `--tray` espera o watcher por até 30 s e sai sem janela se ele não aparecer;
    - o `QDBusServiceWatcher` registra o ícone de novo quando a barra volta.

    Artefatos atualizados: cenários "Bandeja ainda não pronta no início da sessão" e "Barra reiniciada", `design.md` decisões 1 e 3, e `tasks.md` 2.3, 2.4 e 3.4(e).
- [x] **[importante]** (design.md decisão 3) Como o `Tray::active()` é decidido no início do `--tray` se as configurações chegam do daemon de forma assíncrona, ou se o daemon está fora?
  - Elephant: o `--tray` espera a resposta de `settings` por até 10 s. Ela é rápida, porque o socket ativa o daemon. Sem resposta, vale o padrão `true`. O lançador não espera e aplica a bandeja quando as configurações chegam. Artefato atualizado: `design.md` decisão 3.
- [x] **[importante]** (design.md decisão 2, spec) O fallback de 2 s cria uma segunda instância com outro ícone, o que contradiz a spec. Qual regra prevalece?
  - Elephant: o timeout passou para 5 s. O processo novo abre a própria janela **sem** bandeja e sem registrar o nome, e isso virou exceção escrita na spec. Não aparece segundo ícone. Artefatos atualizados: requisito "Uma instância do app principal", cenário "Instância existente travada", `design.md` decisão 2 e `tasks.md` 2.2.
- [x] **[importante]** (design.md decisão 7) O `SHA256SUMS` vem do mesmo lugar do arquivo e não é assinado. Usa a chave GPG?
  - Elephant: sim.
    - O CI passa a gerar `SHA256SUMS.sig` com a chave GPG das releases.
    - O build local confere a assinatura num `GNUPGHOME` temporário, exigindo a impressão digital fixada no PKGBUILD.
    - O navegador também confere a assinatura do `.crx` contra o ID, e a da Mozilla no `.xpi`.

    Artefatos atualizados: requisito "Assinatura das extensões instaladas pelo pacote" (cenários de build local e download inválido), `design.md` decisão 7 e `tasks.md` 6.1 e 6.2, com os quatro casos testados.
- [x] **[importante]** (design.md decisão 5, tasks 2.1) Quem garante que a chave do CI bate com o `CHROMIUM_KEY` do código?
  - Elephant: o `pack-crx.mjs` deriva a chave pública do PEM e falha se ela for diferente do `CHROMIUM_KEY`. Um teste cobre a falha e outro confere o ID com a chave real. Artefatos atualizados: `design.md` decisão 5 e `tasks.md` 4.2.
- [x] **[importante]** (spec browser-extension "Atualização" e "Remoção") Nenhuma tarefa verifica a atualização, e o Chrome pode só desativar a extensão ao remover o JSON.
  - Elephant: a tarefa 1.2 mede os dois comportamentos no teste, e a 6.4 os confere com o pacote real. A spec passou a aceitar "não aparece ou aparece desativada, sem falar com o app" na remoção, e a exigir versão maior na atualização. Artefatos atualizados: spec `browser-extension` e `tasks.md` 1.2 e 6.4.
- [x] **[importante]** (INTENT, spec) "Cada navegador suportado" não tem lista fechada. E Vivaldi, Edge, LibreWolf e Firefox Developer Edition?
  - Elephant: a lista é fechada: Chrome, Chromium e Firefox do pacman, e o Brave se confirmado. Os outros ficam com a instalação manual. Artefatos atualizados: `INTENT.md` (fora de escopo), requisito "Instalação automática da extensão" e `design.md` (non-goals).
- [x] **[importante]** (INTENT, critério Chrome) O que é "terminou" no Chrome quando o build local não tem chave nem release?
  - Elephant: o critério passou a exigir o `.crx` no pacote, que o pacote do repositório sempre tem. O build local sem `.crx` sai com aviso, e a pasta para carregar à mão continua. Artefatos atualizados: `INTENT.md` (critério), cenário "Download inválido ou indisponível" e `design.md` decisão 7.
- [x] **[importante]** (design.md decisão 7) Antes da primeira release com a chave nova, o `.crx` baixado no build local teria o ID antigo?
  - Elephant: não há `.crx` em nenhuma release anterior, então antes da primeira release com esta change não há o que baixar. O build local sai sem a instalação no Chromium e avisa. Depois disso, o `.crx` baixado já tem o ID novo. Artefato atualizado: `design.md` decisão 7.
- [x] **[importante]** (spec "Troca do ID", design) Duas extensões no mesmo daemon podem preencher em dobro, e o ID antigo fica aceito sem prazo, o que é uma superfície de segurança.
  - Elephant:
    - **Prazo:** o ID antigo sai na primeira versão que subir o minor, e está escrito na spec.
    - **Preenchimento em dobro:** é mitigado por um aviso no app quando a extensão antiga se conecta. O `native-host` passa a repassar a origem, e o daemon emite `legacy_extension`.
    - **Segurança:** o `allowed_origins` nunca protegeu contra uma extensão carregada à mão com a chave pública conhecida (exige modo desenvolvedor e acesso local), e o mesmo vale para o ID novo.

    Artefatos atualizados: requisito "Troca do ID da extensão Chromium", `design.md` decisão 8 e `tasks.md` grupo 5.
- [x] **[importante]** (tasks 5.5 e 6.4, spec "2 segundos") A verificação manual não tem critério, e o "em até 2 s" não é medido.
  - Elephant:
    - **Verificação manual:** a 3.4 virou uma lista (a)–(g) com o resultado esperado de cada item, anotado numa seção "Verificação manual" deste arquivo.
    - **Os 2 s:** o teste da 2.3 verifica que o ícone troca no mesmo tique do evento `locked`, sem timer, e então o prazo depende só do daemon emitir o evento, o que ele já faz ao travar.
    - **Bloqueio de tela:** fica na 3.4(b).

    Artefato atualizado: `tasks.md` 2.3 e 3.4.
- [x] **[importante]** (tasks 3.2, design decisão 6) Qual é o formato do `updates.json` e do `SHA256SUMS`, e o caso de hash divergente é testado?
  - Elephant: os formatos estão na decisão 6. O `updates.json` é o que o `manifest.ts` já gera, e o `SHA256SUMS` é a linha `<hash>  omapasswd-<v>.xpi`. A 6.2 testa quatro casos com um servidor HTTP local: válido, assinatura de outra chave, hash divergente e servidor fora. Artefatos atualizados: `design.md` decisão 6 e `tasks.md` 6.2.
- [x] **[menor]** (tasks 6.2, 6.4) Como verificar o "Iniciar com a sessão" sem depender só de sair e entrar?
  - Elephant: a 3.2 roda o `systemd-xdg-autostart-generator` numa pasta temporária, com e sem o `Hidden=true`, e confere se a unidade é gerada. A verificação na sessão real fica na 3.4(f). Artefato atualizado: `tasks.md` 3.2.
- [x] **[menor]** (spec "Sair") Está dito que "Sair" vale só até a próxima abertura ou sessão?
  - Elephant: sim, agora o cenário "Sair" diz isso, e o manual (7.1) também. Artefatos atualizados: spec `desktop-app` e `tasks.md` 7.1.

## Rodada 2 · 2026-12-17

- [x] **[importante]** (design.md decisão 5, tasks 1.1) O critério "recusado" separa pasta errada de recusa de fato? O Chrome do AUR fica em `/opt/google/chrome`.
  - Elephant: sim, agora separa. O `google-chrome` desta máquina é do AUR e mora em `/opt/google/chrome`.
    - A 1.1 testa também `/opt/google/chrome/extensions/` e roda o navegador sob `strace -e openat`. Se ele nunca abrir o `<id>.json`, o problema é a pasta, não recusa.
    - O pacote instala nas duas pastas do Chrome.

    Artefatos atualizados: `design.md` decisão 5 e `tasks.md` 1.1.
- [x] **[importante]** (design.md decisão 6, tasks 1.4) Qual é o plano se o Firefox não ativar sozinho o `.xpi` do escopo da aplicação?
  - Elephant: a mesma regra que o usuário decidiu para o Chromium. O Firefox passa a usar a política (`policies.json` com `ExtensionSettings` `force_installed`), instalada só se não houver um `policies.json` de outro dono; se houver, o `post_install` avisa. O Firefox entrou na tabela de mecanismos. Artefatos atualizados:
    - requisito "Mecanismo de instalação por navegador", agora cobrindo também o Firefox;
    - `design.md` decisão 6;
    - `tasks.md` 1.4.
- [x] **[importante]** (tasks 4.3 e 6.1) Quem publica o `updates.xml` na release, e ele entra no `SHA256SUMS`?
  - Elephant: o `release.yml` já envia `out/*` inteiro. O `bin/release-build` grava o `updates.xml` em `out/` antes do `sha256sum`, então ele entra na lista assinada, e a verificação da 6.1 confere isso. Artefatos atualizados: `design.md` decisão 5 e `tasks.md` 6.1.
- [x] **[importante]** (spec "Navegador que recusa") A política por URL exige rede na primeira abertura, e o HTTP local não prova o caso da release real.
  - Elephant: o cenário agora diz que, com o `updates.xml` da release, a extensão vale a partir da primeira abertura com rede. O caso real só é testável depois da primeira release publicada, e ficou como follow-up com critério. Artefatos atualizados: spec `browser-extension` e `tasks.md` (1.1 e follow-up).
- [x] **[menor]** (design.md decisão 5) A pasta do Brave é da tarefa 1.3, não da 1.2.
  - Elephant: corrigido. Artefato atualizado: `design.md`.
- [x] **[menor]** (spec "Troca do ID") O que é "subir o minor", se os builds locais sobem a versão?
  - Elephant: é a primeira **release publicada** com minor maior que o da release que trouxe o ID novo. Os builds locais não publicam, e o `bin/version-bump` só sobe o minor em commits `feat:`. A versão de hoje é 0.7.2: se esta change sair na 0.8.0, o ID antigo sai na 0.9.0. Artefatos atualizados: spec `browser-extension`, `design.md` decisão 5 e follow-up do `tasks.md`.
- [x] **[menor]** (tasks 6.2) O `omapasswd-keyring.asc` é publicado? E o caso das releases atuais, sem `.sig`?
  - Elephant: o keyring já é publicado em toda release (`bin/release-build` o exporta para `out/`). O caso das releases sem `SHA256SUMS.sig` virou o caso (e) da 6.2: o pacote sai sem as extensões baixadas e com aviso, e o `design.md` deixa explícito que isso vale até a primeira release com esta change. Artefatos atualizados: `design.md` decisão 7 e `tasks.md` 6.2.

## Verificação manual

Preenchida na implementação (tarefas 3.4 e 6.4).

## Verificação manual

### 6.4 · Pacote nesta máquina (2026-12-17)

- Pacote local 0.7.2 (com a extensão) instalado com `pacman -U`: Chrome 159 e Chromium 159 instalam a extensão `cjlgafjmohgphialochobbgifkkdbkin` num perfil novo, sem clique, e ela fala com o host nativo.
- Atualização: o pacote 0.8.0 da release publicada (assinatura conferida contra `1D94BD5B…0440FB`) substituiu o 0.7.2. Perfil novo no Chrome e no Chromium: extensão 0.8.0, host nativo 0.8.0. A troca de versão num perfil existente e a remoção foram verificadas antes num namespace com as pastas de extensões externas trocadas (tabela no `design.md`).
- Login de teste preenchido pela extensão e remoção do pacote: verificados pelo usuário (informado em 2026-12-17).
- Firefox (tarefa 1.4): adiado pelo usuário, sem verificação.

### 3.4 · Sessão real

- Itens (a)–(g): verificados pelo usuário numa sessão real (informado em 2026-12-17).
