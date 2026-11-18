# breach-check Specification

## Purpose

Avisa quando senhas guardadas aparecem em vazamentos públicos ou são fracas ou reutilizadas, sem expor as senhas a nenhum serviço externo.

## Requirements

### Requirement: Checagem de vazamento por k-anonimato
O sistema MUST verificar senhas contra a base Pwned Passwords enviando apenas os 5 primeiros caracteres hexadecimais do hash SHA-1 de cada senha, com preenchimento das respostas ativado. A senha e o hash completo MUST NOT sair do dispositivo.

#### Scenario: Senha vazada
- **WHEN** uma senha do cofre aparece na base de vazamentos
- **THEN** o item é marcado como "vazada", com o número de ocorrências, e aparece na Watchtower

#### Scenario: Conteúdo da requisição
- **WHEN** a checagem é executada
- **THEN** cada requisição contém apenas um prefixo de 5 caracteres hexadecimais, sem usuário, URL ou identificador do cofre

### Requirement: Quando checar
A checagem MUST rodar ao salvar ou alterar uma senha e periodicamente para todo o cofre (padrão: semanal), e MUST poder ser desativada nas configurações.

#### Scenario: Salvar senha vazada
- **WHEN** o usuário salva um login com uma senha presente na base
- **THEN** o app avisa antes de concluir e sugere gerar outra

#### Scenario: Checagem desativada
- **WHEN** o usuário desativa a checagem de vazamentos
- **THEN** nenhuma requisição à base é feita

### Requirement: Senhas reutilizadas e fracas
O sistema MUST identificar localmente senhas usadas em mais de um item e senhas de força estimada baixa, sem nenhuma consulta externa.

#### Scenario: Reutilização
- **WHEN** a mesma senha está em 3 logins de sites diferentes
- **THEN** os 3 itens aparecem agrupados em "Reutilizadas"

### Requirement: Dispensar alertas
O usuário MUST poder dispensar o alerta de um item específico (por exemplo, uma senha de teste), o que o tira da Watchtower até a senha mudar.

#### Scenario: Ignorar item
- **WHEN** o usuário escolhe "Ignorar" numa senha fraca de um roteador de testes
- **THEN** o item sai da lista de fracas e volta só se a senha for alterada
