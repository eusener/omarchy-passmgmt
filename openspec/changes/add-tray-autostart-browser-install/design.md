# Design

## Context

O estado atual que molda a solução (motivação em `proposal.md`):

- **App desktop:** `desktop/src/main.cpp` cria um `QGuiApplication`. A janela principal (`Main.qml`) encerra o processo ao fechar. Os modos `--quick` e `--prompt <id>` são processos próprios, em painel layer-shell.
  - O `Backend` já recebe do daemon os eventos `locked`, `unlocked` e `synced`, e a propriedade `locked` com `stateChanged`.
  - O `.pro` usa `QT += core gui qml quick quickcontrols2 dbus svg`, sem `widgets`.
- **Barra do Omarchy:** é o shell em quickshell (`/usr/share/omarchy/shell`). O widget `plugins/bar/widgets/Tray.qml` usa `Quickshell.Services.SystemTray`, que é StatusNotifierItem, com ícones fixados e ocultos (`pinned` e `hidden` no `shell.json`). Um item novo aparece na seção sem fixar, atrás da seta.
- **Sessão:** o Omarchy usa o uwsm, com `xdg-desktop-autostart.target` ativa, então os arquivos `.desktop` em `/etc/xdg/autostart` e `~/.config/autostart` iniciam pelo `systemd-xdg-autostart-generator`. O daemon sobe por ativação de socket (`omapasswd.socket`, habilitado com `--global` no `post_install`): conectar no socket sempre o inicia.
- **Configurações:** ficam no daemon (`crates/omapasswd/src/daemon/settings.rs`, `settings.set` vindo da GUI).
- **Extensão:**
  - `extension/src/manifest.ts` fixa o ID Chromium pela chave pública `CHROMIUM_KEY` (`jplaacjndnnlppcdgafkfepeccmhibof`). A chave privada foi perdida.
  - O ID aparece também em `extension/test/manifest.test.ts` e em `pkgbuild/native-messaging/chromium.json`.
  - O Firefox usa `extension@omapasswd.dev`, com `update_url` nas releases do GitHub.
  - O host nativo (`pkgbuild/native-host` → `omapasswd native-host "$@"`) recebe a origem da extensão como argumento, mas hoje a ignora (`Command::NativeHost { .. }`).
- **Release:**
  - `.github/workflows/release.yml` monta o pacote (`bin/release-build` → `makepkg`) e só depois assina o `.xpi` no AMO, que anexa à release com o `updates.json` e um `SHA256SUMS` sem assinatura.
  - A chave GPG das releases (`1D94BD5B20DDB3DC57B83E84D3A46EFF3C0440FB`) assina o pacote e o banco do pacman.
  - Builds locais sobem a versão a cada build (`bin/version-bump` no `prepare()`), então a versão local nunca tem release própria.
- **Navegadores nesta máquina:** `/usr/bin/google-chrome-stable` e `/usr/bin/chromium` estão instalados, o que permite verificar a instalação de verdade.

## Goals / Non-Goals

**Goals:**
- O ícone na bandeja com estado e menu, a instância única e o início com a sessão, com o mínimo de mudança no app atual.
- A extensão instalada pelo pacote no Chrome e no Chromium, e no Firefox quando houver `.xpi` assinado, sem modo desenvolvedor e removida junto com o pacote.

**Non-Goals:**
- Um plugin de barra próprio para o shell do Omarchy. O StatusNotifierItem basta e funciona em qualquer barra com bandeja.
- Fixar o ícone na seção de fixados da barra, que é escolha do usuário no `shell.json`.
- Navegadores fora da lista (Vivaldi, Edge, LibreWolf, Firefox Developer Edition).
- Mudar o `--quick` e o `--prompt`.

## Decisions

### 1. Ícone pelo `QSystemTrayIcon` do QtWidgets

O `main.cpp` passa a criar um `QApplication`, e o `.pro` ganha `widgets`. O QtWidgets já vem no `qt6-base`, que é dependência do pacote. No Linux, o `QSystemTrayIcon` usa o `QDBusTrayIcon`, que é StatusNotifierItem com o menu exportado por DBusMenu, exatamente o que o `Tray.qml` do Omarchy consome.

- *Alternativa:* `Qt.labs.platform SystemTrayIcon` em QML. Foi descartada porque depende de um módulo "labs", sem garantia de estabilidade, e o empacotamento dele no Arch varia.
- *Alternativa:* implementar o StatusNotifierItem à mão pelo QtDBus. Foi descartada porque daria mais código para o mesmo resultado.

A classe nova `Tray` (`desktop/src/tray.{h,cpp}`) recebe o `Backend` e a janela:

- **Ícone:** dois SVG simbólicos monocromáticos, `omapasswd-tray-locked` e `omapasswd-tray-unlocked`, no `resources.qrc`, trocados no mesmo tique do `stateChanged`, que chega com o evento `locked` do daemon. O daemon já emite esse evento ao travar por tempo ou pelo hook de bloqueio de tela.
- **Menu:** um `QMenu` refeito a cada `stateChanged`.
  - **Abrir:** mostra a janela.
  - **Acesso rápido:** roda `omapasswd-gui --quick` por `QProcess::startDetached`, o mesmo caminho do atalho global. O lançador fica atrás de uma interface, para ser substituído no teste.
  - **Travar:** chama `backend.lock()`.
  - **Destravar:** mostra a janela, que já cai na tela de desbloqueio.
  - **Sincronizar agora:** chama o mesmo `sync` que a janela usa.
  - **Sair:** `QCoreApplication::quit()`.
- **Clique (`Trigger`):** mostra ou esconde a janela.
- **Barra reiniciada:** um `QDBusServiceWatcher` em `org.kde.StatusNotifierWatcher` faz `hide()`/`show()` no `QSystemTrayIcon` quando o watcher volta, para o ícone se registrar de novo.

### 2. Instância única por D-Bus

O processo principal (sem `--quick` e sem `--prompt`) tenta registrar `dev.omapasswd.Gui` no barramento da sessão e exportar `/dev/omapasswd/Gui` com o método `Show()`.

- **Nome já tem dono:** o processo novo chama `Show()` com timeout de 5 s.
  - Se o dono responder, o processo novo sai com 0.
  - Se não responder (processo travado), o processo novo abre a própria janela **sem** bandeja e sem registrar o nome, e registra um aviso. É a única exceção à instância única, e a spec a descreve. Os 5 s cobrem um processo ocupado carregando o QML, que leva menos de 1 s aqui.
- **`Show()`:** mostra a janela e pede ativação (`requestActivate`). O Hyprland foca janelas com ativação pedida.
- **Sair e abrir de novo:** "Sair" libera o nome ao encerrar, então a próxima abertura é a nova dona.
- *Alternativa:* `QLocalServer` num socket em `$XDG_RUNTIME_DIR`. Foi descartada: o D-Bus já é dependência do app (`QT += dbus`) e resolve a corrida de registro sem arquivo de trava.

### 3. Partida, fechamento e `--tray`

**Opção `tray` na partida:** o app pede `settings` ao daemon na partida, como já faz.

- `--tray` espera essa resposta por até 10 s. Ela é rápida, porque a conexão ativa o daemon pelo socket. Sem resposta, vale o padrão `true`.
- Partida normal (pelo lançador): não espera. A bandeja é aplicada quando as configurações chegam.

**`Tray::active()`** é verdadeiro quando a opção está ligada **e** existe `StatusNotifierWatcher`.

- Ativo: `setQuitOnLastWindowClosed(false)`, e o `onClosing` do `Main.qml` faz `close.accepted = false; hide()`.
- Inativo: o fechamento continua como hoje.

**`--tray` na partida:**

- Opção desligada: sai com 0, sem janela.
- Opção ligada e watcher ausente: espera o watcher por até 30 s, por `QDBusServiceWatcher`, porque a barra pode registrar a bandeja depois do autostart. Se ele aparecer, mostra o ícone. Se não, sai com 0, sem janela.
- Ligado e com watcher: carrega o `Main.qml` sem `show()`. Assim, abrir a janela depois é instantâneo, e o estado (aba, busca) se mantém entre aberturas.

**Desligar a opção com a janela escondida:** a janela é mostrada antes de o ícone sumir, para o app não ficar invisível e sem como ser encerrado.

### 4. Início com a sessão pelo XDG autostart

- O pacote instala `/etc/xdg/autostart/omapasswd.desktop`, com `Exec=omapasswd-gui --tray` e `NoDisplay=true`. O uwsm o inicia como unidade `app-omapasswd@autostart.service` depois da `graphical-session.target`.
- A opção "Iniciar com a sessão" é por usuário e sem root:
  - **desligar:** grava `~/.config/autostart/omapasswd.desktop` (respeitando `XDG_CONFIG_HOME`) com `Hidden=true`, que sobrepõe o do sistema pela regra do XDG, e o gerador não cria a unidade;
  - **ligar:** remove esse arquivo;
  - **estado:** é lido do próprio arquivo.
- *Alternativa:* uma unidade do systemd do usuário habilitada com `--global`. Foi descartada: um usuário não consegue desabilitar só para si uma unidade habilitada globalmente sem `mask`, que é confuso, e o XDG autostart é o caminho que o Omarchy já executa.
- "Mostrar ícone na bandeja" vai para o daemon, como campo `tray: bool` (padrão `true`, `#[serde(default)]`) no `Settings`, porque é preferência do app como as outras.

### 5. Chromium: chave nova, `.crx` e mecanismo por navegador

**Chave nova:**

- RSA 2048, gerada uma vez com `openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048`. A chave pública (DER em base64) substitui o `CHROMIUM_KEY` em `manifest.ts`. O ID novo é derivado dela: SHA-256 da chave pública DER, 32 primeiros dígitos hexadecimais mapeados para a–p.
- A chave privada fica em `~/.config/omapasswd-release/chromium-extension.pem` (0600) e no segredo `CHROMIUM_CRX_KEY` do GitHub.

**Empacotamento:**

- O script novo `extension/scripts/pack-crx.mjs` monta um CRX3 (cabeçalho protobuf com `SignedData.crx_id` e assinatura RSA-SHA256, como o formato do Chromium) a partir de `dist/chromium` e da chave em `OMAPASSWD_CRX_KEY`.
- **Antes de assinar, o script confere que a chave pública derivada do PEM é igual ao `CHROMIUM_KEY` do manifest, e falha se não for.** Assim, nem o CI nem o build local geram um `.crx` com ID diferente do aceito pelo `chromium.json`.

**Mecanismo por navegador** (decisão do usuário: um clique de ativação é aceito; se o arquivo de preferências for recusado, vale a política gerenciada):

- **A — arquivo de preferências:** o `<id>.json` com `{"external_crx": "/usr/share/omapasswd/extension/omapasswd.crx", "external_version": "<versão do .crx>"}` vai na pasta de extensões externas do navegador:
  - Chrome: `/usr/share/google-chrome/extensions/` e `/opt/google/chrome/extensions/`. O pacote `google-chrome` do AUR fica em `/opt/google/chrome`, e o Chrome lê as duas pastas no Linux. O pacote instala nas duas, que não conflitam, porque o mesmo ID com a mesma versão é uma instalação só;
  - Chromium: `/usr/share/chromium/extensions/`;
  - Brave: a pasta que a tarefa 1.3 confirmar.
- **B — política gerenciada**, para o navegador que recusar A: `omapasswd.json` com `{"ExtensionInstallForcelist": ["<id>;file:///usr/share/omapasswd/extension/updates.xml"]}` na pasta de políticas do navegador:
  - Chrome: `/etc/opt/chrome/policies/managed/`;
  - Chromium: `/etc/chromium/policies/managed/`;
  - Brave: `/etc/brave/policies/managed/`.

  O `updates.xml` (formato gupdate) aponta o `codebase` para o `.crx` local, e assim funciona sem rede.
  - Se a verificação mostrar que o navegador não aceita `file://`, o `update_url` passa a ser o `updates.xml` publicado na release (`latest/download/updates.xml`).
  - Nesse caso, a primeira abertura do navegador precisa de rede, e a spec diz isso.
  - O `bin/release-build` grava o `updates.xml` em `out/` antes do `sha256sum`, então ele entra no `SHA256SUMS`. O `release.yml` já envia `out/*` inteiro para a release, sem passo novo.
- **Critério de "aceito" na tarefa 1.1:** num perfil novo, a extensão aparece em `chrome://extensions` sem modo desenvolvedor; fica ativa sozinha ou depois de no máximo um clique no aviso do navegador; e o popup fala com o host nativo.
- **"Recusado":** a extensão é ignorada, bloqueada sem opção de ativar, removida no reinício ou marcada como "não é da Chrome Web Store" sem como ativar.
  - Só conta como recusa depois de descartar a pasta errada. A 1.1 testa todas as pastas conhecidas do navegador e confirma, pelo `strace -f -e trace=openat`, que o navegador abriu o `<id>.json`.
  - Se ele nunca abrir o arquivo, o problema é a pasta, não recusa.
- **O resultado é por navegador:** cada um recebe A ou B conforme a própria verificação. O resultado fica registrado numa tabela no `design.md` (seção Open Questions → resolvida) e no manual. A bandeja e o Firefox não dependem disso.
- **Remoção:** sem o `<id>.json` (A), o Chrome remove a extensão externa; sem a política (B), ela deixa de ser forçada e é removida. A tarefa 3.3 confere o comportamento real e, se a extensão ficar só desativada, o manual diz isso. A spec aceita "remover ou desativar".
- **Atualização:** o `external_version` (A) ou a versão no `updates.xml` (B) sobe com o `.crx`. O navegador reinstala quando a versão é maior.

**Native messaging:** `chromium.json` passa a ter dois `allowed_origins`, o ID antigo e o novo.

- O ID antigo sai na primeira release publicada cujo minor seja maior que o da release que trouxe o ID novo. A versão de hoje é 0.7.2, e o `bin/version-bump` só sobe o minor em commits `feat:`, enquanto os builds locais não publicam release. Por exemplo, se esta change sair na 0.8.0, o ID antigo sai na 0.9.0. Fica um item de follow-up, com o critério escrito na spec.
- Manter o ID antigo não abre uma superfície nova: o `allowed_origins` nunca protegeu contra uma extensão carregada à mão com a chave pública conhecida, que exige modo desenvolvedor e acesso local, e isso vale também para o ID novo.

### 6. Firefox: `.xpi` assinado no escopo da aplicação

- **Destino:** `/usr/lib/firefox/browser/extensions/extension@omapasswd.dev.xpi`. O Firefox carrega e ativa as extensões assinadas dessa pasta para todos os perfis, como fazem os pacotes `firefox-*` do Arch, e as remove quando o arquivo some.
- **Origem do `.xpi` no PKGBUILD:**
  - `OMAPASSWD_SIGNED_XPI=<caminho>` (CI): usa esse arquivo.
  - Sem a variável (build local), em três passos:
    1. baixa `RELEASES_URL/latest/download/updates.json`, no formato que o `manifest.ts` já gera (`{"addons": {"extension@omapasswd.dev": {"updates": [{"version", "update_link"}]}}}`), e pega a maior `version`;
    2. baixa o `.xpi` do `update_link` e o `SHA256SUMS` e o `SHA256SUMS.sig` da mesma release (`…/download/v<versão>/`);
    3. confere a assinatura (decisão 7) e o hash do `.xpi` na linha `<hash>  omapasswd-<versão>.xpi`.

    Qualquer falha resulta em pacote sem o `.xpi`, com aviso.
- **Versão do `.xpi` local:** pode estar uma versão atrás do pacote. O protocolo com o host nativo é o mesmo, e o `update_url` o mantém atualizado.
- **CI:** o passo "Assinar o .xpi no AMO" passa a vir **antes** de "Pacote e repositório pacman", e o `bin/release-build` repassa `OMAPASSWD_SIGNED_XPI` ao `makepkg`.
- **Se o Firefox não ativar o `.xpi` sozinho** (tarefa 1.4: desativado por escopo ou pedindo confirmação), vale a mesma regra do Chromium, decidida pelo usuário: usar a política (`/usr/lib/firefox/distribution/policies.json` com `ExtensionSettings`, `installation_mode: "force_installed"` e `install_url` em `file://` apontando para o `.xpi`). Ela mostra "Seu navegador está sendo gerenciado pela sua organização".
  - Como o pacote não pode sobrescrever um `policies.json` de outro dono, o pacote só instala a política se o arquivo não existir.
  - Se ele existir, o `post_install` avisa, e o usuário pode instalar o `.xpi` à mão.
  - O resultado vai para a mesma tabela.

### 7. Integridade dos arquivos baixados e `.crx` no build local

- **CI:** passa a gerar `SHA256SUMS.sig`, uma assinatura destacada com a chave GPG das releases, a mesma que assina o pacman.
- **Build local:** confere essa assinatura num `GNUPGHOME` temporário, com o `omapasswd-keyring.asc` da release, e exige que a impressão digital da chave seja exatamente a fixada no PKGBUILD (`1D94BD5B20DDB3DC57B83E84D3A46EFF3C0440FB`). Sem assinatura válida, nada baixado é usado.
- A assinatura GPG é uma defesa a mais: o navegador já confere a assinatura do `.crx` contra o ID e a da Mozilla no `.xpi`. Uma release adulterada sem as chaves não instala uma extensão com o nosso ID.
- **`.crx` no build local:**
  - Com `OMAPASSWD_CRX_KEY`: gera o arquivo com o `pack-crx.mjs`.
  - Senão: baixa o `omapasswd-<versão>.crx` da última release, verificado como acima, lê a versão do manifest dentro dele e a usa no `external_version` ou no `updates.xml`.
  - Antes da primeira release com `.crx` e `SHA256SUMS.sig`: não há o que baixar, e o pacote sai sem a instalação no Chromium e com aviso. A pasta para carregar à mão continua.
  - As releases atuais não têm `SHA256SUMS.sig`. Por isso, até a primeira release com esta change, o build local também sai sem o `.xpi`, mesmo que o `.xpi` exista na release. É o caso (e) testado na 6.2.
  - O `omapasswd-keyring.asc` já é publicado em toda release: o `bin/release-build` o exporta para `out/`, e o workflow envia `out/*`.
- **CI:** importa `CHROMIUM_CRX_KEY` num arquivo temporário (0600, apagado no fim) e exporta `OMAPASSWD_CRX_KEY`. O `bin/release-build` copia o `.crx` para `out/omapasswd-<versão>.crx`. Publicar sem a chave é recusado (`HAS_CRX`), como já acontece com GPG e AMO.

### 8. Aviso da extensão com o ID antigo

- O `omapasswd native-host` passa a ler a origem que o navegador manda como argumento (`chrome-extension://<id>/` ou o ID do Firefox) e a envia no `hello` da conexão `native-host`.
- O daemon guarda se viu o ID antigo nesta sessão e emite o evento `legacy_extension`. A GUI o mostra como aviso em "Erros e ausências visíveis", com o passo para remover a cópia carregada à mão.
- A origem só serve para esse aviso. Ela não muda nenhuma permissão, e o papel `native-host` continua o mesmo.

## Risks / Trade-offs

- [O Chrome ou o Chromium recusar o arquivo de preferências] → Política gerenciada para esse navegador (decisão do usuário), com o aviso "Gerenciado pela sua organização" documentado.
- [A política com `file://` pode não ser aceita] → Usa o `updates.xml` da release, que exige rede na primeira abertura.
- [O ID da extensão Chromium muda] → Os dois IDs ficam aceitos até o próximo minor, com aviso no app e passo no manual. Duas extensões ativas na mesma página podem mostrar dois menus de preenchimento até a antiga ser removida, e o aviso existe para isso.
- [Extensão no escopo do sistema ou forçada por política não pode ser removida pelo usuário no navegador, só desativada (A) ou nem isso (B)] → Isso fica documentado, e a extensão sai com o pacote.
- [O `.xpi` local vem de uma release mais antiga] → Decisão do usuário. A assinatura GPG e o hash são conferidos, e o `update_url` atualiza.
- [Bandeja sem fixar: o ícone fica atrás da seta na barra do Omarchy] → O manual mostra como fixar.
- [`QApplication` em vez de `QGuiApplication`] → Os testes do desktop (`desktop/bin/test`) precisam continuar passando. O QtWidgets não muda o visual do QML.
- [Um processo `--tray` sempre vivo segura memória] → O app em QML fica ocioso, e os segredos continuam no daemon, que já trava por tempo.

## Migration Plan

1. A primeira versão com esta change publica o `.crx` com o ID novo, o `SHA256SUMS.sig` e, se algum navegador precisar, o `updates.xml`. Quem tinha a extensão carregada à mão passa a ter as duas, com aviso no app, até remover a antiga.
2. Usuários do Firefox com o `.xpi` instalado à mão (escopo de perfil, mesmo ID): o Firefox prioriza o do perfil e não duplica nada.
3. Na primeira sessão depois de atualizar, o app inicia na bandeja. Quem não quiser desliga em Configurações.
4. Na primeira versão que subir o minor depois desta change: tirar o ID antigo do `chromium.json`.
5. Rollback: voltar ao pacote anterior remove o autostart, o `.crx`, os `<id>.json` e as políticas, e o `.xpi`. A extensão com o ID antigo carregada à mão continua funcionando.

## Open Questions

- **Mecanismo por navegador:** resolvido pela tarefa 1. A tabela abaixo é preenchida na implementação, e o resultado só escolhe A ou B por navegador, sem mudar a abordagem.

| Navegador | Mecanismo | Observação |
|-----------|-----------|------------|
| Chrome    | A | `google-chrome` 159 (AUR). Lê `/usr/share/google-chrome/extensions/` e `/opt/google/chrome/extensions/`. Perfil novo: instalada sozinha (`location` 2, sem `disable_reasons`, sem aviso no Linux), o service worker fala com o host nativo. Sobe o `external_version`: instala a versão nova. Some o JSON: a extensão e a pasta dela no perfil são removidas. |
| Chromium  | A | `chromium` 159. Lê `/usr/share/chromium/extensions/`. Mesmo resultado do Chrome nos três casos. |
| Brave     | fora | não instalado nesta máquina; sem teste real, fica de fora da instalação automática (decisão do usuário em 2026-12-17). O manual explica a instalação à mão. |
| Firefox   | a verificar | adiado pelo usuário em 2026-12-17; o pacote já instala o `.xpi` no escopo da aplicação. |

Como foi verificado (2026-12-17): com o pacote local instalado, `chromium` e `google-chrome-stable` em `--headless=new` com `--user-data-dir` novo, ligados pelo CDP, lendo do service worker a versão e uma resposta do `dev.omapasswd`. Atualização e remoção num `unshare -rm` com as pastas de extensões externas trocadas por uma temporária (por isso `--no-sandbox` nesse teste), e um `.crx` 0.7.3 assinado com a chave real. Nada foi gravado nas pastas do sistema. Sem `strace` na máquina, o que mostrou a leitura do JSON foi o estado do perfil (`Preferences` → `extensions.settings`).
