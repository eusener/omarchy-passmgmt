## MODIFIED Requirements

### Requirement: Detecção de bifurcação entre dispositivos
Dispositivos da mesma conta MUST comparar as cabeças assinadas fora do servidor: no pareamento por QR, por um código curto exibido em "Integridade" e, entre dispositivos desktop, automaticamente quando estiverem na mesma rede local. O app Android compara pelo QR do pareamento e pelo código curto; ele não participa da comparação automática pela rede local nesta etapa. Duas cabeças assinadas incompatíveis MUST ser tratadas como prova de bifurcação (fork): o cofre para de sincronizar, e o usuário é alertado com a prova.

#### Scenario: Fork detectado na rede local
- **WHEN** o desktop e o notebook estão na mesma rede, e o servidor assinou, para o mesmo cofre, cabeças que não se estendem uma à outra
- **THEN** os dois dispositivos param de sincronizar aquele cofre e mostram o alerta de fork, com as duas cabeças assinadas como prova

#### Scenario: Visões consistentes
- **WHEN** os dispositivos comparam as cabeças e uma é prefixo da outra
- **THEN** a comparação é registrada como bem-sucedida, com data, em "Integridade"

#### Scenario: Conferir manualmente
- **WHEN** o usuário abre "Integridade" de um cofre em dois dispositivos sincronizados
- **THEN** os dois mostram o mesmo código curto da cabeça do log

#### Scenario: Celular na mesma rede que o desktop
- **WHEN** o celular e o desktop da mesma conta estão na mesma rede local
- **THEN** o celular não anuncia nem aceita a comparação pela rede local, e a Integridade dele continua oferecendo o código curto
