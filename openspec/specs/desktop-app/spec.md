# desktop-app Specification

## Purpose

Define o app desktop do omapasswd no Omarchy: uma interface polida, guiada pelo teclado, que segue o tema e o idioma do sistema e dá acesso rápido aos segredos.

## Requirements

### Requirement: Janela principal em três colunas
O app MUST apresentar uma barra lateral (contas, cofres, categorias, tags, Watchtower), uma lista de itens e o detalhe do item selecionado, inspirados no 1Password. Itens MUST ser editados no próprio painel de detalhe.

#### Scenario: Navegar pelo teclado
- **WHEN** o usuário usa as setas na lista e Enter num item
- **THEN** o item é aberto no painel de detalhe sem uso do mouse

### Requirement: Acesso rápido
O app MUST oferecer uma janela de acesso rápido (busca flutuante) abrível por comando, para ser associada a um atalho global do Hyprland. Ela MUST ter identificador de janela próprio, distinto da janela principal, para permitir regras de janela flutuante. Nessa janela, a busca encontra o item, e atalhos copiam usuário, senha ou código 2FA.

#### Scenario: Copiar senha rapidamente
- **WHEN** o usuário aciona o atalho global, digita "banco" e pressiona Ctrl+C no primeiro resultado
- **THEN** a senha é copiada, a janela fecha e a área de transferência é limpa depois do tempo configurado

#### Scenario: Cofre travado
- **WHEN** o acesso rápido é aberto com o cofre travado
- **THEN** ele pede o desbloqueio primeiro e depois mostra a busca

### Requirement: Atalhos de teclado
O app MUST ter atalhos para as ações principais e MUST mostrar todos eles numa sobreposição ao pressionar `?`. Entre eles: Ctrl+F (buscar), Ctrl+N (novo item), Ctrl+C (copiar senha), Ctrl+Shift+C (copiar usuário), Ctrl+Alt+C (copiar código 2FA), Ctrl+L (travar), Ctrl+Z e Ctrl+Shift+Z (desfazer e refazer edições) e Q (sair, pedindo confirmação se houver edição não salva).

#### Scenario: Ver atalhos
- **WHEN** o usuário pressiona `?` fora de um campo de texto
- **THEN** aparece a lista de atalhos, que se fecha com Esc

#### Scenario: Ctrl+C com texto selecionado
- **WHEN** há texto selecionado num campo de texto e o usuário pressiona Ctrl+C
- **THEN** é copiado o texto selecionado, e não a senha do item

### Requirement: Segue o tema do Omarchy
O app MUST usar a cor de destaque do tema atual do Omarchy e o arredondamento de janelas do Hyprland, e MUST atualizar ambos ao vivo quando o tema mudar, voltando a um destaque padrão fora do Omarchy.

#### Scenario: Trocar tema com o app aberto
- **WHEN** o usuário troca o tema do Omarchy
- **THEN** a cor de destaque do app muda sem reiniciá-lo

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
O app MUST ser instalado por um pacote Arch que coloca binários, arquivo `.desktop`, ícone, serviço de usuário e manifests de native messaging, fazendo o app aparecer no lançador do Omarchy.

#### Scenario: Após instalar
- **WHEN** o pacote é instalado
- **THEN** "omapasswd" aparece no lançador (Super + Space), e o serviço local é ativado para o usuário
