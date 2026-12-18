# Spec Delta

## MODIFIED Requirements

### Requirement: Instalação como pacote do sistema
O app MUST ser instalado por um pacote Arch que coloca binários, arquivo `.desktop`, ícone, serviço de usuário e manifests de native messaging, fazendo o app aparecer no lançador do Omarchy. O pacote MUST também registrar o início do app com a sessão gráfica e instalar a extensão de navegador nos navegadores suportados, conforme "Instalação automática da extensão" em `browser-extension`.

#### Scenario: Após instalar
- **WHEN** o pacote é instalado
- **THEN** "omapasswd" aparece no lançador (Super + Space), e o serviço local é ativado para o usuário

#### Scenario: Próxima sessão
- **WHEN** o usuário entra na sessão gráfica depois de instalar o pacote
- **THEN** o app inicia em segundo plano, sem abrir janela, com o ícone na bandeja

## ADDED Requirements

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
