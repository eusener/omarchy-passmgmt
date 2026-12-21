# Spec Delta

## MODIFIED Requirements

### Requirement: Pedidos descem da barra
Os pedidos de outros programas (destravar o cofre, aprovar um terminal, uma assinatura SSH ou uma passkey) MUST aparecer, onde o ambiente gráfico permite, num painel que desce da barra, com o pedido e a resposta num só cartão. No pedido de destravar, o painel MUST trazer a senha mestra e os botões Negar (Cancelar, quando o próprio usuário pediu pelo ícone) e Destravar lado a lado.

#### Scenario: Extensão pede para destravar
- **WHEN** a extensão pede para destravar com o cofre travado
- **THEN** desce da barra um painel com "A extensão do navegador pediu para destravar o cofre", o campo da senha mestra e os botões Negar e Destravar

#### Scenario: Terminal ou SSH pede para destravar
- **WHEN** um comando do omapasswd sem terminal interativo, ou o agente SSH, precisa do cofre travado
- **THEN** desce o mesmo painel, com o título dizendo que foi o terminal ou uma conexão SSH que pediu, e os botões Negar e Destravar

#### Scenario: Responder fecha o painel
- **WHEN** o usuário destrava ou nega o pedido
- **THEN** o painel sobe de volta para a barra e o processo do painel encerra, sem afetar o app na bandeja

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

## ADDED Requirements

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
