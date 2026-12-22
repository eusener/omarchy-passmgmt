# desktop-app Specification

## Purpose

Define o app desktop do omapasswd no Omarchy: uma interface polida, guiada pelo teclado, que segue o tema e o idioma do sistema e dá acesso rápido aos segredos.

## Requirements

### Requirement: Janela principal em três colunas
O app MUST apresentar uma barra lateral (contas, cofres, categorias, tags, Watchtower), uma lista de itens e o detalhe do item selecionado, inspirados no 1Password. Itens MUST ser editados no próprio painel de detalhe. A barra lateral MUST oferecer os filtros "Todos os itens", "Favoritos" e um por categoria de item (Logins, Cartões, Notas seguras, Identidades, Redes Wi-Fi, Chaves SSH), cada um com a contagem de itens do cofre selecionado.

#### Scenario: Navegar pelo teclado
- **WHEN** o usuário usa as setas na lista e Enter num item
- **THEN** o item é aberto no painel de detalhe sem uso do mouse

#### Scenario: Filtrar por categoria
- **WHEN** o cofre tem 71 logins e 6 cartões, e o usuário escolhe "Cartões" na barra lateral
- **THEN** a lista mostra só os 6 cartões, e a entrada "Cartões" mostra a contagem 6

#### Scenario: Filtrar favoritos
- **WHEN** o usuário escolhe "Favoritos"
- **THEN** a lista mostra só os itens marcados como favoritos, em todos os cofres visíveis no momento

#### Scenario: Busca dentro do filtro
- **WHEN** o filtro "Logins" está ativo e o usuário digita "banco" na busca
- **THEN** a lista mostra só os logins que correspondem à busca

#### Scenario: Categoria vazia
- **WHEN** o cofre selecionado não tem nenhuma chave SSH
- **THEN** a entrada "Chaves SSH" continua visível com a contagem 0, e escolhê-la mostra uma lista vazia com a ação de criar uma chave

### Requirement: Acesso rápido
O app MUST oferecer um acesso rápido (busca) abrível por comando, para ser associado a um atalho global do Hyprland. No Wayland, ele MUST abrir como um painel que desce da barra do sistema, centrado no topo da tela e abaixo dela, e fecha ao copiar, com Esc ou ao perder o foco. Fora do Wayland, MUST abrir como janela com identificador próprio. A busca encontra o item, e atalhos copiam usuário, senha ou código 2FA.

#### Scenario: Copiar senha rapidamente
- **WHEN** o usuário aciona o atalho global, digita "banco" e pressiona Ctrl+C no primeiro resultado
- **THEN** a senha é copiada, o painel sobe de volta para a barra e a área de transferência é limpa depois do tempo configurado

#### Scenario: Cofre travado
- **WHEN** o acesso rápido é aberto com o cofre travado
- **THEN** ele pede o desbloqueio primeiro e depois mostra a busca

#### Scenario: Painel abaixo da barra
- **WHEN** o acesso rápido abre no Hyprland com a barra do Omarchy
- **THEN** o painel aparece centrado logo abaixo da barra, sem cobri-la, e desce dela animado

### Requirement: Atalhos de teclado
O app MUST ter atalhos para as ações principais e MUST mostrar todos eles numa sobreposição ao pressionar `?`. Entre eles: Ctrl+F (buscar), Ctrl+N (novo item), Ctrl+C (copiar senha), Ctrl+Shift+C (copiar usuário), Ctrl+Alt+C (copiar código 2FA), Ctrl+L (travar), Ctrl+Z e Ctrl+Shift+Z (desfazer e refazer edições) e Q (sair, pedindo confirmação se houver edição não salva).

#### Scenario: Ver atalhos
- **WHEN** o usuário pressiona `?` fora de um campo de texto
- **THEN** aparece a lista de atalhos, que se fecha com Esc

#### Scenario: Ctrl+C com texto selecionado
- **WHEN** há texto selecionado num campo de texto e o usuário pressiona Ctrl+C
- **THEN** é copiado o texto selecionado, e não a senha do item

### Requirement: Segue o tema do Omarchy
O app MUST usar a paleta do tema atual do Omarchy (fundos, textos, destaque, seleção, cores semânticas e modo claro ou escuro) e o arredondamento de janelas do Hyprland, e MUST atualizar tudo ao vivo quando o tema mudar. Fora do Omarchy, ou com um tema sem paleta legível, o app MUST usar uma paleta escura padrão.

#### Scenario: Trocar tema com o app aberto
- **WHEN** o usuário troca o tema do Omarchy
- **THEN** o destaque, os fundos e as cores do texto do app mudam sem reiniciá-lo

#### Scenario: Tema claro
- **WHEN** o tema atual declara `mode = "light"`
- **THEN** o app mostra fundos claros e texto escuro, com contraste mínimo de 4,5:1 no texto comum

#### Scenario: Paleta incompleta
- **WHEN** o arquivo de cores do tema não tem uma das cores que o app usa
- **THEN** o app deriva essa cor das que existem, ou usa a da paleta padrão, sem quebrar o resto do tema

### Requirement: Segue o idioma do Omarchy
Todo texto visível MUST ser traduzível e seguir o idioma escolhido no Omarchy, ao vivo, incluindo plurais, datas, números e idiomas da direita para a esquerda. A v1 MUST incluir português do Brasil e inglês.

#### Scenario: Idioma português
- **WHEN** o idioma do Omarchy é pt-BR
- **THEN** toda a interface aparece em português, sem textos restantes em inglês

### Requirement: Watchtower
O app MUST ter uma área Watchtower que lista senhas vazadas, reutilizadas e fracas, e logins sem 2FA configurado, com atalho para corrigir cada item.

#### Scenario: Abrir Watchtower
- **WHEN** existem 3 senhas reutilizadas
- **THEN** a Watchtower mostra o grupo "Reutilizadas (3)", com os itens envolvidos

### Requirement: Erros e ausências visíveis
O app MUST informar na janela, com ação sugerida, quando faltar algo de que depende: servidor inacessível, daemon parado, extensão não conectada, leitor FIDO2 ausente, integração com o bloqueio de tela inativa ou ferramenta do sistema faltando.

#### Scenario: Daemon parado
- **WHEN** o app abre e não encontra o serviço local
- **THEN** ele tenta iniciá-lo e, se falhar, mostra o motivo e como resolver

### Requirement: Instalação como pacote do sistema
O app MUST ser instalado por um pacote Arch que coloca binários, arquivo `.desktop`, ícone, serviço de usuário e manifests de native messaging, fazendo o app aparecer no lançador do Omarchy. O pacote MUST também registrar o início do app com a sessão gráfica e instalar a extensão de navegador nos navegadores suportados, conforme "Instalação automática da extensão" em `browser-extension`.

#### Scenario: Após instalar
- **WHEN** o pacote é instalado
- **THEN** "omapasswd" aparece no lançador (Super + Space), e o serviço local é ativado para o usuário

#### Scenario: Próxima sessão
- **WHEN** o usuário entra na sessão gráfica depois de instalar o pacote
- **THEN** o app inicia em segundo plano, sem abrir janela, com o ícone na bandeja

### Requirement: Pedidos descem da barra
Os pedidos de outros programas (destravar o cofre, aprovar um terminal ou uma assinatura SSH) MUST aparecer, onde o ambiente gráfico permite, num painel que desce da barra, com o pedido e a resposta num só cartão, esteja o app aberto, na bandeja ou fechado. A janela principal e o acesso rápido MUST NOT mostrá-los. No pedido de destravar, o painel MUST trazer a senha mestra e os botões Negar (Cancelar, quando o próprio usuário pediu pelo ícone) e Destravar lado a lado.

#### Scenario: Extensão pede para destravar
- **WHEN** a extensão pede para destravar com o cofre travado
- **THEN** desce da barra um painel com "A extensão do navegador pediu para destravar o cofre", o campo da senha mestra e os botões Negar e Destravar

#### Scenario: Terminal ou SSH pede para destravar
- **WHEN** um comando do omapasswd sem terminal interativo, ou o agente SSH, precisa do cofre travado
- **THEN** desce o mesmo painel, com o título dizendo que foi o terminal ou uma conexão SSH que pediu, e os botões Negar e Destravar

#### Scenario: Aprovação com o app na bandeja
- **WHEN** um terminal novo ou uma conexão SSH precisa de aprovação, com o app na bandeja
- **THEN** o painel desce com o pedido e os botões de negar e permitir, e a janela principal continua escondida

#### Scenario: Aprovação com a janela principal aberta
- **WHEN** um terminal novo precisa de aprovação com a janela principal à vista
- **THEN** o painel desce, e a janela principal não mostra o pedido nem escurece

#### Scenario: Aprovação com o app fechado
- **WHEN** uma conexão SSH precisa de aprovação e o app foi encerrado por "Sair"
- **THEN** o painel desce, e responder não abre o app

#### Scenario: Responder fecha o painel
- **WHEN** o usuário responde ao pedido, qualquer que seja
- **THEN** o painel sobe de volta para a barra e o processo do painel encerra, sem afetar o app na bandeja

### Requirement: Aparência de vidro
Quando o compositor desfoca o que está atrás da janela, o app MUST desenhar a janela translúcida, com o fundo do tema por cima do desfoque. O conteúdo MUST continuar legível: textos e campos de segredo ficam sobre uma camada com opacidade mínima suficiente para contraste de 4,5:1 sobre qualquer papel de parede.

#### Scenario: Vidro no Hyprland
- **WHEN** o app abre no Hyprland com o blur ligado
- **THEN** a janela mostra o papel de parede e as janelas de trás desfocados através do fundo

#### Scenario: Papel de parede claro atrás de um tema escuro
- **WHEN** o papel de parede atrás da janela é quase branco e o tema é escuro
- **THEN** o texto da lista e do detalhe mantém contraste de pelo menos 4,5:1

### Requirement: Recuo para o fundo opaco
O app MUST trocar o vidro por um fundo opaco, com as mesmas camadas do tema, quando não houver desfoque do compositor (fora do Hyprland, ou com `decoration:blur` desligado) ou quando o usuário desativar a transparência nas configurações. A troca MUST acontecer ao vivo.

#### Scenario: Blur desligado com o app aberto
- **WHEN** o usuário desliga o blur do Hyprland com o app aberto
- **THEN** em poucos segundos o app passa a desenhar o fundo opaco, sem reiniciar

#### Scenario: Preferência do usuário
- **WHEN** o usuário desativa "Transparência" nas configurações
- **THEN** o app usa o fundo opaco mesmo com o blur ligado, e a escolha é lembrada nas próximas aberturas

### Requirement: Força da senha no detalhe
O detalhe de um item com senha MUST mostrar um medidor de força em quatro níveis e um rótulo ("Muito fraca", "Fraca", "Razoável", "Boa", "Forte") com o tamanho da senha. A estimativa MUST ser feita no dispositivo, sem enviar a senha a nenhum serviço.

#### Scenario: Senha forte
- **WHEN** o usuário abre um login com uma senha aleatória de 20 caracteres
- **THEN** o medidor aparece cheio e o rótulo diz "Forte · 20 caracteres"

#### Scenario: Senha alterada na edição
- **WHEN** o usuário edita a senha de um item
- **THEN** o medidor e o rótulo se atualizam enquanto ele digita

### Requirement: Estado da Watchtower no item
O detalhe de um item MUST mostrar o resultado da Watchtower para ele: uma faixa discreta quando não há problema, ou uma faixa de alerta com o problema (vazada, reutilizada, fraca, sem 2FA) e a ação de corrigir.

#### Scenario: Item sem problemas
- **WHEN** o usuário abre um item que a Watchtower não apontou
- **THEN** o detalhe mostra "Nenhum problema encontrado pela Watchtower."

#### Scenario: Senha reutilizada
- **WHEN** o usuário abre um item cuja senha também está em outros 2 itens
- **THEN** o detalhe mostra uma faixa de alerta dizendo que a senha é usada em mais 2 itens, com o botão "Corrigir", que abre o item em edição

#### Scenario: Alerta dispensado
- **WHEN** o usuário dispensou o alerta do item na Watchtower
- **THEN** o detalhe não mostra a faixa de alerta desse item

### Requirement: Atalhos visíveis nas ações
As ações que têm atalho de teclado MUST mostrar o atalho junto delas: ao lado dos botões de copiar no detalhe, num rodapé de atalhos na janela principal e no acesso rápido, e na tela de desbloqueio.

#### Scenario: Copiar senha
- **WHEN** o usuário olha o campo de senha no detalhe de um login
- **THEN** o botão de copiar aparece acompanhado de "Ctrl C"

#### Scenario: Rodapé do acesso rápido
- **WHEN** o acesso rápido está aberto
- **THEN** o rodapé lista os atalhos de copiar senha, usuário e código 2FA e o de navegar

### Requirement: Identidade visual dos itens
Cada item MUST aparecer na lista, no detalhe e no acesso rápido com um avatar que mostra a inicial do título sobre uma cor da paleta do tema. A cor MUST ser a mesma para o mesmo item em todas as telas e entre aberturas do app.

#### Scenario: Mesma cor em todo lugar
- **WHEN** o item "GitHub" aparece com avatar lilás na lista
- **THEN** ele aparece com o mesmo avatar lilás no detalhe e no acesso rápido, também depois de reiniciar o app

### Requirement: Ícone na bandeja do sistema
Com a opção ligada, o app MUST manter um ícone na bandeja do sistema (StatusNotifierItem), que a barra do Omarchy mostra. O ícone MUST indicar se o cofre está travado ou destravado. O clique abre ou esconde a janela principal. O menu MUST oferecer Abrir, Acesso rápido, Travar ou Destravar (conforme o estado), Sincronizar agora e Sair.

#### Scenario: Estado do cofre no ícone
- **WHEN** o cofre trava, por tempo ou pelo bloqueio de tela, com o app em segundo plano
- **THEN** o ícone passa para o desenho de travado em até 2 segundos, e o menu passa a oferecer "Destravar"

#### Scenario: Acesso rápido pelo menu
- **WHEN** o usuário escolhe "Acesso rápido" no menu do ícone
- **THEN** o painel do acesso rápido desce da barra, como pelo atalho global

#### Scenario: Destravar pelo menu
- **WHEN** o usuário escolhe "Destravar" no menu do ícone
- **THEN** o painel de desbloqueio desce da barra com o título "Cofre travado", os campos de desbloqueio e os botões Cancelar e Destravar, e a janela principal continua como estava

#### Scenario: Destravar sem conta ou sem serviço
- **WHEN** o usuário escolhe "Destravar" e não há conta neste dispositivo, ou o serviço local não confirma em 3 segundos que iniciou o painel
- **THEN** a janela principal aparece, na tela de entrada se não há conta, ou na tela de desbloqueio ou de serviço parado nos outros casos

#### Scenario: Sair
- **WHEN** o usuário escolhe "Sair" no menu do ícone
- **THEN** o app encerra e o ícone some, enquanto o serviço local continua rodando, e a extensão e o agente SSH seguem funcionando; o app volta ao ser aberto pelo lançador ou na próxima sessão

#### Scenario: Barra reiniciada
- **WHEN** a barra do Omarchy reinicia com o app em segundo plano
- **THEN** o ícone volta a aparecer quando a bandeja da barra volta, sem reiniciar o app

#### Scenario: Barra sem bandeja
- **WHEN** a sessão não tem uma bandeja que aceite StatusNotifierItem
- **THEN** o app funciona como sem a opção: abrir pelo lançador mostra a janela, e fechar a janela encerra o app

#### Scenario: Bandeja ainda não pronta no início da sessão
- **WHEN** o app inicia com a sessão antes de a barra registrar a bandeja
- **THEN** ele espera a bandeja por até 30 segundos e mostra o ícone quando ela aparece; se ela não aparecer nesse prazo, o app encerra sem abrir janela

### Requirement: Uma instância do app principal
O app MUST manter no máximo uma instância da janela principal por sessão. Abrir o app pelo lançador, ou por `omapasswd-gui`, com uma instância já rodando MUST mostrar e focar a janela existente e encerrar o processo novo. A única exceção é a instância existente não responder em 5 segundos: o processo novo abre uma janela sem ícone na bandeja e registra um aviso. O acesso rápido e os pedidos do daemon continuam como processos próprios.

#### Scenario: Abrir pelo lançador com o app na bandeja
- **WHEN** o app está em segundo plano na bandeja, e o usuário abre "omapasswd" pelo lançador
- **THEN** a janela já existente aparece com foco, e não surge um segundo ícone na bandeja

#### Scenario: Instância existente travada
- **WHEN** a instância existente não responde ao pedido de mostrar a janela em 5 segundos
- **THEN** o processo novo abre a própria janela sem ícone na bandeja e registra no log que a outra instância não respondeu

### Requirement: Fechar a janela mantém o app na bandeja
Com o ícone na bandeja ligado, fechar a janela principal MUST apenas escondê-la, sem encerrar o app. Com o ícone desligado, fechar a janela MUST encerrar o app.

#### Scenario: Fechar com o ícone ligado
- **WHEN** o usuário fecha a janela principal com o ícone ligado
- **THEN** a janela some, o ícone continua, e o clique nele traz a janela no mesmo estado

#### Scenario: Fechar com o ícone desligado
- **WHEN** o usuário fecha a janela principal com o ícone desligado
- **THEN** o app encerra

### Requirement: Início com a sessão
O app MUST iniciar em segundo plano ao começar a sessão gráfica, sem abrir janela, enquanto a opção "Iniciar com a sessão" estiver ligada. Ela vem ligada por padrão. Desligada, MUST valer só para o usuário atual e para as próximas sessões, sem exigir root. Se o ícone na bandeja estiver desligado, o início com a sessão MUST encerrar o app sem abrir janela.

#### Scenario: Desligar o início com a sessão
- **WHEN** o usuário desliga "Iniciar com a sessão" em Configurações e entra de novo na sessão
- **THEN** o app não inicia sozinho, e os outros usuários da máquina continuam com o padrão

#### Scenario: Ícone desligado e início ligado
- **WHEN** a sessão começa com "Iniciar com a sessão" ligado e "Mostrar ícone na bandeja" desligado
- **THEN** o app não fica rodando em segundo plano e não abre janela

#### Scenario: Ligar de novo
- **WHEN** o usuário liga a opção outra vez
- **THEN** o app volta a iniciar na próxima sessão

### Requirement: Opções da bandeja em Configurações
Configurações MUST oferecer "Mostrar ícone na bandeja" e "Iniciar com a sessão", as duas ligadas por padrão. Mudar "Mostrar ícone na bandeja" MUST valer na hora, sem reiniciar o app.

#### Scenario: Desligar o ícone com a janela aberta
- **WHEN** o usuário desliga "Mostrar ícone na bandeja" com a janela aberta
- **THEN** o ícone some na hora, a janela continua aberta, e fechá-la passa a encerrar o app

### Requirement: Campos do painel de desbloqueio
O painel de desbloqueio MUST oferecer os mesmos métodos da tela de desbloqueio do app: senha mestra e, quando disponíveis, chave de segurança e desbloqueio rápido. O campo da senha MUST abrir com o foco do teclado. Esc MUST fechar o painel como Negar ou Cancelar, sem destravar.

#### Scenario: Digitar sem clicar
- **WHEN** o painel aparece e o usuário digita a senha mestra e pressiona Enter, sem usar o mouse
- **THEN** o cofre destrava e o painel sobe

#### Scenario: Senha errada
- **WHEN** o usuário envia uma senha mestra errada
- **THEN** o painel continua aberto, mostra o erro junto do campo e aceita uma nova tentativa

#### Scenario: Cancelar com Esc
- **WHEN** o usuário pressiona Esc no painel
- **THEN** o painel sobe, e o cofre continua travado

#### Scenario: Autenticação do sistema por cima
- **WHEN** o usuário escolhe o desbloqueio rápido no painel
- **THEN** a janela de autenticação do sistema recebe o teclado, e o painel continua aberto até a resposta

#### Scenario: Pedido sem conta no dispositivo
- **WHEN** a extensão pede para destravar e não há conta neste dispositivo
- **THEN** o painel diz que falta entrar numa conta e oferece abrir o app, sem pedir senha

### Requirement: Um painel de desbloqueio por vez
O sistema MUST manter no máximo um painel de desbloqueio aberto por sessão. Pedidos que chegam com ele aberto MUST usar o mesmo painel. Destravar o cofre por qualquer meio MUST fechar o painel e atender todos os pedidos de destravar pendentes.

#### Scenario: Dois pedidos ao mesmo tempo
- **WHEN** a extensão pede para destravar e, com o painel aberto, o usuário escolhe "Destravar" no ícone
- **THEN** o mesmo painel recebe o foco, sem abrir um segundo, e destravar atende os dois

#### Scenario: Destravado em outro lugar
- **WHEN** o painel está aberto e o usuário destrava pela janela principal ou pelo terminal
- **THEN** o painel sobe sozinho, e a extensão que esperava recebe o cofre destravado

#### Scenario: Prazo esgotado
- **WHEN** 90 segundos passam sem resposta desde o primeiro pedido
- **THEN** o painel sobe sozinho; se um desbloqueio estiver em andamento, ele termina antes

#### Scenario: Painel encerrado à força
- **WHEN** o processo do painel morre sem responder e sem ter destravado o cofre
- **THEN** quem esperava recebe a recusa, e o próximo pedido abre um painel novo

#### Scenario: Painel encerrado depois de enviar a senha
- **WHEN** o processo do painel morre logo depois de enviar a senha correta
- **THEN** o cofre destrava, e quem esperava recebe o cofre destravado, e não a recusa

### Requirement: Painel integrado ao Omarchy sem alterá-lo
O painel MUST descer da borda de baixo da barra, no topo do monitor em uso, com o tema, o arredondamento e o idioma do Omarchy. Ele MUST NOT criar nem alterar configurações do Omarchy ou do Hyprland, reservar espaço na tela, mover janelas ou a barra, nem registrar atalhos globais. Aberto, MUST NOT impedir o uso de outras janelas.

#### Scenario: Nada muda no sistema
- **WHEN** o usuário destrava pelo painel no Omarchy com a configuração padrão
- **THEN** os arquivos em `~/.config/omarchy` e `~/.config/hypr` ficam idênticos, e as janelas abertas não mudam de lugar nem de tamanho

#### Scenario: Usar outra janela com o painel aberto
- **WHEN** o usuário clica em outra janela com o painel aberto
- **THEN** a janela recebe o clique e o teclado, e o painel continua à vista

#### Scenario: Dois monitores
- **WHEN** há dois monitores e o usuário pede para destravar no segundo
- **THEN** o painel desce no segundo monitor

#### Scenario: Animações desligadas
- **WHEN** o usuário desligou as animações com `omarchy toggle animations`
- **THEN** o painel aparece e some na hora, sem deslizar

#### Scenario: Barra oculta ou em outra borda
- **WHEN** não há barra no topo da tela
- **THEN** o painel desce da borda do topo da tela

### Requirement: Modal onde não há painel
Quando o ambiente gráfico não aceita uma superfície presa à borda da tela, ou quando não é possível saber, os pedidos MUST aparecer num modal pequeno, com o tamanho do conteúdo, centrado e pedindo para ficar acima das outras janelas, com os mesmos campos e botões do painel. A janela principal MUST NOT aparecer.

#### Scenario: Sessão X11
- **WHEN** o usuário pede para destravar numa sessão X11
- **THEN** aparece um modal centrado com o campo da senha mestra em foco, e destravar ou cancelar o fecha

#### Scenario: Wayland sem suporte a painel
- **WHEN** o usuário pede para destravar num compositor Wayland que não aceita superfícies presas à borda
- **THEN** aparece o mesmo modal, e a posição e o foco seguem as regras do compositor

### Requirement: Uma aprovação por vez
O sistema MUST mostrar as aprovações uma de cada vez, na ordem de chegada. Cada pedido MUST ter 90 segundos para ser respondido, contados de quando o painel dele é aberto; sem resposta, MUST contar como recusado. O sistema MUST manter no máximo 16 pedidos entre o que está na tela e a fila, e recusar na hora os que passarem disso.

#### Scenario: Dois pedidos ao mesmo tempo
- **WHEN** duas conexões SSH para hosts diferentes pedem aprovação juntas
- **THEN** aparece o primeiro pedido e, depois da resposta, o segundo, cada um com a sua resposta

#### Scenario: Prazo de quem esperou na fila
- **WHEN** o primeiro pedido expira sem resposta, com outro na fila
- **THEN** o segundo aparece e tem os seus próprios 90 segundos

#### Scenario: Painel encerrado à força
- **WHEN** o processo do painel de uma aprovação morre sem responder
- **THEN** o pedido é recusado, e o próximo da fila aparece

#### Scenario: Pedidos demais
- **WHEN** há 16 pedidos pendentes e chega outro
- **THEN** ele é recusado na hora, sem mudar o que está na tela, e o comando do terminal diz que há pedidos demais esperando resposta

### Requirement: Uma permissão atende os pedidos iguais
Uma permissão que vale além de um uso MUST atender também os pedidos pendentes que ela cobre, sem mostrá-los. Uma permissão de um só uso e a recusa de uma assinatura MUST valer só para o pedido na tela.

#### Scenario: Permitir até travar com iguais na fila
- **WHEN** três assinaturas da mesma chave, host e terminal estão pendentes, e o usuário escolhe "Permitir até travar" na primeira
- **THEN** as três são feitas, e nenhum outro painel aparece para elas

#### Scenario: Permitir uma vez com iguais na fila
- **WHEN** três assinaturas iguais estão pendentes e o usuário escolhe "Permitir uma vez"
- **THEN** só a primeira é feita, e a segunda aparece

### Requirement: Aprovações encerradas antes da resposta
Travar o cofre MUST recusar todas as aprovações pendentes e fechar o painel delas. Quando o programa que pediu encerra a conexão, o pedido dele MUST sair da tela ou da fila em até 2 segundos.

#### Scenario: Cofre trava com o painel aberto
- **WHEN** o cofre trava com uma aprovação na tela e outra na fila
- **THEN** o painel sobe, as duas são recusadas, e nada é assinado nem entregue

#### Scenario: Pedido encerrado antes de o painel aparecer
- **WHEN** o cofre trava, ou quem pediu desiste, com o painel ainda iniciando
- **THEN** o painel não chega a aparecer

#### Scenario: Usuário desiste do comando
- **WHEN** o usuário interrompe o `git push` com Ctrl+C e o painel dele está aberto
- **THEN** o painel sobe sozinho, e o próximo pedido da fila aparece

### Requirement: Aprovar exige um gesto deliberado
O painel de aprovação MUST abrir sem nenhum botão escolhido, e os botões que aprovam MUST ficar inativos no primeiro meio segundo em que o pedido está à vista. Negar e Esc MUST recusar o pedido desde o início. O teclado sozinho MUST bastar para responder.

#### Scenario: Digitando quando o painel aparece
- **WHEN** o usuário está digitando num editor, o painel aparece, e as teclas seguintes, incluindo espaço e Enter, vão para ele
- **THEN** o pedido não é aprovado

#### Scenario: Clique duplo entre dois pedidos
- **WHEN** o usuário aprova um pedido com clique duplo e o próximo painel aparece sob o ponteiro
- **THEN** o segundo clique não aprova o próximo pedido

#### Scenario: Responder só com o teclado
- **WHEN** o usuário chega com Tab a um botão de permitir, já ativo, e pressiona Enter ou espaço
- **THEN** o pedido é aprovado como o botão diz

#### Scenario: Recusar com Esc
- **WHEN** o usuário pressiona Esc no painel de aprovação
- **THEN** o painel sobe, e quem pediu recebe a recusa
