# Design

## Context

O detalhe do item (`desktop/src/ItemDetail.qml`) desenha todos os tipos a partir de uma tabela `specs`. Cada entrada da tabela é uma lista de `{key, label, copy, secret, mono, kind}`, renderizada com `FieldRow` e `GTextField`. Cartão e Identidade usam essa tabela tal como está. Não há máscara, validação, agrupamento nem layout próprio.

O modelo fica em `crates/core/src/vault/item.rs`:
- **`Card`:** holder, number, expiry (documentado como `MM/AAAA`), cvv, pin e brand.
- **`Identity`:** nome, contato, endereço em `address_line1/2` e um `document_number` único.

Todos os campos têm `serde(default)`, e o item inteiro é cifrado como JSON. Os importadores (1Password e Bitwarden) já gravam datas em ISO (`AAAA-MM-DD`) e a validade do cartão como `MM/AAAA`. A extensão preenche a identidade por papéis (`forms.ts` detecta, `fill.ts` mapeia). Para cartão, o `fill` do daemon entrega `exp_month` e `exp_year`.

## Goals / Non-Goals

**Goals:**
- Formulários dedicados para Cartão e Identidade, na leitura e na edição, com os componentes de `desktop/src/ui` e os tokens do `Style`.
- Uma única definição das regras de formato (bandeira, Luhn, CPF, máscaras e datas), testada com os mesmos exemplos no Rust e no QML.
- Itens antigos e importados abrem sem perda e sem passo manual de migração.

**Non-Goals:**
- Validar RG, CNH ou passaporte além do formato básico. Essas regras variam por UF, e um aviso falso incomodaria mais do que ajudaria.
- Logotipos oficiais das bandeiras: a prévia escreve o nome da bandeira, sem imagens de marca registrada no pacote.
- Mudar o formato de outros tipos, ou a forma como a Watchtower avalia cartões.

## Decisions

### 1. Campos novos no modelo, opcionais, e guarda de chaves desconhecidas

`Card` ganha estes campos:
- `kind`, um texto com o valor `credit`, `debit`, `multiple` ou vazio.
- `issuer`.
- `valid_from`, no formato `MM/AAAA`.

`Identity` ganha estes campos:
- Documentos: `cpf`, `rg`, `rg_issuer`, `rg_state`, `cnh_number`, `cnh_category`, `cnh_expiry`, `passport_number`, `passport_expiry` e `other_document`.
- Endereço: `address_number` e `neighborhood`.

Todos usam `serde(default)` e `skip_serializing_if = "String::is_empty"`, para que itens sem os campos novos não mudem de tamanho.

As duas structs também ganham `#[serde(flatten)] extra: BTreeMap<String, Value>`. Com isso, uma versão futura que acrescente chaves não as perde ao passar por esta versão.

*Alternativa:* um campo genérico de documentos (lista de `{tipo, número, emissor, validade}`). Foi descartada porque o usuário escolheu documentos brasileiros separados, e campos fixos simplificam a extensão e a busca.

### 2. Formatos guardados

O app guarda valores canônicos e mostra versões formatadas:

| Campo | Guardado | Mostrado |
|---|---|---|
| Validade e "válido desde" | `MM/AAAA` (o formato que já existe) | `MM/AA` |
| Datas (nascimento, CNH, passaporte) | `AAAA-MM-DD` (como os importadores) | `DD/MM/AAAA` |
| CPF | formatado, `000.000.000-00` | igual |
| CEP | formatado, `00000-000` | igual |
| Telefone | formatado | igual |
| Número do cartão | só dígitos | agrupado |
| Bandeira | id em minúsculas (`visa`, `mastercard`, `elo`, `amex`, `hipercard`) ou texto livre | nome legível |

Um valor que não se encaixa no formato é guardado como veio. Esse caso cobre a importação e a regra de validação que não bloqueia.

*Por que CPF formatado:* é o que o usuário vê e cola, e a extensão preenche "no formato do item". Comparar valores fica a cargo das funções de validação, que ignoram a pontuação.

### 3. Regras de formato em dois lugares, com vetores de teste compartilhados

As regras de formato precisam existir em dois lugares:
- **Rust** (`crates/core/src/vault/formats.rs`): migração, resumo da lista com a bandeira detectada, e a extensão via daemon.
- **QML**, num módulo JS puro `desktop/src/ui/Formats.js`: máscara e aviso enquanto o usuário digita, sem ida e volta ao daemon a cada tecla.

Para as duas implementações não divergirem, um arquivo `tests/fixtures/formats.json` traz entradas e saídas esperadas: bandeira, grupos, Luhn, CPF, máscaras e datas. O teste do core e o `tst_formats.qml` leem esse mesmo arquivo.

*Alternativa:* chamar o daemon para formatar. Foi descartada por causa da latência a cada tecla, e porque a máscara é apresentação.

**Detecção de bandeira**, em ordem: Elo e Hipercard primeiro, porque alguns prefixos deles caem nas faixas de Visa e Mastercard; depois Amex, Mastercard e Visa.

| Bandeira | Prefixos | Grupos | CVV |
|---|---|---|---|
| Elo | faixas oficiais (401178, 431274, 438935, 451416, 457393, 457631–457632, 504175, 506699–506778, 509000–509999, 627780, 636297, 636368, 650031–650978 e 651652–651679 em subfaixas, 655000–655058; a lista exata fica no core) | 4-4-4-4 | 3 |
| Hipercard | 606282, 384100, 384140, 384160 | 4-4-4-4 (ou 19 dígitos) | 3 |
| Amex | 34, 37 | 4-6-5 | 4 |
| Mastercard | 51–55, 2221–2720 | 4-4-4-4 | 3 |
| Visa | 4 | 4-4-4-4 | 3 |

A troca manual da bandeira prevalece sobre a detecção. A detecção só preenche a bandeira quando ela está vazia ou foi detectada antes; uma bandeira escolhida à mão não é sobrescrita.

### 4. Formulários dedicados no desktop

`ItemDetail.qml` deixa de usar a tabela `specs` para `card` e `identity` e carrega dois componentes novos, que cuidam da leitura e da edição:
- **`CardFields.qml`:** a prévia, depois Número; Validade e CVV lado a lado; Válido desde e PIN lado a lado; Tipo (segmentado), Bandeira (combo) e Banco.
- **`IdentityFields.qml`:** três `Card`s com título (Pessoal, Documentos e Endereço). Linhas lado a lado onde os campos são curtos:

  | Linha | Campos |
  |---|---|
  | RG | número, órgão e UF |
  | CNH | número, categoria e validade |
  | Passaporte | número e validade |
  | Endereço | número e complemento |
  | Localidade | bairro e cidade |
  | Fim do endereço | UF, CEP e país |

  Na leitura, seções e linhas vazias não aparecem.

Componentes novos em `desktop/src/ui/components`:
- **`MaskedField`:** um `GTextField` com máscara, `invalid` e um texto de aviso, que guarda o valor canônico via função.
- **`FieldPair`:** dois ou três campos numa linha, que vira coluna abaixo de uma largura mínima.
- **`StatePicker`:** `GComboBox` com as 27 UFs.
- **`CardPreview`:** o cartão desenhado, com proporção ISO 7810 (85,6 × 54), gradiente da cor de avatar do item, nome da bandeira, `•••• 1234`, nome e validade, e a etiqueta "Vencido" quando for o caso.

A cópia continua com `FieldRow`, com os mesmos atalhos (número e CVV copiáveis, CPF copiável).

*Alternativa:* estender a tabela `specs` com máscara e layout. Foi descartada porque linhas lado a lado, seções e a prévia não cabem numa lista plana sem transformá-la num mini-framework.

### 5. Migração preguiçosa do `document_number`

A função do core `Identity::migrate_document()` é chamada:
- quando o daemon lê o item para o `get` e o `fill`, para a GUI e a extensão verem os campos novos;
- quando o item é salvo, o que grava o resultado.

| Valor antigo | Destino |
|---|---|
| CPF válido | `cpf` (formatado) |
| Qualquer outro | `other_document` |

Nos dois casos, `document_number` fica vazio. O item não é reescrito só por ser aberto, o que evita uma sincronização em massa na atualização. A migração só se aplica se o campo novo de destino estiver vazio, para nunca sobrescrever um dado.

### 6. Extensão

`forms.ts` ganha três papéis:
- **`cpf`:** `name`, `id` ou rótulo com `cpf`, ou `inputmode=numeric` com máscara de 14 caracteres perto de um rótulo de CPF.
- **`address-number`:** `numero`, `número` ou `number` dentro de um formulário que já tem endereço.
- **`neighborhood`:** `bairro`, `district` ou `neighborhood`.

`fill.ts` mapeia esses papéis para `cpf`, `address_number` e `neighborhood`. O papel `document` passa a receber `cpf`, ou `other_document` quando não há CPF. O `fill` do daemon devolve a identidade já migrada.

## Risks / Trade-offs

- **[Cliente antigo apaga campos novos ao salvar]** Um dispositivo ainda sem esta versão desserializa sem os campos novos e os perde se o usuário editar a identidade nele. → A versão anterior do item fica no histórico (mínimo de 50 versões), e a nota da versão pede para atualizar todos os dispositivos. O `extra` da Decisão 1 evita o problema daqui para a frente.
- **[Faixas de BIN da Elo e da Hipercard mudam com o tempo]** → A bandeira é editável, a detecção só sugere, e as faixas ficam numa tabela no core e no `Formats.js`, cobertas pelos vetores compartilhados.
- **[Duas implementações das regras]** → Os vetores compartilhados fazem os testes dos dois lados falharem juntos quando um diverge.
- **[Telefone internacional]** A máscara brasileira atrapalha um número `+44…`. → Com `+` no início, a máscara não é aplicada e o valor fica livre.
- **[Formulário mais alto]** A identidade completa fica longa. → Com seções e campos vazios escondidos na leitura, e linhas lado a lado na edição, a altura cai em relação à lista atual de 11 campos de largura total.

## Migration Plan

1. O core ganha os campos, as funções de formato e `migrate_document`, com testes, incluindo os vetores compartilhados.
2. O daemon passa a aplicar a migração no `get`, no `fill` e no salvamento, e o resumo usa a bandeira detectada.
3. Os formulários do desktop, os componentes e o catálogo pt-BR.
4. Os papéis e o mapeamento da extensão, com os testes e2e.
5. Os importadores do 1Password e do Bitwarden passam a gravar nos campos novos.

O rollback é reinstalar o pacote anterior. Os campos novos ficam no JSON cifrado, a versão antiga os ignora na leitura, e o `document_number` migrado só volta pelo histórico.
