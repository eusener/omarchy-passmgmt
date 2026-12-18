# accounts Specification

## Purpose

Rege a criação e o acesso a contas no servidor auto-hospedado, o controle de dispositivos autorizados e a administração mínima necessária para operar o servidor.

## Requirements

### Requirement: Cadastro somente por convite
O servidor MUST recusar cadastros abertos. Uma conta MUST ser criada apenas com um convite de uso único e validade limitada, gerado pelo administrador.

#### Scenario: Convite válido
- **WHEN** alguém abre o app, informa o servidor e um convite válido, além de e-mail e senha mestra
- **THEN** a conta é criada, o convite é consumido e o Emergency Kit é exibido

#### Scenario: Convite expirado ou já usado
- **WHEN** o cadastro usa um convite expirado ou já consumido
- **THEN** o servidor recusa o cadastro com uma mensagem clara

### Requirement: Contas isoladas
Cada conta MUST ver e acessar somente os próprios cofres e os cofres compartilhados explicitamente com ela. Nenhuma operação da API MUST permitir que uma conta leia ou altere dados de outra conta sem um compartilhamento ativo.

#### Scenario: Acesso a cofre alheio
- **WHEN** a conta A solicita à API um cofre que pertence somente à conta B
- **THEN** o servidor responde como se o cofre não existisse

### Requirement: Autenticação sem revelar segredos ao servidor
O login no servidor MUST usar uma credencial derivada da senha mestra e da Secret Key de forma separada da chave de criptografia. O servidor MUST guardar apenas um verificador endurecido dessa credencial.

#### Scenario: Banco vazado
- **WHEN** um atacante obtém a tabela de contas
- **THEN** o verificador armazenado não permite autenticar nem derivar a chave de criptografia

### Requirement: Dispositivos autorizados
O servidor MUST registrar cada dispositivo que entra na conta, com nome, tipo e último acesso. O usuário MUST poder ver a lista e revogar um dispositivo, o que encerra imediatamente suas sessões no servidor.

#### Scenario: Notebook perdido
- **WHEN** o usuário revoga o dispositivo "notebook-trabalho" a partir do desktop de casa
- **THEN** o notebook deixa de sincronizar e precisa refazer o primeiro acesso completo para voltar

#### Scenario: Revogação de dispositivo roubado
- **WHEN** o usuário revoga um dispositivo marcando "foi roubado ou perdido"
- **THEN** o app explica que o dispositivo guarda a Secret Key e uma cópia cifrada do cofre, e oferece o fluxo de conta comprometida

### Requirement: Segundo fator opcional no servidor
O usuário MUST poder exigir uma passkey/chave FIDO2 como segundo fator para registrar novos dispositivos na conta.

#### Scenario: Novo dispositivo com segundo fator ativo
- **WHEN** um dispositivo novo apresenta senha e Secret Key corretas, mas não apresenta a chave FIDO2
- **THEN** o registro do dispositivo é recusado

### Requirement: Administração do servidor
O servidor MUST oferecer comandos administrativos de linha de comando para gerar e revogar convites, listar contas (só e-mail, data de criação e uso de armazenamento) e desativar ou apagar uma conta. O administrador MUST NOT conseguir ler os dados das contas.

#### Scenario: Gerar convite
- **WHEN** o administrador executa o comando para gerar um convite válido por 7 dias
- **THEN** o comando imprime o código do convite e o link de cadastro

#### Scenario: Apagar conta
- **WHEN** o administrador apaga uma conta
- **THEN** os cofres exclusivos dela são removidos, e ela é retirada dos cofres compartilhados, que continuam com os demais membros

### Requirement: Diagnóstico da atestação pelo administrador
O servidor MUST oferecer um comando administrativo que mostra o endereço público configurado, o endereço onde lê o certificado do proxy e o certificado que o proxy apresenta para o host público: sujeito, emissor, nomes do SAN, validade e SHA-256. O comando MUST dizer se o certificado vale para o host e sair com 0 quando vale, 1 quando não vale e 2 quando faltar configuração ou o proxy não responder.

#### Scenario: Domínio configurado errado
- **WHEN** o administrador roda o comando de diagnóstico com o endereço público `https://castilho.dev.br`, e o proxy só tem certificado para `passwd.castilho.dev.br`
- **THEN** o comando mostra o certificado padrão do proxy, diz que ele não vale para `castilho.dev.br`, sugere conferir `DOMAIN`/`PUBLIC_URL` e sai com 1

#### Scenario: Configuração correta
- **WHEN** o administrador roda o comando, e o proxy apresenta um certificado válido para o host público
- **THEN** o comando mostra os dados do certificado, diz que ele vale para o domínio e sai com 0

#### Scenario: Proxy inacessível
- **WHEN** o endereço do proxy não responde
- **THEN** o comando mostra o endereço tentado e o erro de conexão e sai com 2

#### Scenario: Configuração ausente
- **WHEN** o comando roda num shell sem `PUBLIC_URL` ou sem `ATTEST_TLS_ADDR`
- **THEN** o comando diz qual variável falta, lembra que ela vem do compose do servidor e sai com 2

### Requirement: Proteção contra força bruta
O servidor MUST limitar a taxa de tentativas de login, cadastro e uso de convites pelo endereço IP real do cliente, mesmo atrás de proxy reverso confiável. Falhas de login numa conta MUST apenas atrasar novas tentativas nela, nunca bloqueá-la, para que terceiros não consigam impedir o dono de entrar.

#### Scenario: Muitas tentativas
- **WHEN** um endereço faz 20 tentativas de login falhas em 5 minutos
- **THEN** o servidor passa a responder a esse endereço com erro de limite excedido por um período crescente

#### Scenario: Atrás do proxy reverso
- **WHEN** um endereço é limitado por excesso de tentativas
- **THEN** clientes de outros endereços continuam sendo atendidos normalmente pelo mesmo proxy

#### Scenario: Ataque à conta de outra pessoa
- **WHEN** alguém erra o login da conta do dono muitas vezes a partir de vários endereços
- **THEN** o dono continua conseguindo entrar com as credenciais corretas, no máximo com um atraso

### Requirement: Pré-login sem enumeração de contas
O endpoint que informa salt e parâmetros da KDF antes do login MUST responder de forma indistinguível para e-mails cadastrados e não cadastrados.

#### Scenario: E-mail inexistente
- **WHEN** alguém pede os parâmetros de pré-login de um e-mail que não existe, duas vezes
- **THEN** recebe nas duas vezes o mesmo salt e parâmetros plausíveis, no mesmo formato de um e-mail existente

### Requirement: Inclusão de dispositivo por QR
Um dispositivo já logado e destravado MUST poder autorizar um dispositivo novo mostrando um QR code de uso único e validade curta. Com ele, o dispositivo novo recebe a Secret Key e o endereço do servidor por um canal cifrado de ponta a ponta, e então só precisa da senha mestra.

#### Scenario: Adicionar notebook
- **WHEN** o usuário escolhe "Adicionar dispositivo" no desktop e o notebook lê o QR mostrado
- **THEN** o notebook pede só a senha mestra para concluir o acesso

#### Scenario: QR expirado
- **WHEN** o QR é lido depois de 5 minutos
- **THEN** o dispositivo novo é recusado e precisa de um QR novo
