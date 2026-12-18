---
change: add-tray-autostart-browser-install
created: 2026-12-17
depends_on: []
---

# Intent: ícone na bandeja, início com a sessão e extensões instaladas pelo pacote

## Pedido original

> o cliente deve manter um icone na area da barra do sistema para facilitar o uso e carregar junto com o sistema para estar disponivel para uso, ao instalar o cliente deve instalar as extensoes do chrome e firefox tambem caso estejam disponiveis na maquina do cliente

## Problema

Hoje o app desktop só existe enquanto a janela está aberta. Fechar a janela encerra o app, e nada dele aparece na barra do Omarchy, então para usá-lo é preciso abri-lo pelo lançador a cada vez. O daemon sobe sozinho por ativação de socket, mas o app visível não sobe com a sessão.

As extensões de navegador também não são instaladas pelo pacote:
- no Chrome, Chromium e Brave, o usuário liga o modo desenvolvedor e carrega a pasta `/usr/share/omapasswd/extension/chromium` à mão, e o navegador reclama a cada início;
- no Firefox, o usuário baixa o `.xpi` da página de releases e instala de arquivo.

Muita gente não chega a usar a extensão por causa desses passos.

## Objetivo

Com o pacote instalado, o omapasswd fica disponível na barra assim que a sessão começa, e a extensão já está instalada nos navegadores que existem na máquina, sem passos manuais.

## Fora de escopo

- Navegadores em Flatpak ou Snap, que já não falam com o app por native messaging.
- Publicar a extensão na Chrome Web Store ou na listagem pública do AMO.
- Outros ambientes além do Omarchy/Hyprland com uma barra que mostre ícones de bandeja (StatusNotifierItem). Fora dele, o app continua funcionando sem o ícone.
- Mudar o que a extensão faz ou o protocolo com o host nativo.
- Outros navegadores além de Chrome, Chromium, Brave e Firefox do pacman (Vivaldi, Edge, LibreWolf, Firefox Developer Edition): continuam com a instalação manual.

## Critérios de sucesso

- Depois de instalar o pacote e entrar na sessão, o ícone do omapasswd aparece na bandeja da barra do Omarchy, sem abrir nada.
- O ícone mostra se o cofre está travado ou destravado. O menu dele abre o app, abre o acesso rápido, trava e destrava, sincroniza e encerra o app.
- Fechar a janela principal só a esconde: o ícone continua, e abrir pelo lançador traz de volta a mesma janela, sem segunda instância.
- Em Configurações, o usuário desliga o ícone e o início com a sessão. Os dois vêm ligados por padrão.
- Depois de instalar o pacote, Chrome e Chromium (e o Brave, se o mecanismo funcionar nele) mostram a extensão do omapasswd ao abrir, sem modo desenvolvedor, quando o navegador está instalado e o pacote tem o `.crx` (sempre no pacote do repositório; no build local, quando houver chave ou release com `.crx`). Um clique único para ativar a extensão é aceito.
- Depois de instalar o pacote, o Firefox mostra a extensão do omapasswd quando há um `.xpi` assinado disponível para o pacote.
- Remover o pacote remove as extensões instaladas por ele.

## Premissas e restrições

- O usuário não tem mais a chave privada que gera o ID atual da extensão Chromium (`jplaacjndnnlppcdgafkfepeccmhibof`). Uma chave nova será gerada, o ID muda e a chave nova vira segredo do CI. Quem carregou a extensão à mão precisa removê-la.
- O Firefox só aceita `.xpi` assinado pela Mozilla, e a assinatura só existe no CI da release. Decisão do usuário: o pacote do repositório usa o `.xpi` assinado da própria versão, e o build local baixa o `.xpi` assinado da última release publicada, que pode estar uma versão atrás.
- Decisão do usuário sobre a bandeja: o ícone e o início com a sessão vêm ligados, e fechar a janela só a esconde.
- A instalação no Chrome por arquivo de preferências (`external_crx`) aparece na documentação antiga da extensão (MV2) e precisa ser confirmada no Chrome atual. Decisões do usuário (2026-12-17):
  - um clique único para ativar a extensão conta como sucesso;
  - se um navegador recusar o arquivo de preferências, ele usa a política gerenciada (`ExtensionInstallForcelist`), mesmo com o aviso "Gerenciado pela sua organização". A escolha é por navegador.
- `depends_on` vazio: não há outra change ativa.
