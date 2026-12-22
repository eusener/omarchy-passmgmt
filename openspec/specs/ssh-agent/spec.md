# ssh-agent Specification

## Purpose

Guarda chaves SSH no cofre e as disponibiliza ao `ssh`, ao `git` e a outras ferramentas por um agente SSH local, sem que a chave privada toque o disco em claro.

## Requirements

### Requirement: Gerar e importar chaves SSH
O usuário MUST poder gerar chaves Ed25519 (padrão) ou RSA de 4096 bits, e importar chaves OpenSSH existentes, inclusive as protegidas por senha. Cada item MUST mostrar a chave pública e a impressão digital SHA256, prontas para copiar.

#### Scenario: Gerar chave
- **WHEN** o usuário cria um item Chave SSH com "Gerar Ed25519"
- **THEN** o item mostra a chave pública no formato `ssh-ed25519 AAAA… comentário` e a impressão digital

#### Scenario: Importar chave protegida
- **WHEN** o usuário importa `~/.ssh/id_ed25519`, que tem senha
- **THEN** o app pede a senha da chave, decifra o arquivo e salva a chave no cofre, sem alterar nem apagar o arquivo original

### Requirement: Agente SSH
O sistema MUST expor um socket compatível com o protocolo do ssh-agent, acessível somente ao usuário, que lista as chaves SSH marcadas para uso no agente e assina com elas.

#### Scenario: Conectar num servidor
- **WHEN** `SSH_AUTH_SOCK` aponta para o socket do omapasswd e o usuário executa `ssh vps`
- **THEN** o ssh autentica com a chave do cofre

#### Scenario: Cofre travado
- **WHEN** o ssh pede uma assinatura com o cofre travado
- **THEN** o omapasswd pede o desbloqueio e só então assina, ou recusa se o usuário cancelar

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

### Requirement: Encaminhamento de agente
O agente MUST reconhecer pedidos que chegam por encaminhamento de agente (`ForwardAgent`), quando o cliente SSH informar o vínculo de sessão, e MUST recusá-los por padrão. O usuário MUST poder liberar o encaminhamento por chave, sempre com confirmação a cada uso que mostra o host intermediário e o de destino.

#### Scenario: Pedido encaminhado de um servidor remoto
- **WHEN** um processo num servidor remoto, conectado com `ForwardAgent yes`, pede uma assinatura pelo agente encaminhado
- **THEN** o agente recusa, a não ser que a chave permita encaminhamento e o usuário aprove mostrando os dois hosts

#### Scenario: Pedido inesperado
- **WHEN** um processo desconhecido pede uma assinatura e o usuário nega
- **THEN** o agente responde com falha, e nada é assinado

### Requirement: Configuração do cliente SSH
O sistema MUST oferecer um comando que mostra a configuração necessária (`IdentityAgent` ou `SSH_AUTH_SOCK`) e, apenas com confirmação explícita, a acrescenta ao `~/.ssh/config`.

#### Scenario: Configurar
- **WHEN** o usuário executa `omapasswd ssh setup`
- **THEN** o comando mostra o trecho de configuração e pergunta antes de alterar qualquer arquivo

### Requirement: Assinatura de commits Git
As chaves do agente MUST poder ser usadas para assinar commits Git com assinatura SSH.

#### Scenario: Commit assinado
- **WHEN** o Git está configurado com `gpg.format=ssh` e a chave pública do cofre
- **THEN** `git commit -S` assina por meio do agente do omapasswd
