# Proposal

## Why

"Destravar" no ícone da barra abre a janela principal inteira, e na extensão muitas vezes não abre nada: com o app na bandeja, o pedido vai para uma janela escondida e expira. O painel que desce da barra já existe, mas só aparece com o app fechado.

## What Changes

- "Destravar" no menu do ícone passa a descer o painel de desbloqueio, sem abrir a janela principal.
- "Destravar" na extensão (popup, menu no campo e passkey) sempre desce o painel, com o app na bandeja, com a janela aberta ou com o app fechado. Os pedidos do terminal e do agente SSH para destravar seguem o mesmo caminho.
- O painel diz quem pediu (você, a extensão, o terminal ou o SSH), fecha com Esc e abre no monitor em uso.
- Há um painel por vez: pedidos simultâneos se juntam, e destravar por qualquer meio fecha o painel e atende todos.
- O painel segue o Omarchy sem alterá-lo: não reserva espaço, não prende o teclado depois de aberto e respeita as animações desligadas.
- Sem suporte a painel preso à barra (X11, GNOME), aparece um modal pequeno, centrado e acima das outras janelas, no lugar da janela de 1168×720 de hoje.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `desktop-app`: "Destravar" no ícone da bandeja e os pedidos de destravar usam o painel; regras de integração com o Omarchy, de painel único e do modal alternativo.
- `browser-extension`: destravar pela extensão abre o painel, e não a janela do app.

## Impact

- **Daemon** (`crates/omapasswd`): roteamento e ciclo de vida dos pedidos de destravar (`prompts.rs`, `session.rs`, `server.rs`) e um método novo, só para a GUI.
- **App desktop** (`desktop/src`): `tray.cpp`, `backend.cpp`, `main.cpp`, `theme.cpp`, `Main.qml`, `PromptPanel.qml`, `UnlockView.qml` e traduções.
- **Pacote**: `wayland` passa a ser dependência direta; hoje já vem pelo Qt.
- **Extensão**: sem mudança de código. O native messaging e o `unlock.prompt` continuam iguais.
- **Documentação**: README e `docs/manual.html`.
