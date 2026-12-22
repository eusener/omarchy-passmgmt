# Spec Delta

## MODIFIED Requirements

### Requirement: Confirmação de uso
Cada assinatura MUST exigir aprovação do usuário no painel de pedidos do app, que mostra a chave, o processo solicitante e, quando o cliente SSH informar, o host de destino. O usuário MUST poder aprovar uma vez ou lembrar a aprovação para aquela chave, aquele host e aquela sessão de terminal até o cofre travar. A identificação do processo MUST resistir à reutilização de PID.

#### Scenario: Aprovar para a sessão
- **WHEN** o usuário aprova o `git` para github.com com "Permitir até travar"
- **THEN** os próximos pushes para github.com desse mesmo terminal não pedem confirmação até o cofre travar

#### Scenario: Outro host na mesma sessão
- **WHEN** depois de lembrar a aprovação para github.com, o mesmo terminal pede assinatura para conectar em outro host
- **THEN** uma nova confirmação é pedida, mostrando o novo host

#### Scenario: Cofre trava antes da assinatura
- **WHEN** o cofre trava com a confirmação pendente
- **THEN** o agente responde com falha, nada é assinado e nenhuma aprovação é lembrada

#### Scenario: Cofre trava e destrava logo após a resposta
- **WHEN** o cofre trava e é destravado entre a aprovação e a assinatura
- **THEN** o agente responde com falha, e nenhuma aprovação é lembrada

#### Scenario: Destravar e aprovar
- **WHEN** o ssh pede uma assinatura com o cofre travado e o usuário destrava no painel
- **THEN** o painel de destravar sobe, e em seguida desce o da confirmação
