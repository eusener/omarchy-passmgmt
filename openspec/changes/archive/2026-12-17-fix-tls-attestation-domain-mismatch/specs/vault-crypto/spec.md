# Spec Delta

## ADDED Requirements

### Requirement: Atestação só de certificados do domínio público
O servidor MUST atestar só o certificado TLS que o proxy apresenta quando ele for válido para o host do endereço público configurado. Valem um nome DNS ou IP do SAN, inclusive curinga. O host é normalizado em minúsculas, sem ponto final e sem porta. Um certificado com outro nome MUST NOT entrar na atestação. O servidor MUST registrar o erro no log, com o nome pedido, os nomes recebidos e a configuração a corrigir.

#### Scenario: Domínio configurado diferente do domínio servido
- **WHEN** o endereço público configurado é `castilho.dev.br`, e o proxy, sem certificado para esse nome, apresenta o certificado padrão dele
- **THEN** o certificado padrão não é atestado, o log do servidor mostra um erro com `castilho.dev.br`, o sujeito e os SANs recebidos e a orientação de conferir `DOMAIN`/`PUBLIC_URL`, e `/v1/identity` não publica atestação

#### Scenario: Certificado válido para o domínio
- **WHEN** o endereço público é `passwd.castilho.dev.br`, e o proxy apresenta um certificado com esse nome, ou com `*.castilho.dev.br`, no SAN
- **THEN** o certificado é atestado como hoje, e o cadastro e a sincronização funcionam

#### Scenario: Endereço público com porta ou maiúsculas
- **WHEN** o endereço público é `https://Passwd.Castilho.dev.br:8443/`, e o certificado tem `passwd.castilho.dev.br` no SAN
- **THEN** o certificado é atestado

#### Scenario: Certificado autoassinado com SAN
- **WHEN** o homelab usa um certificado autoassinado com o host público no SAN, seja um nome DNS ou um IP
- **THEN** o certificado é atestado, e o primeiro acesso segue com a confirmação da impressão digital

#### Scenario: Certificado só com CN
- **WHEN** o certificado apresentado tem o host público só no CN, sem SAN
- **THEN** ele não é atestado, e o erro no log diz que falta o nome no SAN

#### Scenario: Certificado divergente depois de uma atestação válida
- **WHEN** o servidor já atestou um certificado válido, e uma leitura posterior do proxy traz um certificado com outro nome
- **THEN** o certificado divergente não entra na atestação, as atestações válidas já publicadas continuam até sair da lista, o erro vai para o log, e as leituras passam a seguir o intervalo de nova tentativa rápida até o proxy voltar a servir um certificado válido

### Requirement: Nova tentativa rápida da atestação
Enquanto a última leitura do proxy não tiver atestado um certificado válido, seja por falha de conexão ou por nome divergente, o servidor MUST começar a leitura seguinte no máximo 45 segundos depois do fim da anterior, em vez de esperar o ciclo normal de 10 minutos. O mesmo problema MUST NOT ir para o log a cada tentativa: só quando aparece ou muda. A recuperação MUST ser registrada uma vez.

#### Scenario: Certificado do Let's Encrypt emitido depois da subida
- **WHEN** o servidor sobe junto com um proxy que ainda serve o certificado padrão, e o certificado do domínio fica pronto 2 minutos depois
- **THEN** o certificado do domínio é atestado em até 60 segundos depois de ficar pronto, e o cliente consegue criar a conta

#### Scenario: Configuração errada persistente
- **WHEN** o domínio configurado continua divergente por uma hora
- **THEN** o servidor continua tentando no máximo a cada 45 segundos, e o log mostra o erro uma vez, não a cada tentativa

#### Scenario: Recuperação
- **WHEN** depois de um período de erro uma leitura atesta um certificado válido
- **THEN** o log registra a recuperação uma vez, e o intervalo volta a 10 minutos

### Requirement: Motivo da falta de atestação visível no cliente
Sem atestação publicada, `/v1/identity` MUST responder 503 com um código que distingue "certificado ainda não lido" de "certificado não vale para o domínio configurado". O cliente MUST mostrar uma mensagem própria para cada caso, escolhida só pelo código. Ele MUST NOT exibir texto vindo do servidor, enviar credenciais nem afrouxar verificações. Um 503 sem código MUST continuar a ser tratado como "ainda não pronto".

#### Scenario: Criar conta com o domínio mal configurado
- **WHEN** o usuário clica em "Criar conta", e o servidor responde 503 com o código de nome divergente
- **THEN** o app diz que o servidor está mal configurado (o certificado dele não vale para o domínio configurado) e orienta a avisar o administrador, sem o prefixo "servidor inacessível" e sem mostrar um erro de TLS ou de certificado não atestado

#### Scenario: Conta já configurada conecta durante o erro
- **WHEN** um dispositivo com a chave do servidor já fixada sincroniza enquanto o servidor responde 503 com o código de nome divergente
- **THEN** o cofre segue offline com a mesma mensagem de configuração, sem alerta de identidade alterada e sem apagar nenhum estado local

#### Scenario: Servidor ainda preparando o certificado
- **WHEN** o servidor responde 503 com o código de atestação pendente
- **THEN** o app diz que o servidor ainda está preparando o certificado e pede para tentar de novo em instantes

#### Scenario: Texto do servidor ignorado
- **WHEN** o corpo do 503 traz o código de nome divergente e um `message` com texto arbitrário
- **THEN** o app mostra só a mensagem própria dele, sem o texto recebido

#### Scenario: Interceptação continua recusada
- **WHEN** um intermediário apresenta um certificado próprio e repassa um documento de identidade com atestação válida
- **THEN** o cliente continua recusando a conexão com o erro de certificado não atestado, como hoje
