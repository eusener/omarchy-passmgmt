# Spec Delta

## ADDED Requirements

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
