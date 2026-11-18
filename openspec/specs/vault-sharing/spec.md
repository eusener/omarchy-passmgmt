# vault-sharing Specification

## Purpose

Permite que contas do mesmo servidor compartilhem cofres específicos com criptografia de ponta a ponta, com membros e permissões verificáveis pelos clientes, de modo que nem um servidor comprometido consiga ler ou alterar os cofres.

## Requirements

### Requirement: Compartilhar cofre com outra conta
Um membro com permissão de gerenciar MUST poder compartilhar o cofre com outra conta do mesmo servidor, informando o e-mail dela. A chave do cofre MUST ser entregue cifrada para a chave pública híbrida da conta convidada.

#### Scenario: Compartilhar cofre Família
- **WHEN** o dono compartilha o cofre "Família" com a conta de e-mail ana@exemplo.com
- **THEN** a conta convidada passa a ver o cofre Família depois da próxima sincronização

#### Scenario: E-mail sem conta
- **WHEN** o e-mail informado não pertence a nenhuma conta do servidor
- **THEN** o compartilhamento é recusado com a mensagem de que a conta não existe

### Requirement: Verificação da identidade do convidado
Antes de entregar a chave de um cofre, o app MUST mostrar a impressão digital da chave pública do convidado, para conferência fora do sistema, e MUST alertar se a chave de uma conta já conhecida mudou.

#### Scenario: Chave pública trocada pelo servidor
- **WHEN** o servidor apresenta, para um e-mail já verificado, uma chave pública diferente da registrada anteriormente
- **THEN** o app interrompe o compartilhamento e alerta sobre a mudança

### Requirement: Log de membros assinado
Toda mudança de membros, permissões ou época de chave de um cofre MUST ser um registro assinado por um membro que tinha permissão de gerenciar no momento, encadeado ao registro anterior desde a criação do cofre, que é assinada pelo criador. Os clientes MUST derivar membros e permissões apenas desse log verificado, nunca de listas informadas pelo servidor.

#### Scenario: Servidor adiciona membro sozinho
- **WHEN** o servidor insere na lista de membros uma conta que nenhum gerente adicionou
- **THEN** os clientes não encontram registro assinado para ela, não a tratam como membro e alertam sobre a inconsistência

#### Scenario: Cadeia quebrada
- **WHEN** um registro do log não se encadeia ao anterior ou tem assinatura inválida
- **THEN** o cliente para de aceitar mudanças daquele cofre e mostra um alerta de integridade

### Requirement: Entrega de chave autenticada
Cada entrega de chave de cofre MUST ser assinada pelo gerente que a concedeu e vinculada a cofre, época, destinatário e concedente. O cliente MUST recusar qualquer chave de cofre, inclusive a do próprio cofre Pessoal, que não tenha uma entrega válida consistente com o log de membros.

#### Scenario: Servidor injeta época nova
- **WHEN** o servidor anuncia uma época nova do cofre Pessoal com uma chave encapsulada por ele mesmo
- **THEN** o cliente recusa a época por falta de entrega assinada, continua cifrando com a chave vigente e alerta o usuário

#### Scenario: Cofre compartilhado falso
- **WHEN** o servidor apresenta à conta um cofre "compartilhado" cuja criação não foi assinada por uma conta conhecida
- **THEN** o cliente não exibe o cofre e não cifra nada com a chave dele

### Requirement: Permissões por membro
Cada membro MUST ter uma destas permissões: somente leitura, leitura e escrita, ou gerenciar (inclui convidar, remover e mudar permissões). Toda alteração de item MUST ser assinada pelo autor, e os clientes MUST rejeitar alterações cujo autor não tinha permissão de escrita naquela época segundo o log. O servidor MUST rejeitar essas alterações também.

#### Scenario: Membro somente leitura tenta editar
- **WHEN** um membro com permissão somente leitura tenta salvar uma alteração em item do cofre
- **THEN** o app desabilita a edição, e o servidor rejeita a alteração se ela for enviada mesmo assim

#### Scenario: Servidor aceita escrita indevida
- **WHEN** o servidor repassa uma alteração assinada por um membro somente leitura
- **THEN** os outros clientes ignoram a alteração, mantêm a versão anterior do item e registram um alerta

### Requirement: Remoção de membro com rotação de chave
Remover um membro MUST revogar o acesso dele no servidor, encerrar a época atual no log e gerar uma nova chave de cofre, distribuída apenas aos membros restantes. Os clientes MUST rejeitar alterações cifradas com a chave de uma época encerrada que tenham sido criadas depois do encerramento.

#### Scenario: Membro removido
- **WHEN** um membro é removido do cofre Família
- **THEN** ele deixa de receber o cofre, e itens criados ou alterados depois disso ficam ilegíveis para quem tiver a chave antiga

#### Scenario: Ex-membro tenta escrever com a chave antiga
- **WHEN** o ex-membro envia uma alteração cifrada com a chave da época encerrada
- **THEN** os clientes dos membros restantes rejeitam a alteração

### Requirement: Chaves de épocas anteriores
Cada chave de época MUST embrulhar a chave da época anterior, para que membros atuais e membros novos possam ler itens ainda cifrados em épocas antigas tendo só a entrega da época vigente.

#### Scenario: Membro novo lê item antigo
- **WHEN** uma conta entra no cofre na época 4 e abre um item cifrado na época 1
- **THEN** o cliente desembrulha as chaves das épocas 3, 2 e 1 a partir da chave da época 4 e exibe o item

### Requirement: Cofre sem gerente
Quando o único gerente de um cofre compartilhado sai ou tem a conta apagada, o membro mais antigo com escrita MUST ser promovido a gerente automaticamente pelo próprio cliente dele, que MUST também rotacionar a chave do cofre na primeira oportunidade.

#### Scenario: Gerente apaga a conta
- **WHEN** o administrador apaga a conta do único gerente do cofre Família
- **THEN** no próximo sync do membro mais antigo, ele assina a própria promoção e rotaciona a chave do cofre

### Requirement: Indicação visual de compartilhamento
Cofres e itens compartilhados MUST ser identificados como tal no app e na extensão, com a lista de membros visível no app.

#### Scenario: Ver membros
- **WHEN** o usuário abre os detalhes de um cofre compartilhado
- **THEN** ele vê os membros, suas permissões e quem é o dono

#### Scenario: Sugestão na extensão
- **WHEN** a extensão sugere um login que está num cofre compartilhado
- **THEN** a sugestão mostra o nome do cofre e um ícone de compartilhado
