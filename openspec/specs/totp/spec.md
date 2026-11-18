# totp Specification

## Purpose

Substitui apps autenticadores, gerando códigos 2FA baseados em tempo para os logins guardados no cofre.

## Requirements

### Requirement: Geração de códigos TOTP
O sistema MUST gerar códigos TOTP conforme a RFC 6238, com SHA-1, SHA-256 ou SHA-512, de 6 a 8 dígitos e período configurável (padrão de 30 segundos), mostrando o tempo restante do código atual.

#### Scenario: Código com vetor da RFC
- **WHEN** o segredo e o instante são os vetores de teste da RFC 6238
- **THEN** os códigos gerados são iguais aos esperados pela RFC

#### Scenario: Exibir no item
- **WHEN** o usuário abre um Login com TOTP
- **THEN** o código atual aparece com um indicador do tempo restante e é atualizado sozinho

### Requirement: Cadastro por URI, segredo ou QR code
O usuário MUST poder cadastrar o TOTP colando uma URI `otpauth://totp/…`, digitando o segredo em Base32, abrindo uma imagem de QR code ou selecionando uma região da tela que contém o QR code.

#### Scenario: Capturar QR da tela
- **WHEN** o usuário clica em "Ler QR da tela" e seleciona a região com o QR exibido pelo site
- **THEN** o segredo, o emissor e a conta são preenchidos no item

#### Scenario: URI inválida
- **WHEN** a URI ou o segredo não puder ser decodificado
- **THEN** o app mostra o erro e não salva o campo

### Requirement: Códigos de recuperação
Itens com TOTP MUST poder guardar códigos de recuperação do 2FA como campo próprio, marcando os já usados.

#### Scenario: Marcar código usado
- **WHEN** o usuário marca um código de recuperação como usado
- **THEN** ele aparece riscado, e a contagem de códigos restantes diminui

### Requirement: Tolerância a relógio
A geração MUST usar o relógio do sistema, e o app MUST alertar quando detectar, pela resposta do servidor de sync, um desvio de mais de 30 segundos.

#### Scenario: Relógio adiantado
- **WHEN** o relógio local está 2 minutos adiantado em relação ao servidor
- **THEN** o app avisa que os códigos 2FA podem falhar
