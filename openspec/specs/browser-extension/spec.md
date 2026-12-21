# browser-extension Specification

## Purpose

Leva o cofre para dentro do navegador: preencher logins, salvar credenciais novas e atualizar senhas alteradas, com proteção contra phishing, em Chromium/Brave e Firefox.

## Requirements

### Requirement: Navegadores suportados
A extensão MUST funcionar em navegadores baseados em Chromium (Chromium, Chrome, Brave) e no Firefox instalados como pacote do sistema, com o mesmo comportamento. Navegadores em Flatpak ou Snap, que não suportam native messaging, MUST ser detectados e informados como não suportados.

#### Scenario: Mesmo recurso nos dois
- **WHEN** o usuário preenche um login no Brave e depois no Firefox
- **THEN** o fluxo e o resultado são os mesmos nos dois navegadores

### Requirement: Conexão com o app local
A extensão MUST obter dados do cofre exclusivamente pela sessão local do omapasswd, via native messaging. Ela MUST NOT guardar segredos em armazenamento persistente do navegador. Sem o app instalado ou em execução, a extensão MUST mostrar como resolver.

#### Scenario: App não instalado
- **WHEN** a extensão não consegue falar com o host nativo
- **THEN** o popup explica que o omapasswd para desktop é necessário e mostra o comando de instalação

#### Scenario: Cofre travado
- **WHEN** o usuário abre o popup com o cofre travado e escolhe destravar
- **THEN** o painel de desbloqueio desce da barra, com o app na bandeja ou fechado, e a janela principal não aparece

#### Scenario: Destravar pelo menu no campo
- **WHEN** o usuário escolhe "Destravar" no menu inline de um campo de login
- **THEN** o mesmo painel desce da barra, e depois de destravar o menu do campo oferece os logins do site

#### Scenario: Desbloqueio cancelado
- **WHEN** o usuário nega o pedido no painel ou deixa o prazo do painel passar
- **THEN** o cofre continua travado, e a extensão volta a oferecer "Destravar"

### Requirement: Acesso restrito da extensão
O canal da extensão com o app local MUST aceitar só as operações de que ela precisa (sugerir, preencher, salvar e atualizar itens, gerar senha, operações de passkey, destravar e travar), sempre limitadas à origem do frame que fez o pedido, determinada pelo navegador e não pela página. Listar o cofre inteiro, exportar e apagar MUST ser impossíveis por esse canal.

#### Scenario: Extensão tenta exportar
- **WHEN** a extensão (por um bug ou comprometimento) pede ao app a lista de todos os itens ou uma exportação
- **THEN** o app recusa a operação

### Requirement: Proteção contra clickjacking
Antes de preencher, a extensão MUST confirmar que o campo de destino e a sua própria interface estão realmente visíveis e não encobertos nem transparentes. Preencher cartão, código TOTP ou usar passkey MUST exigir uma confirmação adicional numa interface que a página não consiga encobrir.

#### Scenario: Menu encoberto por banner falso
- **WHEN** a página deixa o menu da extensão transparente ou o cobre com outro elemento e induz um clique sobre ele
- **THEN** a extensão não preenche nada

#### Scenario: Campo invisível
- **WHEN** o formulário de destino tem opacidade zero ou está fora da área visível
- **THEN** a extensão não preenche nada

### Requirement: Preenchimento por correspondência de domínio
A extensão MUST sugerir apenas logins cuja URL corresponde ao site atual pelo domínio registrável (eTLD+1), com opção por item de exigir o host exato. Cartões e códigos TOTP MUST exigir o host exato por padrão. Em páginas sem HTTPS, a não ser `localhost`, a extensão MUST NOT preencher, salvo em itens com a opção "permitir HTTP" ativada pelo usuário, e mesmo então avisando.

#### Scenario: Sugestão no campo
- **WHEN** o usuário foca o campo de usuário em https://github.com/login
- **THEN** aparece um menu inline com os logins do GitHub, e escolher um preenche usuário e senha

#### Scenario: Domínio parecido
- **WHEN** o usuário está em https://github.com.login-seguro.example
- **THEN** nenhum login do GitHub é sugerido

#### Scenario: Roteador em HTTP
- **WHEN** o usuário abre http://192.168.0.1 e o item do roteador tem "permitir HTTP" ativado
- **THEN** a extensão sugere o login com um aviso de conexão não cifrada

#### Scenario: Iframe de outra origem
- **WHEN** o formulário de login está num iframe de origem diferente da página principal
- **THEN** a extensão só preenche se o domínio do iframe corresponder ao item, e mostra esse domínio na sugestão

### Requirement: Atalho de preenchimento
A extensão MUST preencher o login correspondente mais recente por um atalho de teclado configurável (padrão Ctrl+Shift+L), pedindo a escolha quando houver mais de um.

#### Scenario: Um único login
- **WHEN** o usuário pressiona Ctrl+Shift+L numa página com um único login correspondente
- **THEN** usuário e senha são preenchidos

### Requirement: Salvar login novo
Ao detectar o envio de um formulário de login ou cadastro com credenciais que não existem no cofre, a extensão MUST oferecer salvá-las, permitindo escolher o cofre e editar o título.

#### Scenario: Cadastro em site novo
- **WHEN** o usuário cria uma conta num site e envia o formulário
- **THEN** aparece uma barra perguntando se quer salvar, e aceitar cria o Login com a URL do site

#### Scenario: Nunca para este site
- **WHEN** o usuário escolhe "Nunca para este site"
- **THEN** a extensão deixa de oferecer salvar naquele domínio

### Requirement: Atualizar senha alterada
Quando o usuário envia uma senha diferente da guardada para um login existente, ou preenche um formulário de troca de senha, a extensão MUST oferecer atualizar o item, mantendo a senha anterior no histórico.

#### Scenario: Troca de senha
- **WHEN** o usuário troca a senha num formulário de "alterar senha"
- **THEN** a extensão oferece atualizar o login, e aceitar grava a nova senha e guarda a anterior no histórico

### Requirement: Gerar senha no formulário
Em campos de nova senha, a extensão MUST oferecer uma senha gerada, que é preenchida no campo e na confirmação, e salva como rascunho até o envio do formulário.

#### Scenario: Gerar em cadastro
- **WHEN** o usuário foca o campo "nova senha" num cadastro
- **THEN** o menu inline oferece "Usar senha gerada", e aceitar preenche os dois campos

### Requirement: Preencher cartões, identidades e 2FA
A extensão MUST preencher campos de cartão de crédito e de endereço/identidade a partir dos itens correspondentes, e o código TOTP do login no campo de 2FA. Na identidade, CPF, número do endereço e bairro MUST ir para os campos próprios quando a página os tiver. Um campo de documento genérico MUST receber o CPF ou, sem ele, o outro documento. O número do cartão MUST ser preenchido só com os dígitos, e a validade no formato que o campo da página pede.

#### Scenario: Código 2FA após login
- **WHEN** depois do login o site pede o código de autenticação
- **THEN** o menu inline oferece o código atual do item usado no login

#### Scenario: Cadastro brasileiro
- **WHEN** a página de cadastro tem campos de CPF, CEP, número e bairro, e o usuário escolhe uma identidade com esses dados
- **THEN** cada valor vai para o campo correspondente, com o CPF e o CEP no formato do item

#### Scenario: Validade com ano de dois dígitos
- **WHEN** o campo de validade da página pede MM/AA e o cartão vence em 08/2030
- **THEN** a extensão preenche "08/30"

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
