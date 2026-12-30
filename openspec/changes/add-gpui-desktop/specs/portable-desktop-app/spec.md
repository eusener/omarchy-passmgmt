# Spec Delta

## Purpose

Define o app desktop portável do omapasswd: telas do cofre com aparência própria, iguais em qualquer sistema, que convivem com o app atual e usam o mesmo serviço local. O app atual e os requisitos citados de `desktop-app` estão em `openspec/specs/desktop-app/spec.md`.

## ADDED Requirements

### Requirement: Convivência com o app atual
O app portável MUST ser instalado, aberto e removido sem alterar o app atual, com nome e identificador de janela próprios. Os dois MUST usar o mesmo serviço local e o mesmo cofre, inclusive abertos ao mesmo tempo.

#### Scenario: Instalar o app portável
- **WHEN** o usuário instala o pacote do app portável numa máquina com o app atual
- **THEN** o lançador mostra "omapasswd" e "omapasswd (novo)", e o app atual abre como antes

#### Scenario: Mudança feita no outro app
- **WHEN** os dois apps estão abertos e o usuário salva um item no atual
- **THEN** a lista do app portável mostra a mudança em até 2 segundos, sem reabrir

#### Scenario: Remover o app portável
- **WHEN** o usuário remove o pacote do app portável
- **THEN** o app atual, o serviço local, o cofre e as configurações continuam funcionando

### Requirement: Uma janela principal do app portável
O app portável MUST manter no máximo uma janela principal por sessão. Fechar a janela MUST encerrar o app portável, exceto quando ele tem o ícone na bandeja: nesse caso, MUST só escondê-la. Fechar MUST NOT travar o cofre nem parar o serviço local.

#### Scenario: Abrir de novo pelo lançador
- **WHEN** o app portável está aberto e o usuário o abre pelo lançador
- **THEN** a janela existente recebe o foco, e nenhuma outra aparece

#### Scenario: Fechar sem ícone na bandeja
- **WHEN** o usuário fecha a janela com o cofre destravado, e o app portável não tem ícone na bandeja
- **THEN** o processo do app portável encerra, e a extensão e o agente SSH seguem funcionando

#### Scenario: Fechar com ícone na bandeja
- **WHEN** o usuário fecha a janela com uma edição em andamento e depois clica no ícone
- **THEN** a janela volta no mesmo estado, com a edição

### Requirement: Modo claro e escuro
O app portável MUST oferecer os temas Sistema, Claro e Escuro, com Sistema como padrão, e MUST aplicar a mudança em até 1 segundo na janela e nos painéis abertos. O texto comum MUST ter contraste mínimo de 4,5:1 nos dois modos.

#### Scenario: Seguir o sistema
- **WHEN** o tema é Sistema e o computador passa do modo claro para o escuro
- **THEN** o app passa para o escuro sem reiniciar

#### Scenario: Escolha lembrada
- **WHEN** o usuário escolhe Escuro e abre o app outra vez
- **THEN** a janela e os painéis do app portável abrem em escuro, mesmo com o sistema em claro

#### Scenario: Painel aberto durante a troca
- **WHEN** o usuário muda o tema na janela com um painel de pedido aberto
- **THEN** o painel muda também, sem fechar

#### Scenario: Sem preferência legível
- **WHEN** o tema é Sistema e o computador não informa o modo, ou a preferência gravada está corrompida
- **THEN** o app abre normalmente, tratando a preferência como Sistema e usando o claro se o modo não é conhecido

### Requirement: Aparência igual em qualquer sistema
O app portável MUST usar superfícies opacas, paleta neutra própria e a fonte JetBrains Mono embutida, sem depender do tema do desktop nem de fontes instaladas. Painéis e diálogos MUST ter cantos de 20 px, cartões de 14 px, e botões e campos de 10 px. Os cantos da janela principal MUST ficar a cargo do sistema.

#### Scenario: Fonte ausente no sistema
- **WHEN** a máquina não tem a JetBrains Mono instalada
- **THEN** o app mostra todo o texto nela

#### Scenario: Arredondamento diferente no Hyprland
- **WHEN** o Hyprland arredonda as janelas com 6 px
- **THEN** a janela principal tem cantos de 6 px, e o painel de pedidos, de 20 px

### Requirement: Idioma do app portável
Todo texto visível MUST estar disponível em português do Brasil e inglês. No Omarchy, o app MUST seguir o idioma escolhido nele, ao vivo; fora dele, MUST usar o idioma da sessão. Um idioma sem tradução, ou ilegível, MUST resultar em inglês.

#### Scenario: Trocar o idioma no Omarchy
- **WHEN** o usuário troca o idioma do Omarchy para inglês com o app aberto
- **THEN** os textos passam para inglês sem reiniciar

#### Scenario: Outra distro em português
- **WHEN** o app abre fora do Omarchy com `LANG=pt_BR.UTF-8`
- **THEN** a interface aparece em português

#### Scenario: Idioma sem tradução
- **WHEN** o idioma do Omarchy é o japonês
- **THEN** a interface aparece em inglês

### Requirement: Desbloqueio na janela
Com o cofre travado, a janela MUST mostrar só a tela de desbloqueio, com a senha mestra em foco e, quando disponíveis, o desbloqueio rápido e a chave de segurança. Travar por qualquer meio MUST tirar os dados do cofre da tela em até 1 segundo.

#### Scenario: Senha errada
- **WHEN** o usuário envia uma senha mestra errada
- **THEN** o erro aparece junto do campo, e ele pode tentar de novo

#### Scenario: Cofre travado por inatividade
- **WHEN** o serviço local trava o cofre com um item aberto ou em edição
- **THEN** a janela volta à tela de desbloqueio, e a edição não salva é descartada

#### Scenario: Serviço local perdido
- **WHEN** a conexão com o serviço local cai com um item aberto
- **THEN** o conteúdo do cofre sai da tela, e uma edição não salva é descartada, como ao travar

#### Scenario: Métodos indisponíveis
- **WHEN** não há chave de segurança cadastrada nem desbloqueio rápido disponível
- **THEN** a tela mostra só a senha mestra

### Requirement: Cofre em três colunas
A janela MUST ter uma barra lateral (Todos os itens, Favoritos, cofres, categorias, Watchtower e ferramentas, com contagens onde houver), a lista de itens com busca e o detalhe do item. A busca MUST valer dentro do filtro escolhido.

#### Scenario: Busca dentro de uma categoria
- **WHEN** o filtro é "Logins" e o usuário digita "banco"
- **THEN** a lista mostra só os logins que correspondem

#### Scenario: Categoria vazia
- **WHEN** o usuário escolhe uma categoria sem itens
- **THEN** a categoria mostra a contagem 0, e a lista diz que não há itens

#### Scenario: Navegar pelo teclado
- **WHEN** o usuário usa as setas na lista e Enter num item
- **THEN** o item abre no detalhe, sem uso do mouse

### Requirement: Detalhe do item
O detalhe MUST mostrar os campos preenchidos do item, com segredos ocultos até o usuário pedir, um botão de copiar por campo, a força da senha, o código 2FA com o tempo restante e o estado do item na Watchtower. Trocar de item MUST ocultar os segredos de novo.

#### Scenario: Copiar a senha
- **WHEN** o usuário copia a senha de um login
- **THEN** ela vai para a área de transferência sem aparecer na tela, e é limpa depois do tempo configurado

#### Scenario: Trocar de item com a senha à vista
- **WHEN** a senha está à vista e o usuário abre outro item
- **THEN** o novo item aparece com os segredos ocultos

#### Scenario: Senha vazada
- **WHEN** o item tem uma senha vazada
- **THEN** o detalhe mostra o alerta com a ação "Trocar senha", que abre a edição

### Requirement: Editar, criar e apagar itens
O app portável MUST permitir criar e editar logins, cartões, notas, identidades e redes Wi-Fi no painel de detalhe, gerar senhas na edição, marcar favoritos e mandar itens para a lixeira com a opção de desfazer. Criar e editar chaves SSH MUST levar ao app atual.

#### Scenario: Campos que a edição não mostra
- **WHEN** o usuário salva no app portável um item com anexos, tags ou campos que a edição não mostra
- **THEN** esses dados continuam no item, sem alteração

#### Scenario: Desfazer a exclusão
- **WHEN** o usuário manda um item para a lixeira e escolhe "Desfazer" no aviso
- **THEN** o item volta com todos os dados

#### Scenario: Sair de uma edição não salva
- **WHEN** há edição não salva e o usuário escolhe outro item ou encerra o app
- **THEN** o app pede confirmação antes de descartar

#### Scenario: Editar um campo e manter a senha
- **WHEN** o usuário muda só o título de um login e salva
- **THEN** a senha, o segredo do 2FA e os códigos de recuperação continuam os mesmos

#### Scenario: Cofre só de leitura
- **WHEN** o item está num cofre em que o usuário só pode ler
- **THEN** as ações de editar, favoritar e apagar não ficam disponíveis

### Requirement: Item mudado durante a edição
Ao salvar, o app portável MUST avisar quando o item tiver mudado em outro lugar desde o começo da edição, e MUST NOT gravar sem o usuário escolher. Escolher a própria versão MUST gravar só os campos que o usuário editou, mantendo o resto da versão nova.

#### Scenario: O mesmo item editado nos dois apps
- **WHEN** o usuário começa a editar um item no app portável, salva o mesmo item no atual e depois salva no portável
- **THEN** o app portável avisa da mudança e oferece ver a versão nova ou salvar a sua

#### Scenario: Salvar a própria versão
- **WHEN** o usuário editou só a senha, o outro app mudou as notas, e ele escolhe salvar a sua
- **THEN** o item fica com a senha dele e as notas do outro app

#### Scenario: Item apagado durante a edição
- **WHEN** o item foi para a lixeira em outro lugar e o usuário salva a edição
- **THEN** o app avisa que ele foi apagado e oferece salvar como item novo ou descartar

### Requirement: Falha ao salvar
Quando o serviço local recusar a gravação, o app portável MUST manter a edição aberta com o que foi digitado e dizer o motivo. Se o cofre travar ou o serviço cair, vale "Desbloqueio na janela": a edição é descartada.

#### Scenario: Permissão retirada durante a edição
- **WHEN** o cofre passou a ser só de leitura durante a edição e o usuário salva
- **THEN** o app diz que não há permissão, e a edição continua na tela

### Requirement: Ícone pelo contexto da credencial
Cada item MUST aparecer com um ícone e uma cor escolhidos pelo contexto, iguais na lista, no detalhe, na Watchtower e no acesso rápido. Em logins, notas e chaves SSH, a primeira palavra conhecida do título decide; sem ela, a do site; sem nenhuma, o tipo do item. Cartões, identidades e redes Wi-Fi MUST usar sempre o ícone do tipo.

#### Scenario: Título conhecido
- **WHEN** o item se chama "Alarme do escritório"
- **THEN** ele aparece com o ícone de alarme, e não o de trabalho

#### Scenario: Título desconhecido com site conhecido
- **WHEN** um login chamado "Conta da Ana" tem o site `github.com`
- **THEN** ele aparece com o ícone de desenvolvimento

#### Scenario: Acentos e maiúsculas
- **WHEN** o item se chama "ITAÚ"
- **THEN** ele aparece com o ícone de banco

#### Scenario: Sem correspondência
- **WHEN** nem o título nem o site de um login têm palavra conhecida
- **THEN** ele aparece com a chave, o ícone dos logins

### Requirement: Escolha de ícones sem rede
O app portável MUST escolher os ícones só com dados do dispositivo e imagens embutidas, e MUST NOT consultar sites nem serviços para isso. A biblioteca MUST NOT incluir logotipos de marcas.

#### Scenario: Abrir a lista sem rede
- **WHEN** o usuário abre o cofre com a rede desligada
- **THEN** todos os itens aparecem com os mesmos ícones de quando há rede

### Requirement: Watchtower no app portável
O app portável MUST mostrar os grupos Vazadas, Reutilizadas, Fracas e Sem 2FA, com a contagem de cada um, e as ações de corrigir e ignorar por item. Ignorar MUST poder ser desfeito no aviso.

#### Scenario: Corrigir
- **WHEN** o usuário escolhe "Corrigir" num item reutilizado
- **THEN** o item abre em edição

#### Scenario: Ignorar e desfazer
- **WHEN** o usuário ignora um alerta e escolhe "Desfazer"
- **THEN** o item volta ao grupo, e a contagem volta ao valor anterior

### Requirement: Configurações do app portável
O app portável MUST oferecer o tema, o app do segundo plano, o ícone na bandeja, o início com a sessão, o tempo para travar, o desbloqueio rápido, a limpeza da área de transferência, a busca por senhas vazadas e a comparação com outros dispositivos. Uma mudança MUST NOT desfazer outra feita no app atual, e um valor fora da lista oferecida MUST aparecer como é.

#### Scenario: Mudar o tempo de travamento
- **WHEN** o usuário escolhe 5 minutos no app portável, com as Configurações do atual abertas
- **THEN** o app atual passa a mostrar 5 minutos

#### Scenario: Mudanças nos dois apps
- **WHEN** o usuário liga uma opção no app atual e depois muda outra no portável
- **THEN** as duas mudanças ficam valendo

#### Scenario: Valor escolhido no app atual
- **WHEN** o tempo de travamento foi definido como 17 minutos no app atual
- **THEN** o app portável mostra 17 minutos e o mantém até o usuário escolher outro

### Requirement: Funções que ficam no app atual
Integridade, Lixeira, Importar e backup, Wi-Fi, criar e renomear cofres, membros de cofres, anexos, histórico do item, entrada em conta, dispositivos, chaves de segurança e chaves SSH novas MUST ter, no app portável, uma ação que abre a janela do app atual, onde o usuário segue até a função. Se ela não puder ser aberta, o app portável MUST dizer o motivo.

#### Scenario: Abrir uma função sem tela
- **WHEN** o usuário escolhe "Integridade" na barra lateral
- **THEN** o app portável diz que a função está no app atual e oferece abri-lo

#### Scenario: Item com anexos
- **WHEN** o usuário abre um item que tem 2 anexos
- **THEN** o detalhe diz que há 2 anexos e oferece vê-los no app atual

#### Scenario: Sem conta no dispositivo
- **WHEN** o app portável abre e não há conta no dispositivo
- **THEN** ele diz que falta entrar numa conta e oferece abrir o app atual

### Requirement: Escolha do app do segundo plano
O usuário MUST poder escolher qual app cuida do segundo plano: ícone na bandeja, início com a sessão, acesso rápido e pedidos do serviço local. O padrão MUST ser o app atual. A troca MUST valer na hora, sem reiniciar o serviço, e MUST NOT haver dois ícones na bandeja.

#### Scenario: Passar para o app portável
- **WHEN** o usuário escolhe o app portável, com o atual na bandeja
- **THEN** o ícone do atual some, o do portável aparece, e o próximo pedido abre no painel do portável

#### Scenario: Voltar ao app atual
- **WHEN** o usuário escolhe o app atual de novo
- **THEN** o ícone do portável some, e o do atual aparece

#### Scenario: Janela aberta no app que perdeu o segundo plano
- **WHEN** a janela de um app está aberta e o outro assume o segundo plano
- **THEN** a janela continua aberta, e fechá-la encerra o app

#### Scenario: App portável removido
- **WHEN** a escolha é o app portável e ele não está mais instalado
- **THEN** o acesso rápido e os pedidos abrem no app atual, e o ícone dele volta na próxima sessão

#### Scenario: Voltar com o app portável quebrado
- **WHEN** o app portável está escolhido, não consegue abrir a janela, e o usuário roda o comando que a mensagem de erro indica
- **THEN** o app atual volta a cuidar do segundo plano

#### Scenario: App portável falha no início da sessão
- **WHEN** a sessão começa com o app portável escolhido, e ele falha ao iniciar
- **THEN** o ícone do app atual aparece na bandeja

#### Scenario: Primeira atualização
- **WHEN** o usuário atualiza o omapasswd sem ter feito a escolha
- **THEN** tudo continua no app atual

### Requirement: Volta ao app atual quando o painel não aparece
Se o app portável não mostrar um pedido em 5 segundos, seja qual for o motivo, o pedido MUST abrir no app atual, sem ser recusado. O acesso rápido MUST abrir no app atual quando o portável não conseguir iniciar.

#### Scenario: Pedido sem vídeo compatível
- **WHEN** chega um pedido e o app portável não consegue desenhar o painel
- **THEN** o pedido abre no app atual e pode ser respondido

#### Scenario: Painel que aparece atrasado
- **WHEN** o painel do app portável só fica pronto depois de o atual ter aberto
- **THEN** só um dos dois fica na tela, e o pedido pode ser respondido nele

#### Scenario: Painel encerrado depois de aparecer
- **WHEN** o processo do painel de uma aprovação morre mais de 5 segundos depois do pedido
- **THEN** o pedido é recusado, como no app atual

### Requirement: Bandeja do app portável
Quando cuida do segundo plano, o app portável MUST cumprir em `desktop-app` os requisitos "Ícone na bandeja do sistema", "Início com a sessão" e "Opções da bandeja em Configurações". As duas opções MUST ser as mesmas nos dois apps.

#### Scenario: Início com a sessão
- **WHEN** a sessão começa com o app portável cuidando do segundo plano
- **THEN** só o ícone dele aparece na bandeja, sem abrir janela

#### Scenario: Estado do cofre
- **WHEN** o cofre trava com o app portável na bandeja
- **THEN** o ícone passa para o desenho de travado em até 2 segundos

### Requirement: Painéis do app portável
Os painéis do app portável MUST cumprir em `desktop-app` os requisitos "Acesso rápido", "Pedidos descem da barra", "Campos do painel de desbloqueio", "Um painel de desbloqueio por vez", "Painel integrado ao Omarchy sem alterá-lo", "Modal onde não há painel", "Uma aprovação por vez", "Uma permissão atende os pedidos iguais", "Aprovações encerradas antes da resposta" e "Aprovar exige um gesto deliberado". Onde eles citam o tema, os cantos ou os avatares, vale esta spec.

#### Scenario: Digitar sem clicar no Hyprland
- **WHEN** a extensão pede para destravar e o usuário digita a senha e pressiona Enter, sem usar o mouse
- **THEN** o cofre destrava e o painel some

#### Scenario: Usar outra janela com o painel aberto
- **WHEN** o usuário clica em outra janela com o painel aberto
- **THEN** ela recebe o teclado, e o painel continua à vista

#### Scenario: Aprovação que surge durante a digitação
- **WHEN** um painel de aprovação aparece enquanto o usuário digita, e espaço ou Enter vai para ele
- **THEN** o pedido não é aprovado

#### Scenario: Compositor sem painel
- **WHEN** um pedido chega numa sessão sem superfícies presas à borda
- **THEN** ele aparece num modal pequeno, com os mesmos campos e botões

### Requirement: Teclado e leitor de tela
O app portável MUST permitir usar todas as telas só com o teclado, com o foco sempre visível, e MUST ter os atalhos Ctrl+F (buscar), Ctrl+N (novo item), Ctrl+C (copiar senha), Ctrl+Shift+C (usuário), Ctrl+Alt+C (código 2FA), Ctrl+L (travar) e `?` (lista de atalhos). Botões, campos e itens da lista MUST expor nome e função ao leitor de tela, e campos de segredo MUST NOT expor o conteúdo oculto.

#### Scenario: Ctrl+C com texto selecionado
- **WHEN** há texto selecionado num campo e o usuário pressiona Ctrl+C
- **THEN** é copiado o texto selecionado, e não a senha do item

#### Scenario: Botão só com ícone
- **WHEN** o leitor de tela chega ao botão de copiar a senha
- **THEN** ele anuncia "Copiar senha" e que é um botão

### Requirement: Falhas visíveis no app portável
O app portável MUST dizer na janela, com uma ação sugerida, quando o serviço local estiver parado, o servidor estiver inacessível ou a placa de vídeo não puder desenhar o app. Sem poder desenhar, MUST encerrar com a mensagem no terminal e numa notificação.

#### Scenario: Serviço reiniciado
- **WHEN** o serviço local reinicia com o app aberto
- **THEN** o app se reconecta sozinho e mostra a tela conforme o estado do cofre

#### Scenario: Servidor inacessível
- **WHEN** o serviço local não alcança o servidor
- **THEN** a barra lateral diz que está sem conexão, e o cofre continua utilizável

#### Scenario: Sem vídeo compatível
- **WHEN** a máquina não tem um dispositivo gráfico utilizável
- **THEN** o app encerra com uma mensagem que explica o motivo, sem falha silenciosa
