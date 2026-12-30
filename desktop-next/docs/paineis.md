# Painéis: verificação contra o daemon real

Feita em 2026-12-30 com os binários deste branch (release no app novo), num Hyprland aninhado com dois monitores, separado da sessão do usuário, com servidor, banco e conta de teste próprios. Teclado e ponteiro virtuais; as assinaturas SSH foram feitas pelo `ssh-keygen` através do agente. O `systemd-run` foi trocado por um script que só inicia o programa, para não tocar nas units do usuário.

"Real" é o cenário rodado assim. "Teste" é o coberto só pelos testes de tela (`crates/ui/src/panel_tests.rs`).

| Requisito | Cenário | Resultado |
| --- | --- | --- |
| Acesso rápido | Buscar e copiar a senha | real, com Enter; Ctrl+C só em teste |
| | Cofre travado | real |
| | Esc e perda de foco | real |
| Pedidos descem da barra | Extensão, terminal e SSH dizem quem pediu | real |
| | Abaixo da barra, sem cobri-la | real, no painel de destravar, com barra de 26 px |
| | Janela principal aberta | real, com a janela do app atual |
| | App fechado; responder encerra o processo | real |
| | App na bandeja | real, com destravar e com uma assinatura SSH aprovada e outra negada; a janela continua escondida |
| Campos do painel | Digitar sem clicar, senha errada, Esc | real |
| | Sem conta no dispositivo | real |
| | Autenticação do sistema por cima | teste; falta com o polkit de verdade |
| Um painel por vez | Dois pedidos, com o texto digitado mantido | real |
| | Destravado em outro lugar | real |
| | Prazo de 90 s | real numa aprovação, 90 s; no destravar, só em teste |
| | Encerrado à força | real |
| | Encerrado logo depois de enviar a senha | real |
| Integrado ao Omarchy | Arquivos e janelas não mudam | real, com a pasta de configuração de teste |
| | Outra janela recebe o teclado | real |
| | Dois monitores | real |
| | Animações desligadas e ligadas | real |
| | Sem barra no topo | real |
| Modal onde não há painel | X11 | real, com o Openbox; tabela abaixo |
| | Wayland sem painel | real, com `OMAPASSWD_NO_PANEL=1` |
| Uma aprovação por vez | Em ordem, uma resposta para cada | real |
| | Quem esperou na fila tem os próprios 90 s | real, 90 s |
| | Painel encerrado à força | real |
| | 17º pedido | real |
| Uma permissão atende os iguais | Até travar: as três, sem outro painel | real |
| | Uma vez: só a primeira | real |
| Encerradas antes da resposta | Cofre trava, com uma na tela e outra na fila | real |
| | Cofre trava ou quem pediu desiste com o painel iniciando | real |
| | Quem pediu desiste | real, some em 0,3 s |
| Gesto deliberado | Digitação não aprova | real |
| | Clique duplo não chega ao próximo | real |
| | Tab e Enter; Esc | real |

## Volta ao app atual

Um pedido de aprovação real, com o app novo escolhido:

| Falha do app novo | Painel do app atual | Aprovação |
| --- | --- | --- |
| Sem Vulkan nem GL | em 5,6 s | entregue |
| Binário trocado por um que aborta | em 5,6 s | entregue |

## Modal

| | X11 (Openbox) | Hyprland com `OMAPASSWD_NO_PANEL=1` |
| --- | --- | --- |
| Destravar digitando, com uma senha errada antes | passa | passa |
| Segundo pedido usa o mesmo modal; Esc nega | passa | passa |
| Digitação não aprova; Tab e Enter aprovam | passa | passa |
| Acesso rápido | busca; a cópia falha com aviso | passa |
| Janela | centrada, `ABOVE` e `MODAL` | lado a lado, com o cartão no centro |

## Limites conhecidos

- Compositores lado a lado não fazem o modal flutuar, porque o gpui não informa tamanho máximo.
- No X11, o daemon não copia: ele só usa o `wl-copy`. Vale também para o app atual.
- No X11 sem compositor, o gerenciador mantém a barra de título e os cantos ficam pretos.
