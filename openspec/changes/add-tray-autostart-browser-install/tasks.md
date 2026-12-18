# Tasks

Ordem: o grupo 1 decide o mecanismo de cada navegador Chromium e só bloqueia os grupos 4 e 6. Os grupos 2 e 3 (bandeja e sessão) são independentes e podem seguir em paralelo.

## 1. Verificar a instalação nos navegadores (decisão 5)

- [x] 1.1 Gerar uma chave RSA de teste, montar um CRX3 do `extension/dist/chromium` com ela (`chromium --pack-extension`) e pôr o ID dela num `chromium.json` de teste.
  - **Mecanismo A:** pôr o `<id>.json` com `external_crx`/`external_version` em `/usr/share/google-chrome/extensions/`, `/opt/google/chrome/extensions/` e `/usr/share/chromium/extensions/` (com sudo; anotar os arquivos) e abrir o `google-chrome-stable` e o `chromium` com `--user-data-dir` temporário, sob `strace -f -e trace=openat`.
  - Se o navegador nunca abrir o `<id>.json`, o problema é a pasta, não recusa: procurar a pasta certa antes de passar ao mecanismo B.
  - **Critério de aceito:** em `chrome://extensions`, a extensão aparece sem modo desenvolvedor, fica ativa sozinha ou depois de **no máximo um clique** no aviso do navegador, continua lá depois de fechar e abrir o navegador, e o popup mostra o estado do cofre vindo do host nativo. Qualquer outro resultado é "recusado" para aquele navegador.
  - **Para cada navegador recusado, testar o mecanismo B:** `ExtensionInstallForcelist` com `updates.xml` em `file://`. Se o navegador não aceitar `file://`, servir o `updates.xml` por HTTP local, para provar o caminho por URL, e anotar que esse navegador vai precisar de rede na primeira abertura. O critério é o mesmo, sem clique.
  - Preencher a tabela de Open Questions do `design.md` com A ou B por navegador e com o que se viu. Remover todos os arquivos de teste no fim e conferir com `ls` nas pastas.
  - Feito em 2026-12-17: A no Chrome e no Chromium. Em vez de uma chave de teste, o `.crx` do pacote local (chave definitiva), e em vez do `strace` (ausente), o estado do perfil; detalhes na tabela do `design.md`.
- [x] 1.2 No mesmo teste de A (ou de B, conforme o navegador):
  - remover o arquivo e reabrir, e anotar na tabela se a extensão some ou fica desativada;
  - subir o `external_version` com um `.crx` de versão maior e reabrir, e anotar se a versão nova é instalada.
- [x] 1.3 Brave: instalar o `brave-bin` do AUR, se possível, e repetir a 1.1. Senão, procurar na fonte do Brave as pastas de extensões externas e de políticas. Registrar na tabela: A, B ou fora (se nada for confirmado).
- [x] 1.4 Firefox: com o `.xpi` assinado da última release em `/usr/lib/firefox/browser/extensions/extension@omapasswd.dev.xpi`, abrir um perfil novo.
  - **Critério:** a extensão aparece ativa sem confirmação e fala com o host.
  - Remover o arquivo e reabrir: ela some.
  - Se não ativar sozinha, testar a política do Firefox (decisão 6), `policies.json` com `ExtensionSettings` `force_installed` e `install_url` em `file://`, com o mesmo critério. Registrar o mecanismo na tabela.
  - Adiada pelo usuário em 2026-12-17, sem verificação: o Firefox não está instalado nesta máquina. O pacote instala o `.xpi` no escopo da aplicação, e o manual dá a instalação à mão se ele não aparecer.
  - O Firefox não está instalado nesta máquina: instalar o pacote `firefox` para o teste e removê-lo no fim.

## 2. Bandeja e instância única (decisões 1, 2 e 3)

- [x] 2.1 Acrescentar `widgets` ao `desktop/omapasswd.pro` e ao `desktop/tests/omapasswd_tests.pro`, e trocar `QGuiApplication` por `QApplication` em `main.cpp`. Verificar com `desktop/bin/build` e `desktop/bin/test` passando.
- [x] 2.2 Criar `desktop/src/singleinstance.{h,cpp}` (decisão 2), com timeout de 5 s, ligado no `main.cpp` só para o processo principal. Verificar com testes em `omapasswd_tests.cpp` sob `dbus-run-session`:
  - a segunda instância chama `Show()` e sai com 0, e a primeira recebe o pedido;
  - com um dono que não responde (objeto de teste que bloqueia), a segunda segue sem bandeja depois de 5 s e registra o aviso;
  - depois de a primeira sair, uma nova vira dona.
- [x] 2.3 Criar `desktop/src/tray.{h,cpp}` (decisão 1) e os ícones `omapasswd-tray-locked.svg` e `omapasswd-tray-unlocked.svg` no `resources.qrc`. Textos com `tr()` e pt-BR no i18n. Verificar com testes em `omapasswd_tests.cpp` contra o `fakedaemon.h`:
  - o menu destravado tem Abrir, Acesso rápido, Travar, Sincronizar agora e Sair, e o travado troca Travar por Destravar;
  - o fakedaemon emite `locked`, e o ícone e o menu trocam antes de o próximo evento ser processado (mesmo tique, sem timer), o que garante os 2 s da spec;
  - cada ação chama o método certo do `Backend`, e "Acesso rápido" chama o lançador falso com `--quick`;
  - o `StatusNotifierWatcher` falso some e volta, e o ícone é registrado de novo.

  Rodar `tests/i18n_coverage.py`.
- [x] 2.4 Fechar a janela esconde, e a partida do `--tray` segue a decisão 3. Verificar com teste de GUI (`desktop/tests/gui`) e um watcher falso:
  - bandeja ativa: fechar não encerra, e `Show()` traz a janela;
  - bandeja inativa: fechar encerra;
  - `--tray` com a opção desligada: sai com 0, sem janela;
  - `--tray` sem watcher, quando ele aparece dentro do prazo (prazo encurtado por variável de teste): mostra o ícone;
  - `--tray` sem watcher, quando ele não aparece: sai com 0, sem janela;
  - desligar a opção com a janela escondida: a janela aparece.

## 3. Configurações e início com a sessão (decisão 4)

- [x] 3.1 Acrescentar `tray: bool` (padrão `true`, `#[serde(default)]`) ao `Settings` do daemon. Verificar com teste em `settings.rs`: um `settings.json` sem o campo carrega com `tray = true`, e `settings.set` grava e devolve o valor.
- [x] 3.2 Criar `pkgbuild/omapasswd-autostart.desktop` (`Exec=omapasswd-gui --tray`, `NoDisplay=true`) e instalá-lo em `/etc/xdg/autostart/omapasswd.desktop` no `PKGBUILD`. Verificar com `desktop-file-validate` e com `/usr/lib/systemd/user-generators/systemd-xdg-autostart-generator` rodado numa pasta temporária:
  - sem arquivo do usuário, gera `app-omapasswd@autostart.service`;
  - com `~/.config/autostart/omapasswd.desktop` com `Hidden=true` (via `XDG_CONFIG_HOME` temporário), não gera.
- [x] 3.3 Em Configurações, criar duas opções:
  - "Mostrar ícone na bandeja": grava no daemon e se aplica na hora;
  - "Iniciar com a sessão": grava ou remove o arquivo do usuário pelo `Backend`, respeitando `XDG_CONFIG_HOME`.

  Verificar com teste em `omapasswd_tests.cpp`, com `XDG_CONFIG_HOME` temporário: o arquivo é criado com `Hidden=true` e removido, e o estado é lido dele. Verificar também com teste de GUI das duas opções, e rodar `tests/i18n_coverage.py`.
- [x] 3.4 Verificar à mão nesta máquina, com o pacote local instalado. Anotar o resultado de cada item na seção "Verificação manual" do `REVIEW.md`:
  - **(a)** sair e entrar no Omarchy: o ícone aparece na seção sem fixar da barra, sem janela;
  - **(b)** travar com Super+Ctrl+L e desbloquear: o ícone mostra travado;
  - **(c)** cada item do menu faz o que a spec diz;
  - **(d)** abrir pelo lançador traz a mesma janela, sem segundo ícone;
  - **(e)** reiniciar a barra: o ícone volta;
  - **(f)** desligar "Iniciar com a sessão" e entrar de novo: o app não inicia; ligar e entrar de novo: inicia;
  - **(g)** desligar o ícone e entrar de novo com o início ligado: nada fica rodando (`pgrep -f 'omapasswd-gui --tray'` vazio).

## 4. Chave e `.crx` da extensão Chromium (decisões 5 e 7)

- [x] 4.1 Gerar a chave definitiva (RSA 2048) em `~/.config/omapasswd-release/chromium-extension.pem` (0600). Pedir ao usuário que crie o segredo `CHROMIUM_CRX_KEY` no GitHub e guarde uma cópia de segurança. Atualizar `CHROMIUM_KEY` e `CHROMIUM_ID` em `extension/src/manifest.ts`. Verificar com teste em `extension/test/manifest.test.ts`: o ID é a derivação (SHA-256, a–p) da chave pública.
- [x] 4.2 Criar `extension/scripts/pack-crx.mjs` e `extension/test/crx.test.ts`. Verificar com `npm test`:
  - com uma chave de teste, o cabeçalho é CRX3, o `crx_id` é o da chave e a assinatura RSA-SHA256 verifica;
  - um PEM que não corresponde ao `CHROMIUM_KEY` faz o script falhar com mensagem clara;
  - com a chave real (4.1), o ID do `.crx` é o `CHROMIUM_ID`.
- [x] 4.3 Gerar o `updates.xml` (formato gupdate), se a tarefa 1 escolheu B para algum navegador, com teste do conteúdo (ID, versão e `codebase`).
  - Não foi necessário: a tarefa 1 escolheu A no Chrome e no Chromium.
- [x] 4.4 Pôr os dois IDs em `pkgbuild/native-messaging/chromium.json` e ajustar a geração e o teste em `manifest.test.ts`. Verificar com `npm test`.

## 5. Aviso da extensão com o ID antigo (decisão 8)

- [x] 5.1 O `omapasswd native-host` passa a ler a origem no argumento e a enviá-la no `hello`. O daemon guarda se viu o ID antigo e emite `legacy_extension`. Verificar com teste em `crates/omapasswd/tests/`: uma conexão `native-host` com a origem antiga gera o evento, e uma com a nova, não.
- [x] 5.2 A GUI mostra o aviso com o passo para remover a cópia antiga. Verificar com teste de GUI contra o `fakedaemon` emitindo `legacy_extension`, e rodar `tests/i18n_coverage.py`.

## 6. Pacote e release (decisões 5, 6 e 7)

- [x] 6.1 Mudar a release para gerar e assinar os arquivos novos.
  - Em `.github/workflows/release.yml`:
    - gerar `SHA256SUMS.sig` com a chave GPG das releases;
    - mover a assinatura do `.xpi` para antes do pacote;
    - importar `CHROMIUM_CRX_KEY` num arquivo 0600, apagado no fim;
    - exportar `OMAPASSWD_SIGNED_XPI` e `OMAPASSWD_CRX_KEY`;
    - recusar publicar sem a chave (`HAS_CRX`) e documentar o segredo no cabeçalho.
  - Em `bin/release-build`: repassar as variáveis, copiar o `.crx` (e o `updates.xml`, se houver) para `out/` **antes** do `sha256sum` e assinar o `SHA256SUMS`. O `release.yml` já envia `out/*`.

  Verificar rodando o `bin/release-build` localmente com chaves e `.xpi` de teste:
  - o `out/` tem `.crx`, `omapasswd-keyring.asc`, `SHA256SUMS` e `SHA256SUMS.sig` (e o `updates.xml`, se houver);
  - o `SHA256SUMS` lista todos eles;
  - `gpg --verify` passa.
- [x] 6.2 No `PKGBUILD`, criar uma função de download verificado:
  - baixa `SHA256SUMS` e `SHA256SUMS.sig` da release;
  - verifica a assinatura com `gpg` num `GNUPGHOME` temporário, exigindo a impressão digital fixada;
  - confere o hash do arquivo.

  Usá-la para o `.crx` (sem `OMAPASSWD_CRX_KEY`) e para o `.xpi` (sem `OMAPASSWD_SIGNED_XPI`, pelo `updates.json`). Verificar com `python3 -m http.server` e `RELEASES_URL` apontado para ele, conferindo o conteúdo do pacote e o aviso em quatro casos:
  - (a) tudo válido;
  - (b) `.sig` de outra chave;
  - (c) hash divergente;
  - (d) servidor fora do ar;
  - (e) release sem `SHA256SUMS.sig`, como as atuais.

  Só o caso (a) instala as extensões.
- [x] 6.3 No `package()`, instalar o `.crx` em `/usr/share/omapasswd/extension/omapasswd.crx` e, por navegador, conforme a tabela da tarefa 1:
  - A: o `<id>.json` com o `external_version` do `.crx`;
  - B: a política e o `updates.xml`;
  - Firefox: o `.xpi` em `/usr/lib/firefox/browser/extensions/`.

  No `omapasswd.install`, avisar no `post_install`/`post_upgrade` o que ficou faltando. Verificar com `makepkg` e `tar -tf`.
- [x] 6.4 Instalar o pacote nesta máquina e abrir Chrome, Chromium e Firefox com perfis novos. Verificar:
  - a extensão aparece (critério da 1.1) e preenche um login de teste do app;
  - instalar um pacote de versão maior e reabrir: a extensão é a nova;
  - remover o pacote e reabrir: ela some ou fica desativada, como a 1.2 anotou.

  Reinstalar no fim e anotar na "Verificação manual" do `REVIEW.md`.

## 7. Documentação

- [x] 7.1 Atualizar `docs/manual.html`:
  - trocar os passos manuais da extensão pela instalação automática, com a tabela de mecanismo por navegador e o aviso "Gerenciado pela sua organização" se algum usar B;
  - explicar o build local sem `.xpi` ou `.crx`;
  - explicar como remover a extensão antiga carregada à mão;
  - descrever o ícone na bandeja: como fixá-lo, o menu, as duas opções e que "Sair" vale até a próxima abertura ou sessão;
  - na tabela de problemas, cobrir "extensão aparece duas vezes" e "ícone não aparece".

  Atualizar o `README.md` no mesmo sentido. Verificar relendo contra o comportamento implementado.

## 8. Verificação integrada

- [x] 8.1 Rodar `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm test` e `npm run build` em `extension/`, e `desktop/bin/test`. Tudo passa.
- [x] 8.2 Validar a change com `openspec validate add-tray-autostart-browser-install --strict`.

## Workflow follow-up

- O usuário cria o segredo `CHROMIUM_CRX_KEY` no GitHub antes da próxima release publicada e guarda uma cópia de segurança do PEM.
- Na primeira release publicada com minor maior que o da release que trouxe o ID novo (por exemplo, 0.9.0 se esta sair na 0.8.0): tirar o ID antigo do `chromium.json`.
- Se algum navegador ficou com a política por URL (tarefa 1.1), verificar, depois da primeira release com esta change, que o `latest/download/updates.xml` real instala a extensão num perfil novo.
- Arquivar a change depois da implementação e da revisão.
