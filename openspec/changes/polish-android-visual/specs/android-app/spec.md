# Spec Delta

## Purpose

Leva o cofre para o celular Android: entrar, destravar, consultar, editar e sincronizar os itens com os outros dispositivos da conta.

## ADDED Requirements

### Requirement: Fundo de ponta a ponta
O app MUST mostrar a porta de cofre atrás de todas as telas próprias, inclusive sob a barra de status e a de navegação do sistema, nas cores do tema em uso. O desenho MUST ser mais forte nas telas de entrada e de cofre travado do que nas demais, e MUST NOT ter descrição para leitores de tela.

#### Scenario: Cofre travado
- **WHEN** o usuário abre o app com o cofre travado
- **THEN** a porta de cofre ocupa a tela inteira, com o volante atrás do cadeado

#### Scenario: Lista do cofre
- **WHEN** o usuário destrava o cofre e vê a lista
- **THEN** o desenho continua atrás da lista, mais fraco do que na tela travada

#### Scenario: Cores do aparelho
- **WHEN** o aparelho oferece cores dinâmicas e o usuário troca o papel de parede
- **THEN** o fundo acompanha as cores novas

#### Scenario: Tablet deitado
- **WHEN** o app roda num tablet na horizontal
- **THEN** a imagem cobre a tela toda, sem faixas vazias nem distorção

### Requirement: Contraste sobre o fundo
Todo texto MUST ter contraste de pelo menos 4,5:1 com o que está atrás dele, também no ponto menos favorável da imagem e da luz, nos temas claro e escuro. Ícones que comandam uma ação MUST ter pelo menos 3:1.

#### Scenario: Título sobre a imagem
- **WHEN** o título e o texto de apoio de uma tela ficam direto sobre a imagem
- **THEN** o contraste é de pelo menos 4,5:1 no claro e no escuro

#### Scenario: Ícone de item
- **WHEN** um item aparece com o ícone colorido
- **THEN** o desenho do ícone tem pelo menos 3:1 com o fundo dele

### Requirement: Conteúdo em camadas
Listas, campos, opções e avisos MUST ficar em cartões distinguíveis do fundo. Direto sobre a imagem, o app MUST mostrar só títulos, textos curtos de apoio, filtros e botões. Nenhuma tela MUST ter faixas lisas que tapem o fundo de lado a lado, fora a barra de navegação.

#### Scenario: Ajustes
- **WHEN** o usuário abre Ajustes
- **THEN** cada grupo de opções aparece num cartão, e o fundo continua visível entre os cartões

#### Scenario: Achados de segurança
- **WHEN** o usuário escolhe "Reutilizadas" em Segurança
- **THEN** os itens encontrados aparecem num cartão, como na lista do cofre

#### Scenario: Formulário
- **WHEN** o usuário edita um item
- **THEN** cada campo tem fundo próprio, e o texto digitado não fica direto sobre a imagem

### Requirement: Destaque de cada tela
Cada tela MUST ter no máximo um botão preenchido com a cor principal; com lista e detalhe lado a lado, os dois contam como uma tela só. Em Segurança, o cartão de senhas vazadas MUST ser maior do que os outros quando a busca por vazamentos está ligada. No Gerador, a senha criada MUST ser o maior texto depois do título.

#### Scenario: Senhas vazadas
- **WHEN** o usuário abre Segurança com a busca por vazamentos ligada
- **THEN** o cartão "Vazadas" ocupa a largura toda, acima dos outros

#### Scenario: Busca por vazamentos desligada
- **WHEN** a busca por vazamentos está desligada
- **THEN** o cartão "Vazadas" não aparece, e os outros continuam com o mesmo tamanho entre si

#### Scenario: Senha gerada
- **WHEN** o usuário abre o Gerador
- **THEN** a senha aparece num cartão no alto, em texto maior que o das opções, e "Copiar" é o único botão preenchido

#### Scenario: Edição
- **WHEN** o usuário edita um item
- **THEN** "Salvar" é o único botão preenchido e continua visível ao rolar o formulário

#### Scenario: Novo item
- **WHEN** o usuário vê a lista de um cofre em que pode escrever
- **THEN** "Novo item" é o único botão preenchido com a cor principal

### Requirement: Telas internas sem as abas
No celular, a barra de abas MUST aparecer só nas quatro telas principais. As telas abertas a partir delas MUST ocupar a janela toda, com o botão de voltar. Onde há barra lateral, ela MUST continuar visível.

#### Scenario: Item no celular
- **WHEN** o usuário abre um item no celular
- **THEN** a barra de abas some, e voltar a traz de novo

#### Scenario: Item criado
- **WHEN** o usuário salva um item novo e toca em voltar
- **THEN** o app mostra a lista do cofre com as abas

#### Scenario: Aviso que leva a Segurança
- **WHEN** o usuário toca no aviso de senha repetida de um item
- **THEN** a aba Segurança abre com a barra de abas visível

### Requirement: Teclado só quando pedido
Voltar para a aba do cofre MUST NOT dar foco à busca nem abrir o teclado.

#### Scenario: Troca de aba
- **WHEN** o usuário vai de Ajustes para o Cofre
- **THEN** a lista aparece com o teclado fechado

### Requirement: Largura de leitura em telas largas
Em qualquer tela, formulários, opções, textos e o detalhe do item MUST ter no máximo 640 dp de largura. O detalhe ao lado da lista MUST ficar num painel próprio, distinto do fundo.

#### Scenario: Ajustes no tablet
- **WHEN** o usuário abre Ajustes num tablet deitado
- **THEN** os cartões ficam centralizados, com no máximo 640 dp de largura

#### Scenario: Item ao lado da lista
- **WHEN** o usuário toca um item na lista num tablet deitado
- **THEN** o detalhe aparece num painel próprio, e "Anexar arquivo" não atravessa a tela

### Requirement: Textos inteiros com fonte grande
Com o tamanho de fonte do sistema em 200%, o app MUST NOT quebrar uma palavra no meio nem esconder parte do rótulo de um botão, aba ou filtro. Títulos e nomes de itens podem terminar em reticências. Os nomes das abas MUST crescer com a fonte do sistema até 130% e parar aí.

#### Scenario: Abas em inglês
- **WHEN** o app está em inglês com a fonte em 200%
- **THEN** "Generator" aparece inteiro numa linha só

### Requirement: Fonte de segredos e códigos
Senhas à mostra, códigos 2FA, chaves e impressões digitais MUST aparecer na fonte mono embutida no app, igual em todos os aparelhos.

#### Scenario: Senha à mostra
- **WHEN** o usuário toca em mostrar a senha de um item
- **THEN** a senha aparece na mesma fonte da senha criada no Gerador

#### Scenario: Códigos e chaves
- **WHEN** o usuário vê um código 2FA, uma chave SSH, a Secret Key, uma impressão digital ou o código de integridade
- **THEN** o texto aparece nessa mesma fonte

### Requirement: Ícone do item pelo contexto
Cada item MUST aparecer com um ícone e uma cor escolhidos pelo contexto, iguais na lista, no detalhe, em Segurança (inclusive nos ignorados) e na Lixeira. Em logins, passkeys, notas, documentos e chaves SSH, a primeira palavra do título que esteja na biblioteca decide, sem diferenciar maiúsculas nem acentos; sem ela, a do primeiro site; sem nenhuma, o tipo do item. Cartões, identidades e redes Wi-Fi MUST usar sempre o ícone do tipo.

#### Scenario: Pelo título
- **WHEN** existe um login "Banco Exemplo"
- **THEN** ele aparece com o ícone de banco

#### Scenario: Contextos diferentes
- **WHEN** existem os logins "GitHub", "Banco Exemplo" e "E-mail pessoal"
- **THEN** eles aparecem com três ícones diferentes entre si, nas quatro telas

#### Scenario: Título alterado
- **WHEN** o usuário muda o título de "Conta" para "Netflix" e salva
- **THEN** a lista e o detalhe passam a mostrar o ícone de vídeo

#### Scenario: Pelo site
- **WHEN** existe um login "Conta da Ana" com o site github.com
- **THEN** ele aparece com o ícone de desenvolvimento

#### Scenario: Palavra parecida
- **WHEN** existe um login "Clube de golfe", sem site
- **THEN** ele aparece com a chave, o ícone dos logins

#### Scenario: Cartão de banco
- **WHEN** existe um cartão "Banco Nubank"
- **THEN** ele aparece com o ícone de cartão

#### Scenario: Leitor de tela
- **WHEN** o TalkBack lê um item da lista
- **THEN** ele lê o título e o detalhe, sem ler o ícone

### Requirement: Ícones sem rede
O app MUST escolher os ícones só com dados do aparelho e imagens embutidas, e MUST NOT consultar sites nem serviços para isso. A biblioteca MUST NOT incluir logotipos de marcas.

#### Scenario: Sem conexão
- **WHEN** o usuário abre o cofre sem rede
- **THEN** todos os itens aparecem com os mesmos ícones de quando há rede

### Requirement: Transições do fundo com movimento reduzido
Quando o usuário desliga as animações do sistema, a mudança de força do fundo entre telas MUST ser imediata. O fundo e a luz MUST NOT ter animação contínua.

#### Scenario: Animações desligadas
- **WHEN** as animações do sistema estão desligadas e o usuário troca de aba
- **THEN** o fundo muda de uma vez
