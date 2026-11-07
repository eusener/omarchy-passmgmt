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

## Terminal

O `omapasswd` fala com o daemon local. Na primeira vez que um terminal pede segredos, o app pede aprovação, que vale para aquela sessão de terminal por 10 minutos sem uso e cai quando o cofre trava. Todo comando aceita `--json`, termina com código 0 em sucesso e 1 em erro, e escreve os erros na saída de erro.

| Comando | O que faz |
|---|---|
| `omapasswd status` | Estado do cofre e do daemon |
| `omapasswd unlock` / `lock [--account ID]` | Destrava (senha pedida sem eco) ou trava |
| `omapasswd sync` | Sincroniza com o servidor |
| `omapasswd account list` / `add --server URL --email E` / `switch [E]` | Contas do dispositivo |
| `omapasswd vaults` | Cofres |
| `omapasswd list [--vault V]` / `search TEXTO` | Itens, sem segredos |
| `omapasswd get ITEM [--reveal]` | Um item (segredos ocultos sem `--reveal`) |
| `omapasswd read opw://cofre/item/campo` | Valor de um campo, sem quebra de linha |
| `omapasswd totp ITEM` | Código 2FA atual |
| `omapasswd create login --title T [--username U] [--url URL] (--generate-password \| --password-stdin)` | Cria um login |
| `omapasswd create note --title T < texto` | Cria uma nota segura |
| `omapasswd edit ITEM [--title] [--username] [--url] [--notes] [--password-stdin \| --generate-password] [--totp-stdin]` | Altera um item |
| `omapasswd delete ITEM` | Manda para a lixeira |
| `omapasswd generate [--length N] [--no-symbols] [--words N] [--pin N]` | Gera senha, frase-senha ou PIN |
| `omapasswd run [--env-file .env] [--env NOME=opw://…] -- comando` | Executa com segredos em variáveis de ambiente, escondidos na saída |
| `omapasswd skill install` | Instala a skill para agentes de código |

Senhas nunca entram por argumento (elas ficariam no histórico do shell): use `--password-stdin`, o prompt ou `--generate-password`.

```sh
# .env com referências em vez de valores
echo 'DATABASE_URL=opw://Dev/Postgres/url' > .env
omapasswd run --env-file .env -- ./app
```

## Licença

MIT
