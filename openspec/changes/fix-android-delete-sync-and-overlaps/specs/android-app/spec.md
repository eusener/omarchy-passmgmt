# Spec Delta

## Purpose

Leva o cofre para o celular Android: entrar, destravar, consultar, editar e sincronizar os itens com os outros dispositivos da conta.

## ADDED Requirements

### Requirement: Item apagado em outro aparelho
Quando o item aberto é apagado em outro dispositivo ou deixa de estar disponível depois de um sync, o app MUST fechar o detalhe, avisar o usuário e deixar de mostrar o conteúdo do item. Numa edição em andamento, o app MUST manter o que o usuário digitou e, se ele salvar um item que foi para a Lixeira, MUST trazer o item de volta e avisar disso. Se o item não existe mais no cofre, salvar MUST mostrar um erro e manter a tela com o que foi digitado.

#### Scenario: Detalhe aberto
- **WHEN** a nota aberta no celular é apagada no desktop e o celular sincroniza
- **THEN** o app volta para a lista e avisa que o item foi apagado em outro dispositivo

#### Scenario: Tablet
- **WHEN** a nota está aberta ao lado da lista num tablet e é apagada no desktop
- **THEN** o painel do detalhe fica vazio, com o mesmo aviso

#### Scenario: Edição em andamento
- **WHEN** o usuário está editando a nota no celular quando a exclusão chega, e toca em salvar
- **THEN** a nota volta ao cofre com o que ele digitou, também no desktop, e o app avisa que ela tinha sido apagada

#### Scenario: Item que saiu do cofre durante a edição
- **WHEN** o item em edição foi movido para outro cofre no desktop, e o usuário toca em salvar
- **THEN** o app explica que o item não está mais neste cofre, e o texto digitado continua na tela, podendo ser copiado

### Requirement: Pedido de biometria sem sobreposição
Enquanto o Android mostra o pedido de digital ou rosto em "Cofre travado", a tela MUST mostrar só o título, o motivo do bloqueio com a conta e o cadeado, no alto. O campo de senha, os botões e as notas MUST aparecer quando o pedido termina sem destravar o cofre.

#### Scenario: Pedido automático
- **WHEN** o usuário abre o app com o cofre travado, a biometria ativada e o celular em pé
- **THEN** o pedido aparece sem cobrir nenhum texto, campo ou botão do app

#### Scenario: Escolher a senha
- **WHEN** o usuário toca em "Usar senha" no pedido, ou o cancela
- **THEN** o campo de senha e os botões aparecem, e o pedido não volta sozinho

#### Scenario: Biometria indisponível
- **WHEN** a biometria não pode ser usada (depois de reiniciar, senha pedida a cada 14 dias ou biometria desativada)
- **THEN** o campo de senha aparece direto, com a explicação

#### Scenario: Pedir de novo
- **WHEN** o usuário toca em "Usar biometria" depois de cancelar
- **THEN** o campo e os botões somem de novo enquanto o pedido está na tela

### Requirement: Botão de novo item com o teclado aberto
Na tela do cofre, com o teclado aberto, o botão de novo item e os avisos MUST ficar visíveis e tocáveis acima dele.

#### Scenario: Novo item durante a busca
- **WHEN** o usuário toca na busca do cofre e o teclado abre
- **THEN** o botão "Novo item" fica acima do teclado, sem cobrir o campo de busca

#### Scenario: Teclado fechado
- **WHEN** o teclado fecha
- **THEN** o botão volta ao canto da tela, acima da barra de navegação
