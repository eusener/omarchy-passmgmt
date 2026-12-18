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
Os pedidos de outros programas (destravar o cofre, aprovar um terminal, uma assinatura SSH ou uma passkey) MUST aparecer, no Wayland, num painel que desce da barra, com o pedido e a resposta num só cartão. No pedido de destravar, o painel MUST trazer a senha mestra e os botões Negar e Destravar lado a lado.

#### Scenario: Extensão pede para destravar
- **WHEN** a extensão pede para destravar com o cofre travado
- **THEN** desce da barra um painel com "Um programa pediu para destravar o cofre", o campo da senha mestra e os botões Negar e Destravar

#### Scenario: Responder fecha o painel
- **WHEN** o usuário destrava ou nega o pedido
- **THEN** o painel sobe de volta para a barra e o app fecha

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
- **THEN** a janela principal aparece na tela de desbloqueio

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
