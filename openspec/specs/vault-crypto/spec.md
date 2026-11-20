# vault-crypto Specification

## Purpose

Define como os dados do cofre são protegidos em repouso, em trânsito e no compartilhamento, com resistência a adversários quânticos e sem que o servidor jamais tenha acesso ao conteúdo em claro.

## Requirements

### Requirement: Criptografia de ponta a ponta zero-knowledge
Todo conteúdo de item, nome de cofre, anexo e metadado sensível MUST ser cifrado no dispositivo antes de sair dele. O servidor MUST armazenar e transmitir apenas texto cifrado e MUST NOT receber a senha mestra, a Secret Key nem qualquer chave capaz de decifrar dados.

#### Scenario: Servidor comprometido
- **WHEN** um atacante obtém uma cópia completa do banco de dados do servidor
- **THEN** ele encontra apenas texto cifrado, identificadores opacos, tamanhos e datas, sem títulos, URLs, usuários ou senhas em claro

#### Scenario: Inspeção do tráfego de sync
- **WHEN** o tráfego entre cliente e servidor é inspecionado após a terminação TLS
- **THEN** os corpos de itens e cofres aparecem apenas como texto cifrado autenticado

### Requirement: Cifra simétrica autenticada de 256 bits
Itens, anexos e chaves embrulhadas MUST ser cifrados com uma AEAD de chave de 256 bits e nonce aleatório de pelo menos 192 bits. Os dados associados MUST vincular o texto cifrado ao seu cofre, item e versão de formato.

#### Scenario: Texto cifrado adulterado
- **WHEN** qualquer byte de um item cifrado é alterado
- **THEN** a decifragem falha, e o item é reportado como corrompido em vez de exibido

#### Scenario: Item movido para outro cofre pelo servidor
- **WHEN** o servidor tenta apresentar o texto cifrado de um item como pertencente a outro cofre ou a outro item
- **THEN** a verificação dos dados associados falha e o cliente rejeita o item

### Requirement: Derivação da chave de conta em dois segredos
A chave que protege as chaves privadas da conta MUST ser derivada da senha mestra, por uma KDF que exige muita memória, combinada com uma Secret Key aleatória de pelo menos 128 bits gerada no dispositivo. A Secret Key MUST NOT ser enviada ao servidor.

#### Scenario: Senha mestra fraca e banco vazado
- **WHEN** um atacante tem o banco do servidor e tenta adivinhar senhas mestras offline
- **THEN** o ataque é inviável sem a Secret Key, que nunca esteve no servidor

#### Scenario: Parâmetros da KDF
- **WHEN** uma conta é criada
- **THEN** os parâmetros da KDF (memória, iterações, paralelismo) e o salt ficam registrados junto à conta, permitindo endurecê-los no futuro sem perder dados

### Requirement: Chaves de conta híbridas pós-quânticas
Cada conta MUST ter um par de chaves de encapsulamento híbrido (clássico + ML-KEM) e um par de assinatura híbrido (clássico + ML-DSA). Chaves de cofre entregues a uma conta MUST ser encapsuladas para essa chave híbrida, ficando seguras enquanto qualquer um dos componentes permanecer seguro.

#### Scenario: Componente clássico quebrado
- **WHEN** um adversário consegue quebrar o componente de curva elíptica de uma chave de cofre encapsulada e capturada
- **THEN** ele continua sem conseguir recuperar a chave de cofre, porque o componente ML-KEM ainda a protege

### Requirement: Transporte com troca de chaves pós-quântica
Clientes MUST conectar ao servidor apenas por TLS 1.3 com validação de certificado e MUST oferecer troca de chaves híbrida X25519MLKEM768.

#### Scenario: Certificado inválido
- **WHEN** o servidor apresenta um certificado não confiável ou de outro nome
- **THEN** o cliente recusa a conexão e mostra o erro ao usuário, sem oferecer a opção de ignorá-lo

### Requirement: Chave de identidade do servidor
O servidor MUST ter um par de chaves de assinatura híbrido (Ed25519 + ML-DSA), cuja chave pública o cliente fixa no primeiro acesso, como o `known_hosts` do SSH, depois de mostrar a impressão digital e obter confirmação. A impressão digital MUST constar no Emergency Kit. O servidor MUST atestar, assinando com essa chave, os certificados TLS que apresenta, e o cliente MUST aceitar uma conexão só se o certificado dela estiver numa atestação válida e recente da chave fixada.

#### Scenario: Primeiro acesso
- **WHEN** o usuário conecta pela primeira vez e confere a impressão digital mostrada pelo app com a impressa pelo comando de administração do servidor
- **THEN** a chave do servidor fica fixada para aquela conta

#### Scenario: Chave do servidor muda
- **WHEN** o servidor apresenta uma chave de identidade diferente da fixada, sem uma troca assinada pela chave anterior
- **THEN** o cliente recusa a conexão com um alerta de identidade alterada, como o SSH, sem oferecer a opção de ignorar

#### Scenario: Troca legítima da chave
- **WHEN** o administrador gera uma nova chave de identidade, e o servidor publica a troca assinada pela chave anterior
- **THEN** os clientes passam a fixar a nova chave sem intervenção

### Requirement: Certificado TLS autoassinado no homelab
Quando o certificado TLS não for confiável pelo sistema, o cliente MUST aceitar a conexão apenas se o certificado apresentado estiver atestado pela chave de identidade fixada. Sem chave fixada, MUST aceitá-la só no primeiro acesso, com a confirmação da impressão digital.

#### Scenario: Homelab sem domínio público
- **WHEN** o servidor usa um certificado autoassinado atestado pela chave fixada
- **THEN** a conexão é aceita

#### Scenario: Interceptação com outro certificado
- **WHEN** um intermediário apresenta o próprio certificado, autoassinado ou emitido indevidamente por uma CA, e repassa as respostas do servidor real
- **THEN** o certificado dele não está em nenhuma atestação, e o cliente recusa a conexão antes de enviar credenciais

### Requirement: Emergency Kit
Ao criar uma conta, o sistema MUST gerar um Emergency Kit com o endereço do servidor, o e-mail da conta e a Secret Key, oferecido para salvar em PDF ou imprimir, com espaço para anotar a senha mestra à mão.

#### Scenario: Conta criada
- **WHEN** o usuário termina o cadastro
- **THEN** o app exibe o Emergency Kit e só conclui o cadastro depois que o usuário confirma que o guardou

#### Scenario: Consultar a Secret Key depois
- **WHEN** o usuário, com o cofre destravado, pede para ver o Emergency Kit novamente
- **THEN** o app pede a senha mestra de novo e então exibe o kit

### Requirement: Troca de senha mestra
O usuário MUST conseguir trocar a senha mestra. A troca MUST reembrulhar a chave de conta com a nova chave derivada, sem recifrar os itens. Cada um dos outros dispositivos MUST passar a exigir a senha nova a partir da sua primeira sincronização posterior à troca.

#### Scenario: Senha alterada em um dispositivo
- **WHEN** o usuário troca a senha mestra no desktop e o notebook sincroniza depois disso
- **THEN** o notebook trava e passa a aceitar só a senha nova

#### Scenario: Dispositivo offline
- **WHEN** um dispositivo ficou offline desde antes da troca
- **THEN** ele ainda destrava com a senha antiga a partir do cache local até sincronizar, e esse limite está documentado

### Requirement: Chave de conta intermediária
As chaves privadas da conta MUST ser protegidas por uma chave de conta aleatória de 256 bits, e não diretamente pela chave derivada da senha. A chave derivada e cada método de desbloqueio alternativo MUST embrulhar essa chave de conta. Revogar um método MUST gerar uma nova chave de conta e reembrulhá-la só para os métodos restantes.

#### Scenario: Chave FIDO2 removida e blob antigo guardado
- **WHEN** um atacante tem a chave FIDO2 removida, o PIN dela e uma cópia antiga do embrulho feito com ela
- **THEN** ele recupera apenas a chave de conta antiga, que não decifra mais as chaves privadas atuais

### Requirement: Recuperação de conta comprometida
O usuário MUST poder executar o fluxo "conta comprometida", que gera nova Secret Key, nova chave de conta e novos pares de chaves, rotaciona as chaves de todos os cofres que ele gerencia, encerra as sessões de todos os outros dispositivos e emite um novo Emergency Kit.

#### Scenario: Senha e Secret Key vazadas
- **WHEN** o usuário suspeita que a senha e a Secret Key vazaram e executa o fluxo com uma senha nova
- **THEN** a Secret Key antiga deixa de funcionar, os itens passam a usar chaves de cofre novas, e um novo Emergency Kit é exibido

### Requirement: Formatos versionados e piso de parâmetros
Todo envelope cifrado, embrulho de chave e registro assinado MUST levar um identificador de versão e um rótulo de propósito nos dados autenticados. O cliente MUST recusar parâmetros de KDF abaixo de um piso fixo e MUST endurecer os parâmetros de uma conta no próximo desbloqueio quando o padrão aumentar.

#### Scenario: Servidor rebaixa a KDF
- **WHEN** o servidor informa parâmetros de Argon2id abaixo do piso do cliente
- **THEN** o cliente recusa o login e mostra um alerta de segurança

#### Scenario: Embrulho usado para outro propósito
- **WHEN** um embrulho de chave de cofre é apresentado como embrulho de chave privada
- **THEN** a verificação dos dados autenticados falha
