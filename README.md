# omapasswd

Gerenciador de senhas pessoal e auto-hospedado para o Omarchy, com criptografia
pós-quântica híbrida, sincronização zero-knowledge, extensão de navegador,
agente SSH, códigos 2FA, passkeys e backup de redes Wi-Fi.

> Em desenvolvimento. O plano completo está em
> `openspec/changes/build-omapasswd-v1/`.

## Estrutura

| Caminho | O que é |
|---|---|
| `crates/core` | Núcleo: criptografia, modelo do cofre, sync, importadores |
| `crates/proto` | Tipos da API HTTP e do IPC local |
| `crates/omapasswd` | CLI, daemon local e host de native messaging |
| `crates/server` | Servidor de sincronização auto-hospedado |
| `crates/wifi-helper` | Helper privilegiado para perfis do iwd |
| `desktop/` | App desktop Qt/QML |
| `extension/` | Extensão para Chromium e Firefox |
| `deploy/` | Docker Compose do servidor |
| `docs/` | Modelo de ameaça, protocolo criptográfico, sync, auto-hospedagem |

## Licença

MIT
