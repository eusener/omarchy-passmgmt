## MODIFIED Requirements

### Requirement: Desbloqueio por chave de segurança FIDO2
No desktop, o usuário MUST poder cadastrar uma ou mais chaves de segurança FIDO2 USB ou NFC com a extensão hmac-secret para destravar o cofre num dispositivo registrado, sem digitar a senha mestra. A verificação do usuário (PIN ou biometria da chave) MUST ser exigida no cadastro e em todo uso. A senha mestra MUST continuar funcionando como alternativa. Passkeys no celular (transporte híbrido) ficam fora da v1. O app Android, nesta etapa, não destrava por chave de segurança: usa a senha mestra ou a biometria do aparelho.

#### Scenario: Destravar com chave de segurança
- **WHEN** o usuário escolhe "Destravar com chave de segurança", toca a chave cadastrada e confirma o PIN dela
- **THEN** o cofre destrava

#### Scenario: Chave sem hmac-secret
- **WHEN** o usuário tenta cadastrar uma chave que não suporta hmac-secret
- **THEN** o cadastro é recusado com a explicação do motivo

#### Scenario: Chave perdida
- **WHEN** o usuário remove uma chave cadastrada pela lista de métodos de desbloqueio
- **THEN** a chave de conta é trocada, e a chave removida deixa de destravar o cofre em todos os dispositivos, mesmo com cópias antigas dos dados

#### Scenario: Senha mestra periodicamente
- **WHEN** 14 dias se passaram desde o último uso da senha mestra no dispositivo
- **THEN** o próximo desbloqueio exige a senha mestra, para que ela não seja esquecida

#### Scenario: Celular com chaves cadastradas na conta
- **WHEN** a conta tem uma chave FIDO2 cadastrada pelo desktop e o usuário abre o app Android travado
- **THEN** o app oferece a senha mestra e, se ativada, a biometria, e a chave cadastrada continua valendo no desktop

### Requirement: Várias contas destravadas ao mesmo tempo
No desktop, o dispositivo MUST permitir entrar em mais de uma conta, inclusive de servidores diferentes. A mesma senha mestra MUST destravar todas as contas em que ela coincide, e as demais ficam travadas até serem destravadas individualmente. O app Android, nesta etapa, mantém uma única conta por aparelho.

#### Scenario: Duas contas no mesmo dispositivo
- **WHEN** o usuário entrou na conta pessoal e na conta de testes
- **THEN** o app mostra os cofres das duas contas, identificados por conta, e permite travar cada uma separadamente

#### Scenario: Segunda conta no celular
- **WHEN** o app Android já tem uma conta e o usuário procura como entrar em outra
- **THEN** o app não oferece uma segunda conta; para trocar, o usuário sai da conta atual
