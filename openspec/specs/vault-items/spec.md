# vault-items Specification

## Purpose

Define o que pode ser guardado no cofre, como os itens são organizados, encontrados, gerados e versionados.

## Requirements

### Requirement: Tipos de item
O cofre MUST suportar estes tipos de item: Login, Nota segura, Cartão, Identidade, Documento (arquivo), Chave SSH, Rede Wi-Fi e Passkey. Todo item MUST ter título, cofre, tags, favorito, notas, campos personalizados e datas de criação e alteração.

#### Scenario: Criar um login
- **WHEN** o usuário cria um Login com título, usuário, senha, uma ou mais URLs e um segredo TOTP
- **THEN** o item é salvo cifrado e aparece na lista com o ícone do site

#### Scenario: Campo personalizado oculto
- **WHEN** o usuário adiciona a um item um campo personalizado do tipo "oculto"
- **THEN** o valor aparece mascarado até ser revelado ou copiado

### Requirement: Cofres por conta
Cada conta MUST ter um cofre "Pessoal" criado no cadastro e MUST poder criar, renomear e apagar outros cofres. Um item MUST pertencer a exatamente um cofre e poder ser movido entre cofres aos quais o usuário tem acesso de escrita.

#### Scenario: Mover item para cofre compartilhado
- **WHEN** o usuário move um item do cofre Pessoal para o cofre "Família"
- **THEN** o item é recifrado com a chave do cofre Família e passa a ser visível para os membros dele, mas o histórico de versões anteriores não é levado junto, para não expor senhas antigas aos novos leitores

### Requirement: Anexos de arquivo
Itens MUST aceitar anexos de arquivo, cifrados com a mesma proteção dos itens, com limite de 50 MB por arquivo.

#### Scenario: Anexar documento
- **WHEN** o usuário anexa um PDF de 3 MB a uma Identidade
- **THEN** o arquivo é cifrado, sincronizado e pode ser aberto ou salvo de volta a partir do item

#### Scenario: Arquivo grande demais
- **WHEN** o usuário tenta anexar um arquivo de 80 MB
- **THEN** o anexo é recusado, com uma mensagem que informa o limite

### Requirement: Gerador de senhas
O sistema MUST gerar senhas aleatórias (comprimento e conjuntos de caracteres configuráveis), frases-senha (número de palavras, separador, maiúsculas e dígito) e PINs, usando um gerador criptograficamente seguro, e mostrar a força estimada.

#### Scenario: Gerar ao criar login
- **WHEN** o usuário clica para gerar senha num Login
- **THEN** uma senha de 20 caracteres é sugerida por padrão, com opções para ajustá-la antes de aceitar

#### Scenario: Frase-senha
- **WHEN** o usuário escolhe frase-senha de 5 palavras
- **THEN** são sorteadas 5 palavras de uma lista de pelo menos 7.776 palavras

### Requirement: Busca e navegação
O usuário MUST conseguir buscar itens por título, usuário, URL, tags e notas em todos os cofres destravados, e filtrar por tipo, cofre, tag e favoritos. A busca MUST ser feita localmente, sobre os dados decifrados em memória.

#### Scenario: Buscar por domínio
- **WHEN** o usuário digita "github"
- **THEN** aparecem os itens cujo título, URL ou tag contém "github", com os favoritos e os mais usados primeiro

### Requirement: Histórico de versões e lixeira
Cada alteração de item MUST preservar a versão anterior no histórico, mantendo pelo menos as 50 versões mais recentes. Versões preservadas por um conflito resolvido MUST ser mantidas por pelo menos 90 dias, mesmo além desse limite. Itens apagados MUST ir para uma lixeira, de onde podem ser restaurados por 30 dias antes da remoção definitiva.

#### Scenario: Recuperar senha antiga
- **WHEN** o usuário abre o histórico de um Login cuja senha foi trocada
- **THEN** ele vê as versões anteriores com data e pode copiar ou restaurar uma delas

#### Scenario: Restaurar da lixeira
- **WHEN** o usuário restaura um item apagado há 10 dias
- **THEN** o item volta ao cofre original com todo o seu histórico

### Requirement: Cópia segura para a área de transferência
Ao copiar um segredo, o sistema MUST limpar a área de transferência após 90 segundos (configurável), se o conteúdo dela ainda for o segredo copiado, e MUST marcar o conteúdo como sensível para gerenciadores de histórico de clipboard.

#### Scenario: Limpeza automática
- **WHEN** o usuário copia uma senha e não copia mais nada
- **THEN** a área de transferência é limpa 90 segundos depois

#### Scenario: Copiar com o app fechado
- **WHEN** o usuário copia uma senha pelo acesso rápido, que se fecha logo em seguida
- **THEN** a senha continua disponível para colar até ser limpa

#### Scenario: Usuário copiou outra coisa
- **WHEN** o usuário copia uma senha e, antes de 90 segundos, copia um texto qualquer
- **THEN** o texto copiado depois não é apagado
