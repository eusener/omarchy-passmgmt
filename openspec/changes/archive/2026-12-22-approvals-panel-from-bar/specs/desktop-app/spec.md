# Spec Delta

## MODIFIED Requirements

### Requirement: Pedidos descem da barra
Os pedidos de outros programas (destravar o cofre, aprovar um terminal ou uma assinatura SSH) MUST aparecer, onde o ambiente gráfico permite, num painel que desce da barra, com o pedido e a resposta num só cartão, esteja o app aberto, na bandeja ou fechado. A janela principal e o acesso rápido MUST NOT mostrá-los. No pedido de destravar, o painel MUST trazer a senha mestra e os botões Negar (Cancelar, quando o próprio usuário pediu pelo ícone) e Destravar lado a lado.

#### Scenario: Extensão pede para destravar
- **WHEN** a extensão pede para destravar com o cofre travado
- **THEN** desce da barra um painel com "A extensão do navegador pediu para destravar o cofre", o campo da senha mestra e os botões Negar e Destravar

#### Scenario: Terminal ou SSH pede para destravar
- **WHEN** um comando do omapasswd sem terminal interativo, ou o agente SSH, precisa do cofre travado
- **THEN** desce o mesmo painel, com o título dizendo que foi o terminal ou uma conexão SSH que pediu, e os botões Negar e Destravar

#### Scenario: Aprovação com o app na bandeja
- **WHEN** um terminal novo ou uma conexão SSH precisa de aprovação, com o app na bandeja
- **THEN** o painel desce com o pedido e os botões de negar e permitir, e a janela principal continua escondida

#### Scenario: Aprovação com a janela principal aberta
- **WHEN** um terminal novo precisa de aprovação com a janela principal à vista
- **THEN** o painel desce, e a janela principal não mostra o pedido nem escurece

#### Scenario: Aprovação com o app fechado
- **WHEN** uma conexão SSH precisa de aprovação e o app foi encerrado por "Sair"
- **THEN** o painel desce, e responder não abre o app

#### Scenario: Responder fecha o painel
- **WHEN** o usuário responde ao pedido, qualquer que seja
- **THEN** o painel sobe de volta para a barra e o processo do painel encerra, sem afetar o app na bandeja

## ADDED Requirements

### Requirement: Uma aprovação por vez
O sistema MUST mostrar as aprovações uma de cada vez, na ordem de chegada. Cada pedido MUST ter 90 segundos para ser respondido, contados de quando o painel dele é aberto; sem resposta, MUST contar como recusado. O sistema MUST manter no máximo 16 pedidos entre o que está na tela e a fila, e recusar na hora os que passarem disso.

#### Scenario: Dois pedidos ao mesmo tempo
- **WHEN** duas conexões SSH para hosts diferentes pedem aprovação juntas
- **THEN** aparece o primeiro pedido e, depois da resposta, o segundo, cada um com a sua resposta

#### Scenario: Prazo de quem esperou na fila
- **WHEN** o primeiro pedido expira sem resposta, com outro na fila
- **THEN** o segundo aparece e tem os seus próprios 90 segundos

#### Scenario: Painel encerrado à força
- **WHEN** o processo do painel de uma aprovação morre sem responder
- **THEN** o pedido é recusado, e o próximo da fila aparece

#### Scenario: Pedidos demais
- **WHEN** há 16 pedidos pendentes e chega outro
- **THEN** ele é recusado na hora, sem mudar o que está na tela, e o comando do terminal diz que há pedidos demais esperando resposta

### Requirement: Uma permissão atende os pedidos iguais
Uma permissão que vale além de um uso MUST atender também os pedidos pendentes que ela cobre, sem mostrá-los. Uma permissão de um só uso e a recusa de uma assinatura MUST valer só para o pedido na tela.

#### Scenario: Permitir até travar com iguais na fila
- **WHEN** três assinaturas da mesma chave, host e terminal estão pendentes, e o usuário escolhe "Permitir até travar" na primeira
- **THEN** as três são feitas, e nenhum outro painel aparece para elas

#### Scenario: Permitir uma vez com iguais na fila
- **WHEN** três assinaturas iguais estão pendentes e o usuário escolhe "Permitir uma vez"
- **THEN** só a primeira é feita, e a segunda aparece

### Requirement: Aprovações encerradas antes da resposta
Travar o cofre MUST recusar todas as aprovações pendentes e fechar o painel delas. Quando o programa que pediu encerra a conexão, o pedido dele MUST sair da tela ou da fila em até 2 segundos.

#### Scenario: Cofre trava com o painel aberto
- **WHEN** o cofre trava com uma aprovação na tela e outra na fila
- **THEN** o painel sobe, as duas são recusadas, e nada é assinado nem entregue

#### Scenario: Pedido encerrado antes de o painel aparecer
- **WHEN** o cofre trava, ou quem pediu desiste, com o painel ainda iniciando
- **THEN** o painel não chega a aparecer

#### Scenario: Usuário desiste do comando
- **WHEN** o usuário interrompe o `git push` com Ctrl+C e o painel dele está aberto
- **THEN** o painel sobe sozinho, e o próximo pedido da fila aparece

### Requirement: Aprovar exige um gesto deliberado
O painel de aprovação MUST abrir sem nenhum botão escolhido, e os botões que aprovam MUST ficar inativos no primeiro meio segundo em que o pedido está à vista. Negar e Esc MUST recusar o pedido desde o início. O teclado sozinho MUST bastar para responder.

#### Scenario: Digitando quando o painel aparece
- **WHEN** o usuário está digitando num editor, o painel aparece, e as teclas seguintes, incluindo espaço e Enter, vão para ele
- **THEN** o pedido não é aprovado

#### Scenario: Clique duplo entre dois pedidos
- **WHEN** o usuário aprova um pedido com clique duplo e o próximo painel aparece sob o ponteiro
- **THEN** o segundo clique não aprova o próximo pedido

#### Scenario: Responder só com o teclado
- **WHEN** o usuário chega com Tab a um botão de permitir, já ativo, e pressiona Enter ou espaço
- **THEN** o pedido é aprovado como o botão diz

#### Scenario: Recusar com Esc
- **WHEN** o usuário pressiona Esc no painel de aprovação
- **THEN** o painel sobe, e quem pediu recebe a recusa
