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
- **WHEN** o usuário abre o popup com o cofre travado
- **THEN** o popup oferece destravar, o que abre a janela de desbloqueio do app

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
