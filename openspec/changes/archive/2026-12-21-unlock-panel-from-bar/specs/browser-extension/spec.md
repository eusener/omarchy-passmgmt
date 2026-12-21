# Spec Delta

## MODIFIED Requirements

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
