# Spec Delta

## ADDED Requirements

### Requirement: Instalação automática da extensão
O pacote do app MUST instalar a extensão, no nível do sistema e sem modo desenvolvedor, em Chrome, Chromium e Firefox do pacman, e no Brave se o mecanismo dele for confirmado. Um navegador ausente MUST NOT causar erro. Remover o pacote MUST remover ou desativar as extensões que ele instalou. Outros navegadores ficam com a instalação manual.

#### Scenario: Chrome presente
- **WHEN** o pacote, com o `.crx`, é instalado numa máquina com o Google Chrome, e o usuário abre o Chrome
- **THEN** a extensão do omapasswd aparece instalada, sem o modo desenvolvedor ligado e sem pasta carregada à mão, e fica ativa no máximo depois de um clique único do usuário no aviso do navegador

#### Scenario: Firefox presente
- **WHEN** o pacote, com um `.xpi` assinado, é instalado numa máquina com o Firefox, e o usuário abre o Firefox
- **THEN** a extensão do omapasswd aparece instalada e ativa

#### Scenario: Navegador ausente
- **WHEN** o pacote é instalado numa máquina sem um dos navegadores
- **THEN** a instalação termina sem erro e funciona nos navegadores presentes; se o navegador for instalado depois, ele encontra a extensão ao abrir

#### Scenario: Atualização do pacote
- **WHEN** o pacote é atualizado para uma versão cuja extensão tem versão maior
- **THEN** cada navegador passa a usar a extensão nova depois de reiniciado

#### Scenario: Remoção do pacote
- **WHEN** o pacote é removido
- **THEN** na próxima abertura de cada navegador, a extensão instalada pelo pacote não aparece mais ou aparece desativada, sem falar com o app

### Requirement: Mecanismo de instalação por navegador
Cada navegador MUST usar o mecanismo sem política se ele funcionar: no Chromium, o arquivo de preferências (`external_crx`), mesmo com um clique único de ativação; no Firefox, a pasta de extensões da aplicação. Se o navegador recusar, o pacote MUST usar a política gerenciada, que mostra o aviso de navegador gerenciado. O manual MUST dizer o mecanismo de cada navegador.

#### Scenario: Navegador que aceita o arquivo de preferências
- **WHEN** o navegador instala e permite ativar a extensão vinda do arquivo de preferências
- **THEN** o pacote não instala política para ele, e o navegador não mostra "Gerenciado pela sua organização"

#### Scenario: Navegador que recusa o arquivo de preferências
- **WHEN** o navegador ignora ou bloqueia a extensão vinda do arquivo de preferências
- **THEN** o pacote instala a política gerenciada para ele, e a extensão aparece instalada e ativa sem clique; se a política depender do `updates.xml` publicado na release, isso vale a partir da primeira abertura com rede

### Requirement: Assinatura das extensões instaladas pelo pacote
A extensão instalada no Chromium MUST ser um `.crx` assinado com a chave do projeto, cujo ID é o aceito pelo manifest de native messaging. A instalada no Firefox MUST ser um `.xpi` assinado pela Mozilla. Arquivo baixado no build MUST ter o hash conferido numa lista assinada com a chave GPG das releases. Sem arquivo válido, o pacote MUST seguir sem a extensão daquele navegador e avisar no build e na instalação.

#### Scenario: Pacote do repositório
- **WHEN** o pacote da release é montado no CI
- **THEN** ele traz o `.crx` e o `.xpi` assinados da própria versão

#### Scenario: Build local sem chave
- **WHEN** o pacote é montado localmente sem a chave do `.crx` no ambiente
- **THEN** ele usa o `.crx` e o `.xpi` da última release publicada, depois de conferir a assinatura GPG da lista de hashes e o hash de cada arquivo

#### Scenario: Download inválido ou indisponível
- **WHEN** o build local não consegue baixar os arquivos, a lista de hashes não tem assinatura válida da chave das releases ou um hash diverge
- **THEN** o pacote sai sem a extensão do navegador afetado, o build e o `post_install` avisam, e a pasta para instalação manual continua no pacote

### Requirement: Troca do ID da extensão Chromium
Na troca para a chave nova, o host nativo MUST aceitar o ID antigo e o novo, para que a extensão carregada à mão continue funcionando até ser removida. O app MUST avisar quando a extensão com o ID antigo se conectar e mostrar como removê-la. O ID antigo MUST sair do manifest de native messaging na primeira release publicada cujo minor seja maior que o da release que trouxe o ID novo.

#### Scenario: Extensão antiga ainda carregada
- **WHEN** o Chrome tem a extensão antiga, carregada à mão com o ID antigo, e a nova, instalada pelo pacote
- **THEN** as duas falam com o app, e o app mostra um aviso que explica como remover a antiga em `chrome://extensions`

#### Scenario: Só a extensão nova
- **WHEN** só a extensão instalada pelo pacote se conecta
- **THEN** o app não mostra o aviso
