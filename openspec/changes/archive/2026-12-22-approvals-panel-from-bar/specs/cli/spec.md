# Spec Delta

## MODIFIED Requirements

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
