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

### Requirement: Campos específicos do cartão
O Cartão MUST guardar nome no cartão, número, validade, "válido desde", código de segurança, PIN, bandeira, tipo (crédito, débito ou múltiplo) e banco emissor. O detalhe MUST mostrar uma prévia desenhada do cartão, com a bandeira, os últimos 4 dígitos, o nome e a validade, sem revelar o número completo.

#### Scenario: Prévia sem o número completo
- **WHEN** o usuário abre um cartão Mastercard terminado em 4444, sem revelar o número
- **THEN** a prévia mostra "Mastercard", "•••• 4444", o nome e a validade, e o número completo não aparece em lugar nenhum da tela

#### Scenario: Tipo e banco
- **WHEN** o usuário marca o cartão como débito e informa o banco "Nubank"
- **THEN** o detalhe mostra o tipo e o banco, e eles continuam lá depois de sincronizar com outro dispositivo

### Requirement: Edição guiada do cartão
Na edição do Cartão:
- O número MUST aparecer agrupado conforme a bandeira.
- A bandeira MUST ser detectada pelo número (Visa, Mastercard, Elo, Amex e Hipercard), e o usuário pode trocá-la.
- A validade e o "válido desde" MUST usar a máscara MM/AA.
- O código de segurança e o PIN MUST aceitar só dígitos; o código, 4 no Amex e 3 nas demais bandeiras.

#### Scenario: Bandeira e grupos pelo número
- **WHEN** o usuário digita "4111111111111111" no número de um cartão novo
- **THEN** o campo mostra "4111 1111 1111 1111", a bandeira passa a Visa e a prévia mostra o nome da bandeira, Visa, e "•••• 1111"

#### Scenario: Amex
- **WHEN** o número começa com 34 ou 37
- **THEN** ele aparece em grupos 4-6-5, a bandeira é Amex e o código de segurança aceita 4 dígitos

#### Scenario: Número inválido
- **WHEN** o número digitado falha na verificação de Luhn
- **THEN** o campo mostra o aviso "Número de cartão inválido", e o item ainda pode ser salvo

#### Scenario: Cartão vencido
- **WHEN** a validade do cartão é anterior ao mês atual
- **THEN** o detalhe e a prévia mostram que o cartão está vencido

### Requirement: Identidade com documentos brasileiros
A Identidade MUST organizar seus campos em três seções.
- **Pessoal:** nome completo, data de nascimento, e-mail e telefone.
- **Documentos:** CPF; RG, com órgão emissor e UF; CNH, com número, categoria e validade; passaporte, com número e validade; outro documento.
- **Endereço:** logradouro, número, complemento, bairro, cidade, UF, CEP e país.

Na leitura, seções e campos vazios MUST NOT aparecer.

#### Scenario: Seções vazias no detalhe
- **WHEN** o usuário abre uma identidade que só tem nome e e-mail
- **THEN** o detalhe mostra só a seção Pessoal, com os campos preenchidos, sem seções ou campos vazios

#### Scenario: CNH vencida
- **WHEN** a validade da CNH é anterior à data de hoje
- **THEN** o detalhe mostra a CNH como vencida

### Requirement: Formatos na edição da identidade
Na edição da Identidade, os campos MUST ter estes formatos, e o endereço MUST NOT consultar nenhum serviço externo:

| Campo | Formato |
|---|---|
| CPF | 000.000.000-00, com verificação dos dígitos |
| Datas | DD/MM/AAAA |
| Telefone | (00) 00000-0000 ou (00) 0000-0000 |
| CEP | 00000-000 |
| UF (RG e endereço) | lista das 27 unidades da federação |
| Categoria da CNH | lista das categorias vigentes |

#### Scenario: CPF válido
- **WHEN** o usuário digita "52998224725" no CPF
- **THEN** o campo mostra "529.982.247-25", sem aviso

#### Scenario: CPF com dígito errado
- **WHEN** o usuário digita um CPF cujos dígitos verificadores não conferem
- **THEN** o campo mostra o aviso "CPF inválido", e o item ainda pode ser salvo


### Requirement: Validação que não bloqueia
As verificações de formato do Cartão e da Identidade MUST ser avisos junto do campo e MUST NOT impedir salvar. Valores vindos de importação ou de outro dispositivo fora do formato esperado MUST ser guardados e mostrados como estão.

#### Scenario: Valor importado fora do padrão
- **WHEN** um cartão importado tem a validade "2030-08"
- **THEN** o detalhe mostra o valor como está, com o aviso de formato, e nada se perde ao salvar sem editá-lo

### Requirement: Migração do documento antigo
Uma identidade criada antes desta versão, com o campo único "Número do documento", MUST ter esse valor levado para o CPF quando ele for um CPF válido, e para "Outro documento" nos demais casos. O valor original MUST NOT ser perdido.

#### Scenario: Documento antigo com CPF
- **WHEN** o usuário abre uma identidade antiga cujo documento é "123.456.789-09", um CPF válido
- **THEN** o valor aparece no campo CPF

#### Scenario: Documento antigo não reconhecido
- **WHEN** o documento antigo é "MG-12.345.678"
- **THEN** o valor aparece em "Outro documento"
