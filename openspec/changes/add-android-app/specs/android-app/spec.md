## ADDED Requirements

### Requirement: Plataforma e instalação
O app Android MUST rodar em celulares e tablets com Android 14 (API 34) ou mais novo, com o identificador de pacote `app.omapasswd.android`. Cada release do omapasswd MUST publicar o APK assinado com a chave de release do projeto, com o nome `omapasswd-<versão>.apk`, e incluí-lo no `SHA256SUMS` assinado da release. A versão do app MUST ser a mesma do arquivo `VERSION` do repositório.

#### Scenario: Instalar pela release
- **WHEN** o usuário baixa `omapasswd-0.9.0.apk` da release v0.9.0 e confere o hash com o `SHA256SUMS` assinado
- **THEN** o hash confere, e o Android instala o app mostrando a versão 0.9.0

#### Scenario: Atualizar por cima
- **WHEN** o usuário instala o APK de uma release mais nova sobre a anterior
- **THEN** o Android aceita a atualização sem apagar os dados do app, porque as duas versões têm a mesma assinatura

#### Scenario: Android antigo
- **WHEN** o usuário tenta instalar o APK num aparelho com Android 13
- **THEN** o Android recusa a instalação por incompatibilidade de versão

### Requirement: Entrar no aparelho
Na primeira abertura, o app MUST oferecer três formas de entrar: ler o QR de inclusão de dispositivo mostrado por um dispositivo já logado, usar o Emergency Kit (digitando servidor, e-mail e Secret Key, ou lendo o QR do Kit) e criar uma conta nova com um código de convite. Em todas as formas, o último passo MUST ser a senha mestra, e o aparelho MUST ser registrado na conta como dispositivo do tipo celular só depois de a senha ser confirmada. Uma entrada interrompida MUST NOT deixar dados parciais no aparelho.

#### Scenario: Entrar pelo QR do desktop
- **WHEN** o desktop logado mostra o QR de "Adicionar dispositivo" e o celular o lê
- **THEN** o celular recebe servidor e Secret Key pelo canal cifrado do pareamento (autenticado pelo hash que vai no QR), mostra a conta e o servidor para o usuário confirmar e, depois da senha mestra, abre o cofre

#### Scenario: Entrar pelo Emergency Kit
- **WHEN** o usuário lê o QR do Emergency Kit, confirma a impressão digital do servidor e digita a senha mestra correta
- **THEN** o aparelho é registrado, o cofre é baixado e destravado

#### Scenario: Criar conta com convite
- **WHEN** o usuário informa servidor, código de convite válido, e-mail e uma senha mestra nova
- **THEN** a conta é criada, o app mostra a Secret Key e orienta a guardar o Emergency Kit antes de abrir o cofre vazio

#### Scenario: QR de inclusão expirado
- **WHEN** o celular lê um QR de inclusão gerado há mais de 5 minutos
- **THEN** o app informa que o QR expirou e pede um novo

#### Scenario: Senha errada no Emergency Kit
- **WHEN** o usuário lê o QR do Kit e digita a senha mestra errada
- **THEN** o app informa que não conseguiu entrar, sem dizer se o erro foi da senha ou da Secret Key, e nenhum dispositivo é registrado

#### Scenario: Convite inválido
- **WHEN** o código de convite já foi usado ou não existe
- **THEN** o app informa que o convite não é válido e mantém os outros campos preenchidos

#### Scenario: Entrada interrompida
- **WHEN** o app é fechado depois de ler o QR do Kit e antes de concluir a senha mestra
- **THEN** na próxima abertura o app volta às boas-vindas, sem conta parcial no aparelho

#### Scenario: Aparelho na lista de dispositivos
- **WHEN** o celular conclui a entrada
- **THEN** a lista de dispositivos da conta, no desktop, mostra o aparelho como celular

### Requirement: Conferir o servidor antes de confiar
Antes de confiar num servidor ainda desconhecido (Emergency Kit ou convite), o app MUST mostrar a impressão digital da chave do servidor para conferência e só seguir depois da confirmação do usuário. Depois disso, a chave MUST ficar fixada, e uma chave diferente apresentada depois MUST bloquear a conexão com um alerta.

#### Scenario: Impressão digital recusada
- **WHEN** o usuário diz que a impressão digital mostrada não confere com a do Emergency Kit
- **THEN** o app não envia nenhuma credencial ao servidor e volta para a escolha da forma de entrar

#### Scenario: Chave do servidor trocada
- **WHEN** o servidor já fixado passa a apresentar outra chave
- **THEN** o app não sincroniza e mostra o alerta de chave trocada, continuando a funcionar offline

### Requirement: Aparelho com bloqueio de tela
O app MUST exigir que o aparelho tenha bloqueio de tela (PIN, padrão ou senha) para entrar numa conta, porque a Secret Key guardada fica protegida por ele. Se o bloqueio de tela for removido ou a proteção da Secret Key ficar ilegível, o app MUST explicar o motivo e pedir uma nova entrada (QR do desktop ou Emergency Kit), aproveitando a cópia local cifrada do cofre.

#### Scenario: Aparelho sem bloqueio de tela
- **WHEN** o usuário tenta entrar num aparelho sem PIN, padrão nem senha
- **THEN** o app explica que o bloqueio de tela é necessário e oferece abrir as configurações do Android

#### Scenario: Bloqueio de tela removido
- **WHEN** o usuário remove o bloqueio de tela do aparelho e abre o omapasswd
- **THEN** o app informa que a Secret Key guardada deixou de ser legível e pede o QR do desktop ou o Emergency Kit; se a nova entrada for na mesma conta, os itens já guardados são reaproveitados, e se for em outra conta, a cópia antiga é apagada antes

### Requirement: Uma conta por aparelho
Nesta versão, o app MUST manter uma única conta por aparelho. Sair da conta MUST apagar do aparelho a Secret Key, a cópia local do cofre, as chaves de biometria e os anexos baixados, depois de confirmação explícita.

#### Scenario: Sair da conta
- **WHEN** o usuário escolhe "Sair da conta neste celular" e confirma
- **THEN** o app volta à tela de boas-vindas, e nenhum dado da conta permanece no aparelho

#### Scenario: Alterações ainda não enviadas
- **WHEN** o usuário pede para sair com alterações na fila que ainda não foram enviadas
- **THEN** o app avisa quantas alterações seriam perdidas e só sai se o usuário confirmar de novo

### Requirement: Destravar com a senha mestra
Num aparelho já registrado, o cofre MUST destravar só com a senha mestra, inclusive sem rede. Depois de três senhas erradas seguidas, a próxima tentativa MUST esperar 1 segundo, e cada nova falha dobra a espera (2, 4, 8, 16), até no máximo 30 segundos, como no desktop. A contagem MUST sobreviver ao app ser fechado e só zerar com um desbloqueio bem-sucedido.

#### Scenario: Destravar sem rede
- **WHEN** o aparelho está em modo avião e o usuário digita a senha mestra correta
- **THEN** o cofre destrava a partir da cópia local cifrada e mostra o estado "offline"

#### Scenario: Senha errada
- **WHEN** o usuário erra a senha três vezes seguidas
- **THEN** a quarta tentativa só é aceita 1 segundo depois, e a mensagem não revela nada sobre a senha

#### Scenario: Fechar o app para zerar o atraso
- **WHEN** o usuário erra a senha cinco vezes, fecha o app e o abre de novo
- **THEN** a próxima tentativa continua sujeita ao atraso acumulado

### Requirement: Destravar com digital ou rosto
O usuário MUST poder ativar o desbloqueio por biometria forte do Android (digital ou rosto de classe forte). A chave que ele libera MUST ficar no Android Keystore, só utilizável depois da autenticação biométrica, e MUST deixar de funcionar quando uma biometria nova for cadastrada no aparelho. O desbloqueio por biometria MUST NOT funcionar no primeiro desbloqueio depois de reiniciar o aparelho, nem quando a senha mestra não é usada há 14 dias; nesses casos o app MUST pedir a senha mestra. Desativar a biometria e sair da conta MUST apagar o que a biometria guardava. Quando o sync revela que a chave de conta mudou (troca de senha ou de métodos de desbloqueio em outro dispositivo), o app MUST travar, apagar o que a biometria guardava e pedir a senha mestra.

#### Scenario: Destravar com a digital
- **WHEN** o cofre travou ao apagar a tela e o usuário toca o sensor com a digital cadastrada
- **THEN** o cofre destrava sem a senha mestra

#### Scenario: Digital nova no aparelho
- **WHEN** alguém cadastra uma digital nova nas configurações do Android
- **THEN** o próximo desbloqueio pede a senha mestra, e a biometria precisa ser reativada no app

#### Scenario: Depois de reiniciar
- **WHEN** o aparelho foi reiniciado
- **THEN** o primeiro desbloqueio pede a senha mestra

#### Scenario: Senha trocada no desktop
- **WHEN** o usuário troca a senha mestra no desktop e depois destrava o celular com a digital
- **THEN** no primeiro sync o app descobre a troca, trava, apaga o que a biometria guardava e pede a senha mestra nova; a biometria precisa ser reativada

#### Scenario: Aparelho sem biometria forte
- **WHEN** o aparelho só tem biometria de classe fraca ou nenhuma
- **THEN** a opção de destravar com digital ou rosto aparece desativada, com o motivo

### Requirement: Bloqueio automático no celular
O cofre MUST travar ao apagar a tela, ao sair do app (ir para outro app ou para a tela inicial), após o tempo de inatividade configurado (padrão de 10 minutos) e pelo botão "Travar". Os dois primeiros gatilhos MUST poder ser desligados em Ajustes. Ao travar, o app MUST apagar da memória as chaves e os dados decifrados que exibia, e os anexos decifrados temporariamente.

#### Scenario: Tela apagada
- **WHEN** o cofre está destravado e o usuário aperta o botão de energia
- **THEN** o cofre trava, e ao acender a tela o app mostra "Cofre travado"

#### Scenario: Ir para outro app
- **WHEN** o usuário copia uma senha e muda para o navegador
- **THEN** o cofre trava, e a senha copiada continua na área de transferência até ser limpa

#### Scenario: Gatilho desligado
- **WHEN** "Ao sair do app" está desligado e o usuário volta ao omapasswd 2 minutos depois de mudar de app
- **THEN** o cofre continua destravado

#### Scenario: Escolher arquivo para anexar
- **WHEN** o usuário abre o seletor de arquivos do sistema para anexar um arquivo
- **THEN** o cofre não trava por ter saído momentaneamente do app

### Requirement: Privacidade da tela
Enquanto houver dados do cofre na tela, o app MUST impedir capturas e gravações de tela e MUST esconder o conteúdo na lista de apps recentes.

#### Scenario: Apps recentes
- **WHEN** o usuário abre a lista de apps recentes com o cofre destravado
- **THEN** a miniatura do omapasswd não mostra nenhum dado do cofre

#### Scenario: Captura de tela
- **WHEN** o usuário tenta capturar a tela do item
- **THEN** o Android informa que o app não permite capturas

### Requirement: Cofre offline no celular
O app MUST guardar uma cópia local cifrada dos cofres e uma fila de alterações feitas sem rede, com as mesmas regras de merge, integridade e verificação de assinaturas do desktop.

#### Scenario: Mesmo item editado nos dois lados
- **WHEN** o usuário muda a senha de um login no celular offline e o usuário do desktop muda as notas do mesmo login
- **THEN** depois do sync o login tem a senha nova e as notas novas, e uma versão perdedora de um campo em conflito fica no histórico

#### Scenario: Editar sem rede
- **WHEN** o usuário edita um login em modo avião e depois religa a rede com o app aberto
- **THEN** a alteração é enviada, o estado passa a "Sincronizado" e o desktop vê a alteração no próximo sync

### Requirement: Sincronização com o app aberto
Com o app aberto e destravado, o app MUST sincronizar ao destravar, receber os avisos de mudança do servidor e consultar o servidor pelo menos a cada 5 minutos quando os avisos não estiverem disponíveis. Com o app em segundo plano ou fechado, MUST NOT sincronizar.

#### Scenario: Mudança feita no desktop
- **WHEN** o app está aberto e destravado e o usuário altera um item no desktop
- **THEN** a alteração aparece no celular em até 10 segundos, sem ação do usuário, quando os avisos do servidor estão disponíveis

#### Scenario: App em segundo plano
- **WHEN** o app está em segundo plano e o desktop altera um item
- **THEN** o celular não acessa o servidor até o app voltar e ser destravado, quando sincroniza na hora

#### Scenario: Celular revogado
- **WHEN** o desktop revoga o celular e o app sincroniza
- **THEN** o app para de sincronizar, mostra que o aparelho foi revogado e oferece sair da conta, sem enviar a fila de alterações

### Requirement: Estado da sincronização no celular
A tela do cofre MUST mostrar o estado da sincronização (sincronizado, sincronizando, offline, erro com motivo) e a hora do último sync bem-sucedido, e Ajustes MUST oferecer "Sincronizar agora".

#### Scenario: Servidor fora do ar
- **WHEN** o servidor não responde
- **THEN** o app mostra "offline" com a hora do último sync, e as alterações continuam na fila

#### Scenario: Cliente desatualizado
- **WHEN** o servidor exige uma versão de cliente maior que a do app
- **THEN** o app continua destravando e mostrando os itens, mostra "atualize o omapasswd para sincronizar" e não envia alterações

### Requirement: Integridade no celular
Em Ajustes, o app MUST mostrar, para cada cofre, o código curto da cabeça do log (o mesmo que o desktop mostra em "Integridade") e há quanto tempo o cofre não é comparado com outro dispositivo, alertando depois de 30 dias. O pareamento por QR MUST registrar a comparação de cabeças entre os dois aparelhos. Um fork detectado MUST parar a sincronização do cofre e mostrar o alerta com a prova.

#### Scenario: Conferir com o desktop
- **WHEN** o usuário abre "Integridade" do cofre Pessoal no celular e no desktop sincronizados
- **THEN** os dois mostram o mesmo código curto

#### Scenario: Muito tempo sem comparar
- **WHEN** o cofre Família não é comparado há 30 dias
- **THEN** o app sugere a conferência pelo código curto

### Requirement: Cofre, busca e filtros
A tela principal MUST listar os itens do cofre escolhido, com troca de cofre num menu que indica quais cofres são compartilhados, busca por texto, filtros por tipo de item e cópia rápida do segredo principal de cada item. O botão "Novo item" MUST oferecer Login, Cartão, Nota segura, Identidade, Código 2FA, Rede Wi-Fi, Chave SSH e Senha. "Código 2FA" MUST abrir a leitura de QR de 2FA, e "Senha" MUST abrir o Gerador, de onde "Salvar como login" cria um login com a senha gerada. A navegação inferior MUST ter as abas Cofre, Gerador, Segurança e Ajustes.

#### Scenario: Buscar
- **WHEN** o usuário digita "banco" na busca do cofre Pessoal
- **THEN** a lista mostra só os itens que correspondem a "banco"

#### Scenario: Trocar de cofre
- **WHEN** o usuário escolhe "Família" no menu de cofres
- **THEN** a lista mostra os itens do cofre Família, e os filtros e a busca voltam ao estado inicial

#### Scenario: Copiar da lista
- **WHEN** o usuário toca o botão de copiar no login "Banco Exemplo"
- **THEN** a senha é copiada, e o app avisa o que foi copiado e quando a área de transferência será limpa

### Requirement: Área de transferência no celular
Ao copiar um segredo, o app MUST marcar o conteúdo como sensível, para que o Android não o mostre na prévia nem em históricos. Passado o tempo configurado (padrão de 90 segundos), o app MUST limpar a área de transferência se ela ainda tiver o que ele copiou: no próprio tempo, enquanto o sistema deixar; e, se não tiver conseguido, na próxima vez que o app voltar ao primeiro plano. Se o Android não permitir limpar em segundo plano, o aviso de cópia MUST dizer que o conteúdo pode continuar disponível até o app voltar ou até o Android limpar sozinho.

#### Scenario: Prévia do Android
- **WHEN** o usuário copia uma senha
- **THEN** a prévia de "copiado" do Android mostra o conteúdo oculto

#### Scenario: Limpeza com o app aberto
- **WHEN** o usuário copia uma senha e continua no omapasswd
- **THEN** a área de transferência é limpa ao fim do tempo configurado

#### Scenario: Limpeza depois de voltar
- **WHEN** o usuário copia uma senha, muda de app, o tempo passa sem a limpeza ter sido possível e ele volta ao omapasswd
- **THEN** o app limpa a área de transferência ao voltar, se ela ainda tiver a senha copiada

#### Scenario: Usuário copiou outra coisa
- **WHEN** o usuário copia uma senha e, antes do fim do tempo, copia um texto qualquer
- **THEN** o texto copiado depois não é apagado

### Requirement: Detalhe do item
O detalhe do item MUST mostrar os campos do tipo, com os segredos mascarados até serem revelados, copiar cada campo, o código 2FA atual com a contagem regressiva até o próximo e os avisos do Watchtower que se aplicam ao item. Itens Wi-Fi MUST mostrar rede, segurança e senha; itens de chave SSH, a chave pública, a impressão digital e copiar a chave pública.

#### Scenario: Revelar e copiar a senha
- **WHEN** o usuário toca "mostrar" na senha de um login e depois "copiar"
- **THEN** a senha aparece em fonte monoespaçada e é copiada

#### Scenario: Código 2FA
- **WHEN** o login tem um segredo TOTP de 30 segundos
- **THEN** o detalhe mostra o código atual e a contagem, e troca o código ao fim do período

#### Scenario: Relógio do aparelho errado
- **WHEN** o relógio do aparelho difere em mais de 30 segundos da hora do servidor de sync
- **THEN** o detalhe avisa que os códigos 2FA podem estar errados por causa do relógio

#### Scenario: Senha reutilizada
- **WHEN** a senha do login é usada em outro item
- **THEN** o detalhe mostra o aviso de senha reutilizada com acesso ao Watchtower

### Requirement: Criar, editar e apagar itens
O usuário MUST poder criar e editar itens dos tipos Login, Cartão, Nota segura, Identidade, Rede Wi-Fi e Chave SSH, escolhendo o cofre, com gerador de senha e medidor de força nos campos de senha. Chaves SSH MUST poder ser geradas (Ed25519) ou importadas. Num cofre em que o usuário tem só leitura, as ações de criar, editar e apagar MUST ficar indisponíveis.

#### Scenario: Novo login com senha gerada
- **WHEN** o usuário cria um login, toca "Gerar senha" e salva
- **THEN** o item aparece no cofre escolhido com a senha gerada

#### Scenario: Cofre somente leitura
- **WHEN** o usuário abre um item do cofre Trabalho, em que tem só leitura
- **THEN** o botão de editar não aparece, e o item continua podendo ser copiado

### Requirement: Apagar e Lixeira no celular
Apagar um item MUST movê-lo para a Lixeira, com a opção de desfazer logo em seguida. A Lixeira, em Ajustes, MUST listar os itens apagados há até 30 dias e permitir restaurá-los ao cofre original.

#### Scenario: Desfazer exclusão
- **WHEN** o usuário apaga um item e toca "Desfazer" no aviso
- **THEN** o item volta ao cofre como estava

#### Scenario: Restaurar da Lixeira
- **WHEN** o usuário restaura pela Lixeira um item apagado há 10 dias
- **THEN** o item volta ao cofre original

### Requirement: Anexos no celular
O usuário MUST poder anexar arquivos de até 50 MB a um item pelo seletor de arquivos do Android, abrir um anexo num app do aparelho e salvá-lo numa pasta escolhida. Para abrir, o app MUST decifrar o anexo numa área privada dele e só compartilhá-lo com o app escolhido, apagando a cópia decifrada ao travar.

#### Scenario: Anexar um PDF
- **WHEN** o usuário anexa um PDF de 3 MB a uma identidade e salva
- **THEN** o anexo aparece no item e fica disponível no desktop depois do sync

#### Scenario: Arquivo grande demais
- **WHEN** o usuário escolhe um arquivo de 80 MB
- **THEN** o app recusa o anexo e informa o limite de 50 MB

#### Scenario: Anexar sem rede
- **WHEN** o usuário anexa um arquivo em modo avião
- **THEN** o anexo fica guardado cifrado no aparelho e é enviado quando a rede volta com o app aberto

#### Scenario: Pouco espaço no aparelho
- **WHEN** não há espaço para decifrar o anexo que o usuário quer abrir
- **THEN** o app informa a falta de espaço e não deixa arquivo parcial

#### Scenario: Cópia decifrada ao travar
- **WHEN** o usuário abre um anexo num leitor de PDF e o cofre trava
- **THEN** a cópia decifrada é apagada do armazenamento do app

### Requirement: Ler QR de 2FA
O app MUST ler pela câmera o QR `otpauth://` mostrado por um site e também aceitar a chave digitada. Depois da leitura, MUST mostrar o emissor, a conta e o código atual, sugerir o login cujo site corresponde ao emissor e permitir guardar o código nele ou num item novo. Sem permissão de câmera, MUST oferecer digitar a chave.

#### Scenario: Guardar no login existente
- **WHEN** o usuário lê o QR da Loja Online e escolhe o login "Loja Online" sugerido
- **THEN** o login passa a mostrar o código 2FA

#### Scenario: QR que não é de 2FA
- **WHEN** a câmera lê um QR que não é `otpauth://`
- **THEN** o app informa que o QR não é de verificação em duas etapas e continua procurando

#### Scenario: Câmera negada
- **WHEN** o usuário nega a permissão de câmera
- **THEN** o app mostra o campo para digitar a chave e como liberar a câmera

### Requirement: Gerador no celular
A aba Gerador MUST gerar senhas aleatórias (tamanho e conjuntos de caracteres ajustáveis) e frases-senha (número de palavras e separador ajustáveis), com as mesmas regras do gerador do desktop, mostrar a força estimada e copiar o resultado.

#### Scenario: Frase-senha
- **WHEN** o usuário escolhe "Frase" com 5 palavras e toca "Gerar outra"
- **THEN** uma frase nova de 5 palavras aparece com a força estimada

### Requirement: Watchtower no celular
A aba Segurança MUST mostrar as categorias Vazadas, Reutilizadas, Fracas e Sem 2FA com a contagem de itens, filtrar a lista pela categoria e levar à ação de correção. A verificação de vazamentos MUST usar a mesma consulta anônima por prefixo do desktop, MUST rodar ao salvar uma senha e ao abrir o app quando a última verificação completa tiver mais de 7 dias, e MUST respeitar a opção de desativá-la e o "ignorar" de cada item.

#### Scenario: Ver as reutilizadas
- **WHEN** o usuário toca o cartão "Reutilizadas"
- **THEN** a lista mostra só os itens com senha repetida, cada um com o botão de trocar a senha

#### Scenario: Senha vazada ao salvar
- **WHEN** o usuário salva um login com uma senha que aparece em vazamentos conhecidos
- **THEN** o app avisa logo depois de salvar, e o item entra em "Vazadas"

### Requirement: Compartilhar cofre no celular
A partir do menu de cofres, o app MUST abrir o compartilhamento do cofre escolhido. Quem gerencia o cofre MUST poder convidar uma conta do mesmo servidor pelo e-mail, com permissão de leitura, leitura e escrita ou gerenciar, conferindo antes a impressão digital da chave do convidado, e MUST poder mudar permissões e remover membros. Quem não gerencia MUST ver os membros e o aviso de que só quem gerencia pode convidar. O app MUST mostrar os convites recebidos e permitir aceitá-los.

#### Scenario: Convidar para o Família
- **WHEN** quem gerencia o Família convida joao@exemplo.com com "Editar" e confirma a impressão digital
- **THEN** o membro aparece como "convite enviado" e passa a ver o cofre depois de aceitar

#### Scenario: Cofre em que só lê
- **WHEN** o usuário abre o compartilhamento do Trabalho, em que tem só leitura
- **THEN** o app mostra os membros e o aviso, sem o formulário de convite nem os botões de mudar permissão

#### Scenario: Cofre pessoal
- **WHEN** o usuário abre o compartilhamento do Pessoal, em que é o único membro
- **THEN** o app explica que, ao convidar alguém, o cofre passa a ser compartilhado

#### Scenario: Chave do convidado mudou
- **WHEN** a chave pública de uma conta já conferida é diferente da registrada
- **THEN** o app interrompe o convite e alerta sobre a mudança

### Requirement: Ajustes no celular
A aba Ajustes MUST mostrar a conta e o servidor com "Sincronizar agora"; as regras de travar (ao apagar a tela, ao sair do app, tempo de inatividade) e a biometria; o tempo de limpeza da área de transferência; a verificação de vazamentos; a lista de dispositivos da conta, permitindo revogar outro dispositivo; o Emergency Kit, que mostra a Secret Key e o QR do Kit só depois da senha mestra; a Lixeira; a Integridade; o idioma; e "Sair da conta neste celular".

#### Scenario: Ver o Emergency Kit
- **WHEN** o usuário abre "Emergency Kit" e digita a senha mestra correta
- **THEN** o app mostra servidor, e-mail, Secret Key e o QR do Kit, sem nunca mostrar a senha

#### Scenario: Revogar um dispositivo
- **WHEN** o usuário revoga o notebook perdido na lista de dispositivos
- **THEN** o notebook deixa de sincronizar, e a lista o mostra como revogado

### Requirement: Layout de tablet
Em telas largas (tablets e celulares dobráveis abertos), o app MUST usar uma barra de navegação lateral no lugar da inferior e mostrar a lista e o detalhe do item lado a lado. Ao estreitar a janela, MUST voltar ao layout de uma coluna sem perder o item aberto.

#### Scenario: Escolher item no tablet
- **WHEN** o usuário toca um item na lista no tablet
- **THEN** o detalhe aparece no painel ao lado, e a lista continua visível com o item destacado

#### Scenario: Girar o aparelho
- **WHEN** o usuário gira o tablet para retrato com um item aberto
- **THEN** o app passa para uma coluna e continua mostrando o mesmo item

### Requirement: Idiomas, temas e acessibilidade
O app MUST estar em português do Brasil e inglês, seguindo o idioma do sistema e permitindo escolher o idioma só do app. MUST usar as cores dinâmicas do Material You quando o aparelho oferecer e seguir o tema claro ou escuro do sistema. Todo controle MUST ter alvo de toque de pelo menos 48 dp e rótulo para leitores de tela, e o app MUST continuar utilizável com o tamanho de fonte do sistema em 200%.

#### Scenario: Idioma do app
- **WHEN** o sistema está em português e o usuário escolhe inglês só para o omapasswd
- **THEN** o app passa a mostrar todas as telas em inglês

#### Scenario: Tema escuro
- **WHEN** o sistema está no tema escuro
- **THEN** o app usa o tema escuro em todas as telas

#### Scenario: Leitor de tela
- **WHEN** o TalkBack está ativo e o usuário foca o botão de copiar de um item
- **THEN** o TalkBack lê "Copiar senha de Banco Exemplo"
