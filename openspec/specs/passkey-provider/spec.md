# passkey-provider Specification

## Purpose

Faz do omapasswd um provedor de passkeys: cria e guarda credenciais WebAuthn de sites no cofre e as usa para autenticar, sincronizadas entre dispositivos.

## Requirements

### Requirement: Criar passkey
Quando um site pede a criação de uma credencial WebAuthn, a extensão MUST oferecer salvar a passkey no omapasswd, mostrando o site e a conta. A confirmação MUST acontecer dentro do próprio navegador, sem tirar o foco da aba. A chave privada MUST ser gerada no dispositivo e guardada como item Passkey no cofre escolhido.

#### Scenario: Cadastrar passkey num site
- **WHEN** o usuário clica em "Criar passkey" em https://exemplo.com e confirma no aviso da extensão
- **THEN** o site recebe a credencial pública, e o cofre ganha um item Passkey vinculado a exemplo.com

#### Scenario: Usar outro autenticador
- **WHEN** o usuário escolhe "Usar outro dispositivo" no aviso do omapasswd
- **THEN** a solicitação segue para o fluxo nativo do navegador (chave de segurança ou celular)

### Requirement: Autenticar com passkey
Quando um site pede uma asserção WebAuthn e existe passkey correspondente, a extensão MUST oferecer autenticar com ela, exigir confirmação de presença do usuário e assinar o desafio com a chave do cofre.

#### Scenario: Login com passkey
- **WHEN** o site pede autenticação e o usuário escolhe a passkey salva
- **THEN** o omapasswd assina o desafio, e o site autentica o usuário

#### Scenario: Preenchimento condicional
- **WHEN** o site usa mediação condicional (passkeys no autocompletar do campo de usuário)
- **THEN** as passkeys correspondentes aparecem junto às sugestões de login

#### Scenario: Fallback depois de recusar
- **WHEN** o usuário escolhe "Usar outro dispositivo" depois de ver o aviso da extensão
- **THEN** o fluxo nativo do navegador abre normalmente, sem erro por perda de foco

### Requirement: Verificação do usuário
O provedor MUST sinalizar verificação do usuário (UV) apenas quando o cofre foi destravado com a senha mestra, chave FIDO2 ou autenticação do sistema há menos de 5 minutos. Quando o site exigir UV e o último desbloqueio for mais antigo, o provedor MUST pedir uma nova verificação, pela autenticação do sistema, antes de assinar.

#### Scenario: Site exige verificação
- **WHEN** um site pede `userVerification: required` e o cofre foi destravado há 2 horas
- **THEN** o omapasswd pede uma nova verificação antes de concluir a autenticação

#### Scenario: Verificação com o app na bandeja
- **WHEN** a nova verificação é pedida com o app na bandeja ou fechado
- **THEN** aparece a janela de autenticação do sistema, sem depender da janela principal

### Requirement: Vínculo com a origem
Uma passkey MUST ser usada apenas na origem compatível com seu RP ID, conforme as regras do WebAuthn: o RP ID MUST ser o host da origem ou um sufixo registrável dele, e MUST NOT ser um sufixo público. Em iframes, o provedor MUST respeitar a política de permissões de WebAuthn da página e informar a origem do topo ao site.

#### Scenario: Site falso
- **WHEN** uma página em outro domínio pede uma asserção com o RP ID de exemplo.com
- **THEN** a solicitação é recusada, e nenhuma passkey é oferecida

#### Scenario: RP ID é sufixo público
- **WHEN** uma página em app.exemplo.com.br pede uma credencial com RP ID `com.br`
- **THEN** a solicitação é recusada

#### Scenario: Iframe sem permissão
- **WHEN** um iframe de outra origem pede uma passkey sem a permissão `publickey-credentials-get` concedida pela página
- **THEN** a solicitação é recusada

### Requirement: Passkeys sincronizadas e compartilháveis
Passkeys MUST ser sincronizadas como qualquer outro item e MUST poder ficar em cofres compartilhados.

#### Scenario: Usar em outro computador
- **WHEN** a passkey foi criada no desktop
- **THEN** o notebook pode usá-la depois da sincronização

### Requirement: Algoritmos e contador
O provedor MUST suportar ES256 e Ed25519, retornar atestação "none", sinalizar a credencial como sincronizável (backup eligible e backup state) e manter o contador de assinaturas em zero, de forma consistente para credenciais sincronizadas.

#### Scenario: Site exige ES256
- **WHEN** o site lista apenas ES256 nos algoritmos aceitos
- **THEN** a passkey é criada com uma chave P-256
