# server-deploy Specification

## Purpose
Define como a imagem do servidor é publicada, o que ela contém e como o deploy no Dokploy a usa sem sobrecarregar a máquina.

## Requirements

### Requirement: Deploy no Dokploy sem compilar
O compose do Dokploy MUST usar uma imagem já publicada e MUST NOT compilar nada na máquina do deploy. Quando a imagem não pode ser baixada, o deploy MUST falhar sem parar o servidor em uso.

#### Scenario: Deploy de uma versão publicada
- **WHEN** o usuário faz o Deploy no Dokploy e a imagem da versão existe
- **THEN** a imagem é baixada, nenhuma etapa de compilação roda, e `/v1/info` mostra a versão nova

#### Scenario: Imagem indisponível
- **WHEN** o usuário faz o Deploy de uma versão cuja imagem não existe ou não pode ser baixada
- **THEN** o deploy falha com o erro da imagem, e o servidor que já rodava continua respondendo

### Requirement: Versão da imagem definida pelo repositório
O compose do Dokploy MUST apontar por padrão para a imagem da versão atual do repositório, por número de versão. O usuário MUST poder escolher outra versão por variável de ambiente. Subir a versão do projeto MUST atualizar esse padrão.

#### Scenario: Subir a versão
- **WHEN** o `bin/version-bump` passa a versão de X para Y
- **THEN** o commit de versão muda a imagem padrão do compose do Dokploy de X para Y

#### Scenario: Escolher a versão
- **WHEN** o usuário define `OMAPASSWD_VERSION` com uma versão já publicada e faz o Deploy
- **THEN** o servidor sobe com a imagem dessa versão

### Requirement: Publicação da imagem por versão
Enviar a tag `vX.Y.Z` MUST publicar a imagem `X.Y.Z` do servidor, compilada do commit da tag. A publicação MUST ser recusada quando a tag não bate com a versão do repositório, quando a imagem dessa versão já existe ou quando não dá para saber se ela existe. PRs MUST NOT publicar imagens.

#### Scenario: Tag de versão
- **WHEN** a tag `vX.Y.Z` é enviada, com o arquivo `VERSION` em X.Y.Z
- **THEN** a imagem `X.Y.Z` fica disponível, e o servidor dela informa a versão X.Y.Z

#### Scenario: Versão já publicada
- **WHEN** a publicação roda de novo para uma versão que já tem imagem
- **THEN** ela falha com uma mensagem clara, e a imagem existente não muda

#### Scenario: Tag divergente
- **WHEN** a publicação roda para uma tag que não é `vX.Y.Z` ou não bate com o arquivo `VERSION` dela
- **THEN** ela falha antes de compilar, e nada é publicado

#### Scenario: Registro sem resposta
- **WHEN** a consulta sobre a imagem existente falha por rede ou autenticação
- **THEN** a publicação falha, e nada é enviado

#### Scenario: PR que muda o servidor
- **WHEN** um PR muda o código do servidor ou a imagem
- **THEN** a imagem é compilada e testada, e nada é publicado

### Requirement: Limites de recursos do servidor
No deploy pelo Dokploy, o contêiner do servidor MUST ter limite de memória e de CPU, com padrões adequados a uma máquina de 4 GB. O usuário MUST poder mudá-los por variável de ambiente. Dentro dos limites padrão, o servidor MUST atender ao mesmo tempo até três transferências de anexos do tamanho máximo e dez logins, sem ser encerrado por falta de memória.

#### Scenario: Limites padrão
- **WHEN** o servidor sobe sem variáveis de limite definidas
- **THEN** o contêiner tem 1 GB de memória e 1 CPU como limite

#### Scenario: Limite ajustado
- **WHEN** o usuário define `SERVER_MEMORY=2G` e faz o Deploy
- **THEN** o limite de memória do contêiner passa a 2 GB

#### Scenario: Carga com anexos grandes
- **WHEN** três anexos de 50 MiB são enviados e dez logins são feitos ao mesmo tempo, com os limites padrão
- **THEN** todos os pedidos são concluídos, e o contêiner não reinicia

#### Scenario: Vários dispositivos baixando
- **WHEN** três dispositivos baixam ao mesmo tempo um anexo de 50 MiB, com os limites padrão
- **THEN** os três recebem o anexo inteiro, e o contêiner não reinicia

### Requirement: Imagem só com o necessário
A imagem do servidor MUST conter só o sistema base e o binário do servidor, e MUST rodar sem privilégios de root. O contexto de build MUST levar só os arquivos que a compilação do servidor lê.

#### Scenario: Conteúdo da imagem
- **WHEN** a imagem é inspecionada
- **THEN** não há código-fonte, ferramentas de compilação nem pacotes instalados além dos do sistema base, e o processo roda com o usuário 10001

#### Scenario: Comandos de administração
- **WHEN** o administrador abre um terminal no contêiner e executa `omapasswd-server admin identity check`
- **THEN** o comando funciona como antes

#### Scenario: Arquivos locais grandes
- **WHEN** a imagem é compilada numa cópia de trabalho com builds do app, da extensão e do Android
- **THEN** nada disso é enviado ao build

### Requirement: Dados preservados na atualização
Trocar o deploy que compilava pelo que baixa a imagem MUST manter o volume de dados, a chave de identidade e as variáveis de ambiente já definidas.

#### Scenario: Primeiro deploy com a imagem pronta
- **WHEN** um usuário com o deploy antigo faz o Deploy do compose novo sem mudar o Environment
- **THEN** o servidor sobe com a mesma impressão digital de identidade, e os apps continuam sincronizando sem confirmar nada
