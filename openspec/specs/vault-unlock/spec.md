# vault-unlock Specification

## Purpose

Controla como o cofre é destravado e travado no dispositivo, e como uma única sessão destravada atende o app desktop, o CLI, a extensão do navegador e o agente SSH.

## Requirements

### Requirement: Primeiro acesso em um dispositivo
Um dispositivo novo MUST exigir o endereço do servidor, o e-mail, a senha mestra e a Secret Key, digitada ou lida pelo QR code do Emergency Kit. Depois disso, a Secret Key MUST ficar guardada no dispositivo, protegida, e não ser pedida de novo.

#### Scenario: Login em dispositivo novo
- **WHEN** o usuário informa servidor, e-mail, senha mestra e Secret Key corretos
- **THEN** o dispositivo é registrado na conta, o cofre é baixado e destravado

#### Scenario: Secret Key incorreta
- **WHEN** a Secret Key não corresponde à conta
- **THEN** o login falha com uma mensagem que não revela qual dos dois segredos estava errado

### Requirement: Desbloqueio por senha mestra
Num dispositivo já registrado, o cofre MUST destravar só com a senha mestra, inclusive sem conexão com o servidor.

#### Scenario: Desbloqueio offline
- **WHEN** o dispositivo está sem rede e o usuário digita a senha mestra correta
- **THEN** o cofre destrava a partir da cópia local cifrada

#### Scenario: Tentativas erradas repetidas
- **WHEN** a senha é digitada errada várias vezes seguidas
- **THEN** cada nova tentativa sofre um atraso crescente, e nenhuma informação sobre a senha é revelada

### Requirement: Desbloqueio por chave de segurança FIDO2
O usuário MUST poder cadastrar uma ou mais chaves de segurança FIDO2 USB ou NFC com a extensão hmac-secret para destravar o cofre num dispositivo registrado, sem digitar a senha mestra. A verificação do usuário (PIN ou biometria da chave) MUST ser exigida no cadastro e em todo uso. A senha mestra MUST continuar funcionando como alternativa. Passkeys no celular (transporte híbrido) ficam fora da v1.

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

### Requirement: Bloqueio automático
O cofre MUST travar após um tempo de inatividade configurável (padrão de 10 minutos), ao bloquear a tela, ao suspender o sistema e sob comando explícito. O bloqueio de tela do Omarchy MUST ser detectado mesmo sem emitir o sinal de bloqueio do logind. Ao travar, todas as chaves MUST ser apagadas da memória.

#### Scenario: Tela bloqueada no Omarchy
- **WHEN** o usuário bloqueia a tela pelo Omarchy (atalho ou `omarchy system lock`)
- **THEN** o cofre trava imediatamente, e o app, o CLI, a extensão e o agente SSH passam a exigir desbloqueio

#### Scenario: Suspensão
- **WHEN** o sistema suspende ou hiberna
- **THEN** o cofre trava antes da suspensão

#### Scenario: Integração com o bloqueio indisponível
- **WHEN** o omapasswd não consegue confirmar que será avisado do bloqueio de tela
- **THEN** o app mostra nas configurações que "travar com a tela" está inativo e como ativá-lo

#### Scenario: Travar manualmente
- **WHEN** o usuário aciona "Travar" no app, no menu da extensão ou com `omapasswd lock`
- **THEN** o cofre trava em todos os clientes locais

### Requirement: Sessão local compartilhada
Uma única sessão destravada por usuário do sistema MUST atender o app desktop, o CLI, a extensão do navegador e o agente SSH. Só processos do mesmo usuário do sistema MUST conseguir acessar essa sessão.

#### Scenario: Destravar uma vez
- **WHEN** o usuário destrava no app desktop
- **THEN** o CLI e a extensão do navegador funcionam sem pedir a senha novamente

#### Scenario: Outro usuário do sistema
- **WHEN** um processo de outro usuário Unix tenta se conectar à sessão
- **THEN** a conexão é recusada

### Requirement: Desbloqueio rápido pelo sistema
O usuário MUST poder ativar o desbloqueio rápido, que destrava pela autenticação do sistema (senha do usuário ou digital, via polkit) por até 12 horas desde o último desbloqueio completo. Esse método MUST NOT funcionar depois de reiniciar o daemon ou o sistema.

#### Scenario: Destravar com a digital
- **WHEN** o cofre travou por inatividade e o usuário confirma a autenticação do sistema com a digital
- **THEN** o cofre destrava sem a senha mestra

#### Scenario: Depois de reiniciar
- **WHEN** o computador foi reiniciado
- **THEN** o primeiro desbloqueio exige a senha mestra ou a chave FIDO2

### Requirement: Proteção da memória
Enquanto destravado, o processo que guarda as chaves MUST impedir que sua memória seja gravada em core dumps ou lida por outros processos do mesmo usuário via ptrace ou `/proc`. Ao travar, os clientes gráficos MUST descartar os dados decifrados que exibiam.

#### Scenario: Crash com o cofre destravado
- **WHEN** o processo do cofre recebe um sinal fatal com o cofre destravado
- **THEN** nenhum core dump contendo a memória dele é gravado

#### Scenario: Leitura da memória por outro processo
- **WHEN** outro processo do mesmo usuário tenta ler a memória do processo do cofre
- **THEN** a leitura é negada pelo sistema

### Requirement: Várias contas destravadas ao mesmo tempo
O dispositivo MUST permitir entrar em mais de uma conta, inclusive de servidores diferentes. A mesma senha mestra MUST destravar todas as contas em que ela coincide, e as demais ficam travadas até serem destravadas individualmente.

#### Scenario: Duas contas no mesmo dispositivo
- **WHEN** o usuário entrou na conta pessoal e na conta de testes
- **THEN** o app mostra os cofres das duas contas, identificados por conta, e permite travar cada uma separadamente
