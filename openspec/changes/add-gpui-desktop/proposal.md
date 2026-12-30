# Proposal

## Why

O client já é Rust, mas a interface desktop é QML e C++, presa ao Omarchy. Um app novo em Rust com gpui-kit, com a integração de sistema isolada, prepara os ports para outras distros, macOS e Windows. Ele nasce em paralelo, sem tirar o app atual de quem o usa.

## What Changes

- App desktop novo para Linux, instalado por um pacote separado e com nome próprio no lançador, usando o mesmo daemon e o mesmo cofre.
- Visual neutro da biblioteca, em claro, escuro ou conforme o sistema, com JetBrains Mono, sem vidro. Referência: `mockups/`.
- Telas: desbloqueio, cofre em três colunas, detalhe, edição, gerador, Watchtower, configurações, acesso rápido e pedidos.
- Ícone de cada credencial escolhido pelo contexto (título, site ou tipo), sem consultar a rede.
- Uma escolha de qual app cuida do segundo plano: ícone na bandeja, início com a sessão, acesso rápido e pedidos. O padrão continua sendo o atual, e nunca há dois ícones.
- Para as funções sem tela nova, o app novo abre o atual.
- Um protótipo do painel vem primeiro e decide se o trabalho continua.

O app atual não muda de aparência nem perde função.

## Capabilities

### New Capabilities

- `portable-desktop-app`: o app desktop portável, com aparência própria, telas do cofre, ícones por contexto, painéis, bandeja e convivência com o app atual.

### Modified Capabilities

Nenhuma. `desktop-app` continua descrevendo o app atual, que segue sendo o padrão.

## Impact

- **Código novo:** `desktop-next/`, um workspace Cargo próprio.
- **Daemon e CLI (`crates/omapasswd`):** nova configuração com o app do segundo plano, respeitada pelos pedidos, por `omapasswd quick` e pelo novo `omapasswd tray`; aviso às janelas quando um item ou uma configuração muda; volta ao app atual quando o novo não consegue mostrar um pedido. Sem método novo no IPC.
- **App atual:** o "Acesso rápido" do menu chama `omapasswd quick`; o ícone some quando o app novo assume o segundo plano; as configurações são recarregadas quando mudam em outro lugar.
- **Pacotes:** `omapasswd-quick.desktop` e `omapasswd-autostart.desktop` passam a chamar `omapasswd quick` e `omapasswd tray`; novo `pkgbuild/desktop-next/`, fora da release.
- **Dependências:** gpui-kit 1.2.0 e gpui 0.3.0 (Apache-2.0), com versões exatas; em execução, Vulkan, fontconfig e libxkbcommon.
- **CI e versão:** job próprio para o workspace novo; `bin/version-bump` passa a incluí-lo.
