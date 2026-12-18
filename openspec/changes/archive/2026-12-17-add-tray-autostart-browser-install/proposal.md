# Proposal

## Why

O app desktop só existe enquanto a janela está aberta, então o omapasswd não fica à mão: nada na barra, nada ao entrar na sessão. As extensões de navegador dependem de passos manuais. No Chromium, isso significa o modo desenvolvedor, com aviso a cada início; no Firefox, baixar e instalar um `.xpi`. Por isso a extensão nem chega a ser usada. Ver `INTENT.md`.

## What Changes

- **Ícone na bandeja:** o `omapasswd-gui` ganha o modo `--tray`, que roda em segundo plano com um ícone StatusNotifierItem, mostrado pela bandeja da barra do Omarchy. O ícone muda entre travado e destravado. O clique abre ou esconde a janela, e o menu tem Abrir, Acesso rápido, Travar/Destravar, Sincronizar agora e Sair.
- **Uma instância só:** abrir o app pelo lançador com o modo bandeja já rodando traz a janela existente, por D-Bus. Com a bandeja ligada, fechar a janela só a esconde.
- **Início com a sessão:** o pacote instala `/etc/xdg/autostart/omapasswd.desktop`, que roda `omapasswd-gui --tray`. O Omarchy (uwsm) inicia esses arquivos pela `xdg-desktop-autostart.target`.
- **Configurações:** "Mostrar ícone na bandeja" (no daemon, ao lado das outras) e "Iniciar com a sessão" (um arquivo `~/.config/autostart/omapasswd.desktop` com `Hidden=true` desliga). As duas vêm ligadas.
- **Extensão Chromium instalada pelo pacote:** o pacote passa a trazer um `.crx` assinado. Para cada navegador (Chrome, Chromium e, se funcionar, Brave), usa o arquivo de preferências (`<id>.json` com `external_crx`), se ele for aceito, mesmo com um clique de ativação. Se o navegador recusar, usa a política gerenciada (`ExtensionInstallForcelist`), que mostra "Gerenciado pela sua organização". As duas regras são decisões do usuário, e uma verificação no começo da implementação escolhe o mecanismo de cada navegador.
- **BREAKING (extensão Chromium):** a chave privada do ID atual foi perdida. Uma chave nova muda o ID da extensão. O manifest de native messaging aceita os dois IDs até o próximo minor. O app avisa quando a extensão antiga se conecta, e quem a carregou à mão precisa removê-la.
- **Extensão Firefox instalada pelo pacote:** o `.xpi` assinado pelo AMO vai para `/usr/lib/firefox/browser/extensions/extension@omapasswd.dev.xpi`.
  - O pacote do repositório usa o `.xpi` da própria versão: o CI passa a assinar antes de montar o pacote.
  - O build local baixa o `.xpi` assinado da última release publicada e confere o hash numa lista assinada com a chave GPG das releases. Sem rede, sem release ou com verificação falhando, pula o Firefox com um aviso.
- **CI da release:** gera e publica também o `.crx`, assinado com a chave nova (segredo `CHROMIUM_CRX_KEY`), e o `SHA256SUMS.sig`. O build local usa a chave, se estiver no ambiente, ou baixa o `.crx` da última release com a mesma verificação.
- **Documentação:** o manual troca os passos manuais pela instalação automática e explica como remover a extensão carregada à mão.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `desktop-app`: requisitos novos de ícone na bandeja, instância única, início com a sessão e as duas configurações. A requisição "Instalação como pacote do sistema" passa a incluir o início com a sessão e as extensões.
- `browser-extension`: requisitos novos de instalação automática pelo pacote (Chrome, Chromium, Firefox e, se confirmado, Brave), mecanismo por navegador, assinatura e verificação dos arquivos, e troca do ID Chromium com aviso.

## Impact

- **Desktop** (`desktop/src`):
  - `main.cpp` troca `QGuiApplication` por `QApplication`, porque o `QSystemTrayIcon` é do QtWidgets, que já vem no `qt6-base`, e ganha o modo `--tray`;
  - uma classe nova para a bandeja e a instância única, com D-Bus `dev.omapasswd.Gui`;
  - `Main.qml` passa a esconder a janela ao fechar;
  - a página de Configurações ganha as duas chaves;
  - `omapasswd.pro` acrescenta `widgets`.
- **Daemon** (`crates/omapasswd/src/daemon/settings.rs`): campo `tray`. O `native-host` passa a repassar a origem da extensão, e o daemon emite `legacy_extension`.
- **Extensão** (`extension/src/manifest.ts`, `scripts/`): chave pública nova e script de empacotamento `.crx`.
- **Pacote** (`pkgbuild/PKGBUILD`, `omapasswd.install`, arquivos novos de autostart e de preferências ou políticas dos navegadores), `pkgbuild/native-messaging/chromium.json` (dois IDs), `bin/release-build`, `.github/workflows/release.yml`.
- **Segredos:** `CHROMIUM_CRX_KEY` novo no GitHub. A chave privada também fica guardada com o usuário.
- **Documentação:** `docs/manual.html`, `README.md`.
