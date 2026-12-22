# cli Specification

## Purpose

Integra o omapasswd ao terminal: consultar e gerar segredos, injetá-los em comandos sem gravá-los em disco e automatizar tarefas com saída estruturada.

## Requirements

### Requirement: Referências a segredos
O CLI MUST resolver referências no formato `opw://<cofre>/<item>/<campo>` (por exemplo, `opw://Pessoal/GitHub/senha`), aceitando nome ou identificador para o cofre e o item.

#### Scenario: Ler um campo
- **WHEN** o usuário executa `omapasswd read opw://Pessoal/GitHub/senha`
- **THEN** a senha é impressa na saída padrão sem quebra de linha extra, e o código de saída é 0

#### Scenario: Referência ambígua
- **WHEN** existem dois itens chamados "GitHub" no cofre Pessoal
- **THEN** o comando falha com código 1 e lista os identificadores dos candidatos na saída de erro

### Requirement: Injeção de segredos em comandos
O CLI MUST executar um comando com variáveis de ambiente cujos valores são referências resolvidas na hora (`omapasswd run`), lidas de um arquivo `.env` ou de argumentos, sem gravar os valores em disco.

#### Scenario: Rodar com segredos
- **WHEN** um `.env` contém `DATABASE_URL=opw://Dev/Postgres/url` e o usuário executa `omapasswd run --env-file .env -- ./app`
- **THEN** `./app` recebe `DATABASE_URL` com o valor real, e o arquivo `.env` continua contendo só a referência

### Requirement: Comandos de consulta e edição
O CLI MUST oferecer pelo menos: `list`, `get`, `read`, `search`, `create`, `edit`, `delete`, `generate`, `totp`, `lock`, `unlock`, `status`, `sync` e `account list|add|switch`. Cada um aceita `--json`, termina com código 0 em sucesso e 1 em erro, e escreve os erros na saída de erro.

#### Scenario: Listar em JSON
- **WHEN** o usuário executa `omapasswd list --vault Pessoal --json`
- **THEN** a saída é um array JSON de itens com id, título, tipo e URLs, sem segredos

#### Scenario: Código 2FA
- **WHEN** o usuário executa `omapasswd totp GitHub`
- **THEN** o código atual de 6 dígitos é impresso

### Requirement: Desbloqueio pelo terminal
Com o cofre travado, comandos que precisam de segredos MUST pedir o desbloqueio: pela janela do app, quando há sessão gráfica, ou com leitura sem eco no terminal, caso contrário. Em execução não interativa, MUST falhar com mensagem clara.

#### Scenario: Script sem terminal
- **WHEN** um script sem TTY e sem sessão gráfica chama `omapasswd read` com o cofre travado
- **THEN** o comando falha com código 1 e a mensagem "cofre travado", sem ficar esperando

### Requirement: Autorização por sessão de terminal
Mesmo com o cofre destravado, o CLI MUST obter aprovação no painel de pedidos do app antes de entregar segredos ou listar itens a uma sessão de terminal nova. A aprovação MUST valer só para aquela sessão de terminal, identificada de forma que não sirva para outro processo reaproveitar, e MUST expirar após 10 minutos sem uso ou quando o cofre travar.

#### Scenario: Primeiro uso no terminal
- **WHEN** o usuário executa `omapasswd read …` num terminal recém-aberto
- **THEN** o painel mostra "Permitir que o terminal “<nome>” acesse o omapasswd?", e o comando só prossegue depois da aprovação

#### Scenario: Processo de outro terminal
- **WHEN** um script iniciado fora do terminal aprovado (por exemplo, por um serviço em segundo plano) executa `omapasswd list`
- **THEN** uma nova aprovação é pedida, e sem ela o comando falha com código 1

#### Scenario: Vários comandos juntos no mesmo terminal
- **WHEN** um script num terminal novo executa cinco `omapasswd read` em paralelo
- **THEN** um só pedido aparece, e a resposta, permitir ou negar, vale para os cinco

#### Scenario: Novo comando depois da recusa
- **WHEN** o usuário nega o pedido, e depois o mesmo terminal executa outro comando que precisa de aprovação
- **THEN** um novo pedido aparece

#### Scenario: Cofre trava antes da aprovação
- **WHEN** o cofre trava com a aprovação pendente
- **THEN** o comando falha com código 1, e o terminal não fica aprovado

### Requirement: Segredos mascarados na saída de comandos
O `omapasswd run` MUST substituir na saída padrão e na saída de erro do comando filho qualquer ocorrência dos valores injetados por `<oculto>`, a não ser que o usuário passe `--no-masking`.

#### Scenario: Programa imprime a variável
- **WHEN** o comando filho imprime o valor de `DATABASE_URL`
- **THEN** o terminal mostra `<oculto>` no lugar do valor

### Requirement: Segredos fora do histórico do shell
O CLI MUST NOT aceitar valores de segredo como argumentos de linha de comando ao criar ou editar itens. Os valores MUST vir de entrada interativa, da entrada padrão ou do gerador.

#### Scenario: Criar login pelo terminal
- **WHEN** o usuário executa `omapasswd create login --title VPS --username root --generate-password`
- **THEN** o item é criado com uma senha gerada, e nenhuma senha aparece no histórico do shell

### Requirement: Skill para agentes
O CLI MUST incluir `omapasswd skill install`, que instala uma skill curta para agentes de código orientando a usar referências `opw://` e `omapasswd run` em vez de ler segredos. A skill é orientação, não controle de acesso: o acesso do agente continua sujeito à autorização por sessão de terminal.

#### Scenario: Instalar skill
- **WHEN** o usuário executa `omapasswd skill install`
- **THEN** a skill é gravada no diretório de skills do usuário, e o caminho é impresso
