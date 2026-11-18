# sync Specification

## Purpose

Mantém os cofres consistentes entre todos os dispositivos e o servidor, funcionando offline e nunca perdendo uma alteração por conflito.

## Requirements

### Requirement: Offline-first
Cada dispositivo MUST manter uma cópia local cifrada de todos os cofres a que tem acesso. Leitura, criação e edição MUST funcionar sem conexão, e as alterações MUST ficar em fila até a próxima sincronização.

#### Scenario: Editar sem rede
- **WHEN** o usuário edita um item sem conexão
- **THEN** a alteração é salva localmente, o item aparece como "pendente de sync" e é enviado quando a conexão volta

### Requirement: Sincronização incremental
A sincronização MUST transferir apenas o que mudou desde o último estado conhecido por aquele dispositivo, para cada cofre.

#### Scenario: Uma alteração em outro dispositivo
- **WHEN** um item é alterado no desktop e o notebook sincroniza em seguida
- **THEN** o notebook baixa só aquele item, não o cofre inteiro

### Requirement: Propagação rápida
Clientes conectados MUST ser notificados pelo servidor quando um cofre que eles acessam mudar, e MUST sincronizar em poucos segundos. Sem notificação disponível, MUST sincronizar periodicamente, pelo menos a cada 5 minutos.

#### Scenario: Senha salva pelo navegador
- **WHEN** a extensão salva um login novo no desktop
- **THEN** o login aparece no notebook, que está online, em menos de 10 segundos

#### Scenario: Sem canal de notificação
- **WHEN** a conexão de notificações não pode ser mantida (por exemplo, um proxy que a derruba)
- **THEN** o cliente sincroniza por consulta periódica a cada 5 minutos, no máximo

### Requirement: Conflitos sem perda de dados
Quando dois dispositivos alteram o mesmo item a partir da mesma versão, o sistema MUST mesclar automaticamente as alterações em campos diferentes. Quando o mesmo campo tiver sido alterado nos dois, a versão mais recente MUST prevalecer e a outra MUST ficar preservada no histórico do item, com uma indicação de conflito para o usuário.

#### Scenario: Campos diferentes
- **WHEN** o desktop altera a senha e o notebook, offline, altera as notas do mesmo item
- **THEN** depois do sync, o item tem a senha nova e as notas novas

#### Scenario: Mesmo campo
- **WHEN** os dois dispositivos alteram a senha do mesmo item, offline
- **THEN** prevalece a alteração mais recente, a outra senha fica no histórico, e o item mostra um aviso de conflito resolvido

### Requirement: Integridade do estado do cofre
Cada alteração MUST ser assinada pelo autor junto com a sua posição no log do cofre (sequência e hash da entrada anterior). O cliente MUST recusar estados em que o servidor reverteu, reordenou ou omitiu alterações dentro da cadeia que o cliente já viu, e MUST alertar o usuário.

#### Scenario: Servidor reverte o cofre
- **WHEN** o servidor passa a responder com uma versão do cofre mais antiga que a já sincronizada pelo dispositivo
- **THEN** o cliente recusa o estado, mantém a cópia local e mostra um alerta de integridade

#### Scenario: Escrita própria descartada
- **WHEN** o servidor confirma o envio de uma alteração e depois serve uma cadeia que não a contém
- **THEN** o cliente detecta a ausência da própria entrada, reenvia a alteração e alerta o usuário

### Requirement: Escritas concorrentes no mesmo cofre
Quando dois dispositivos tentam acrescentar entradas a partir da mesma cabeça do log, o servidor MUST aceitar só a primeira e responder às outras com conflito de cabeça. O dispositivo recusado MUST refazer a operação sobre a nova cabeça e assiná-la de novo, sem intervenção do usuário.

#### Scenario: Itens diferentes ao mesmo tempo
- **WHEN** o desktop e o notebook salvam itens diferentes do mesmo cofre no mesmo instante
- **THEN** as duas alterações acabam no log em sequência, e nenhuma é perdida

### Requirement: Checkpoints assinados
Para permitir a limpeza de histórico, um cliente com permissão de escrita MUST poder publicar um checkpoint assinado com o estado do cofre e a cabeça do log. Um dispositivo novo MUST verificar o cofre a partir do checkpoint mais recente cuja assinatura seja de um membro válido segundo o log de membros.

#### Scenario: Dispositivo novo depois da limpeza
- **WHEN** um dispositivo novo entra depois que entradas antigas do log foram apagadas
- **THEN** ele verifica o cofre a partir do checkpoint assinado, sem precisar das entradas apagadas

### Requirement: Cabeças do log assinadas pelo servidor
A cada resposta de sincronização, o servidor MUST assinar com a sua chave de identidade a cabeça atual dos logs de cada cofre (cofre, sequência, hash, horário). O cliente MUST guardar as cabeças assinadas que recebeu e recusar respostas sem assinatura válida.

#### Scenario: Resposta sem assinatura
- **WHEN** a resposta de sync traz uma cabeça sem assinatura válida da chave fixada
- **THEN** o cliente descarta a resposta e mostra um alerta de integridade

### Requirement: Detecção de bifurcação entre dispositivos
Dispositivos da mesma conta MUST comparar as cabeças assinadas fora do servidor: no pareamento por QR, automaticamente quando estiverem na mesma rede local e por um código curto exibido em "Integridade". Duas cabeças assinadas incompatíveis MUST ser tratadas como prova de bifurcação (fork): o cofre para de sincronizar, e o usuário é alertado com a prova.

#### Scenario: Fork detectado na rede local
- **WHEN** o desktop e o notebook estão na mesma rede, e o servidor assinou, para o mesmo cofre, cabeças que não se estendem uma à outra
- **THEN** os dois dispositivos param de sincronizar aquele cofre e mostram o alerta de fork, com as duas cabeças assinadas como prova

#### Scenario: Visões consistentes
- **WHEN** os dispositivos comparam as cabeças e uma é prefixo da outra
- **THEN** a comparação é registrada como bem-sucedida, com data, em "Integridade"

#### Scenario: Conferir manualmente
- **WHEN** o usuário abre "Integridade" de um cofre em dois dispositivos sincronizados
- **THEN** os dois mostram o mesmo código curto da cabeça do log

### Requirement: Descoberta na rede local com consentimento
A comparação na rede local MUST ser autenticada e cifrada com as chaves dos próprios dispositivos da conta, MUST NOT anunciar e-mail nem nome da conta na rede, e MUST poder ser desativada. Se o firewall bloquear a comparação, o app MUST mostrar a regra necessária, sem alterar o firewall por conta própria.

#### Scenario: Dispositivo de outra pessoa na rede
- **WHEN** um dispositivo de outra conta do omapasswd está na mesma rede
- **THEN** ele não consegue identificar a conta nem participar da comparação

#### Scenario: Firewall bloqueando
- **WHEN** o ufw está ativo e bloqueia a porta usada na comparação
- **THEN** a tela "Integridade" mostra "comparação na rede local bloqueada pelo firewall" e o comando exato para liberar

### Requirement: Limite declarado da detecção de bifurcação
O sistema MUST documentar que uma bifurcação só é detectada quando dois dispositivos comparam cabeças fora do servidor, e MUST mostrar em "Integridade" há quanto tempo cada cofre não é comparado, alertando depois de 30 dias sem comparação.

#### Scenario: Muito tempo sem comparar
- **WHEN** um cofre não é comparado com outro dispositivo há 30 dias
- **THEN** o app sugere uma conferência por QR ou pelo código curto

### Requirement: Status de sincronização visível
O app MUST mostrar o estado da sincronização (sincronizado, sincronizando, offline, erro com motivo) e a hora do último sync bem-sucedido.

#### Scenario: Servidor fora do ar
- **WHEN** o servidor não responde
- **THEN** o app mostra "offline" com a hora do último sync, e as alterações continuam na fila

### Requirement: Compatibilidade de versões
O servidor MUST anunciar a versão mínima de cliente e as versões de protocolo que aceita. Um cliente abaixo do mínimo MUST continuar funcionando offline com o cache local e MUST mostrar que precisa ser atualizado para sincronizar.

#### Scenario: Cliente desatualizado
- **WHEN** o servidor foi atualizado e exige uma versão de cliente maior que a instalada
- **THEN** o app continua destravando e mostrando os itens, mas exibe "atualize o omapasswd para sincronizar" e não envia alterações
