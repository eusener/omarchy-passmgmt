# omapasswd

![A janela do omapasswd: cofres à esquerda, a lista de itens no meio e o login aberto à direita](docs/images/omapasswd.png)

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

## App desktop

`omapasswd open` abre a janela principal (ou `omapasswd` no lançador, Super + Espaço). A janela segue a cor de destaque e o arredondamento do tema do Omarchy, e o idioma escolhido em Configuração › Idioma, ao vivo.

| Atalho | O que faz |
|---|---|
| `Ctrl+F` | Buscar |
| `↑` `↓` e `Enter` | Navegar pela lista e abrir o item |
| `Ctrl+N` | Novo login (o botão `+` cria os outros tipos) |
| `Ctrl+E` / `Ctrl+S` / `Esc` | Editar, salvar e cancelar a edição |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Desfazer e refazer na edição |
| `Ctrl+C` | Copiar a senha (com texto selecionado, copia a seleção) |
| `Ctrl+Shift+C` | Copiar o usuário |
| `Ctrl+Alt+C` | Copiar o código 2FA |
| `Ctrl+R` | Sincronizar agora |
| `Ctrl+L` | Travar |
| `Ctrl+,` | Configurações |
| `?` | Mostrar os atalhos |
| `Q` | Sair (pergunta antes se houver edição não salva) |

### Acesso rápido

`omapasswd quick` abre uma busca flutuante: digite, escolha com as setas e copie com `Enter` ou `Ctrl+C` (senha), `Ctrl+Shift+C` (usuário) ou `Ctrl+Alt+C` (código 2FA). A janela fecha logo depois de copiar; com o cofre travado, ela pede o desbloqueio primeiro. Ela tem o app id `omapasswd-quick`, separado da janela principal, para receber regras próprias.

Para abri-la com `Super + Ctrl + /` (livre nos atalhos padrão do Omarchy, ao lado do `Super + Shift + /` das senhas), acrescente em `~/.config/hypr/bindings.lua`:

```lua
o.bind("SUPER + CTRL + SLASH", "omapasswd quick access", "omapasswd quick")
```

E, para ela flutuar no centro e ficar fora de compartilhamentos de tela, em `~/.config/hypr/looknfeel.lua`:

```lua
o.window("^omapasswd-quick$", { float = true, center = true, size = { 640, 420 }, no_screen_share = true })
```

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
| `omapasswd open` / `quick` | Abre a janela principal ou a busca flutuante |

Senhas nunca entram por argumento (elas ficariam no histórico do shell): use `--password-stdin`, o prompt ou `--generate-password`.

```sh
# .env com referências em vez de valores
echo 'DATABASE_URL=opw://Dev/Postgres/url' > .env
omapasswd run --env-file .env -- ./app
```

## Licença

MIT
