# Spec Delta

## ADDED Requirements

### Requirement: Exclusão de itens entre dispositivos
Apagar um item num dispositivo MUST movê-lo para a Lixeira em todos os outros dispositivos que têm o cofre, no próximo sync de cada um, mesmo que o conteúdo do item não tenha mudado. Mover um item para outro cofre MUST tirá-lo do cofre de origem em todos os dispositivos. Quando um dispositivo tem uma edição ainda não enviada do mesmo item, a edição MUST prevalecer, e o item MUST continuar nos dois lados.

#### Scenario: Apagar com o outro dispositivo aberto
- **WHEN** o usuário apaga uma nota no desktop, com o celular aberto, destravado e com rede
- **THEN** em até 10 segundos a nota some da lista do celular e aparece na Lixeira dele

#### Scenario: Apagar com o outro dispositivo travado
- **WHEN** o usuário apaga uma nota no desktop com o celular travado e depois destrava o celular
- **THEN** a nota não está mais na lista do celular depois do primeiro sync

#### Scenario: Apagar o mesmo item em dois dispositivos
- **WHEN** dois dispositivos sem rede apagam o mesmo item e voltam à rede
- **THEN** o item fica na Lixeira dos dois

#### Scenario: Mover para outro cofre
- **WHEN** o usuário move um item de um cofre para outro no desktop
- **THEN** o celular mostra o item só no cofre de destino depois do sync

#### Scenario: Restaurar depois de apagar
- **WHEN** um item apagado num dispositivo é restaurado pela Lixeira em qualquer um deles
- **THEN** ele volta à lista em todos depois do sync

#### Scenario: Edição concorrente
- **WHEN** o celular edita uma nota sem rede, o desktop apaga a mesma nota, e o celular volta à rede
- **THEN** a nota continua nos dois dispositivos, com a edição do celular

#### Scenario: Resposta do servidor perdida
- **WHEN** um dispositivo salva um item, a resposta do servidor se perde, e o usuário apaga o item antes do próximo sync
- **THEN** o item continua apagado nesse dispositivo e é apagado nos outros

### Requirement: Recuperação de exclusões perdidas
Um dispositivo que ignorou exclusões em versões anteriores MUST aplicá-las sozinho no primeiro sync bem-sucedido de cada cofre depois da atualização, a partir do registro de alterações guardado no aparelho. A recuperação MUST NOT apagar um item que foi editado ou restaurado depois da exclusão, nem um item com alteração local ainda não enviada, e MUST NOT gerar alterações novas para os outros dispositivos.

#### Scenario: Nota que ficou para trás
- **WHEN** o celular ainda mostra uma nota que o desktop apagou na versão anterior, e o usuário atualiza e abre o app com rede
- **THEN** a nota vai para a Lixeira do celular depois do sync, com a data em que foi apagada

#### Scenario: Item restaurado depois
- **WHEN** o item foi apagado e depois restaurado ou editado em outro dispositivo
- **THEN** ele continua na lista

#### Scenario: Primeiro sync falha
- **WHEN** o primeiro sync depois da atualização falha
- **THEN** a recuperação acontece no primeiro que der certo

#### Scenario: Cofre congelado
- **WHEN** o cofre está congelado por falha de integridade
- **THEN** nada muda nele até voltar a sincronizar, e então a recuperação acontece

#### Scenario: Restauração ainda não baixada
- **WHEN** o item foi apagado e restaurado no desktop enquanto o celular estava desligado, e o celular sincroniza já atualizado
- **THEN** o item continua na lista, sem passar pela Lixeira

#### Scenario: Volta à versão antiga
- **WHEN** o aparelho volta à versão antiga, ignora uma exclusão e é atualizado de novo
- **THEN** a exclusão é aplicada no primeiro sync

#### Scenario: Alteração local não enviada
- **WHEN** o aparelho tem uma edição não enviada do item cuja exclusão se perdeu
- **THEN** a edição é enviada, e o item continua nos dois lados
