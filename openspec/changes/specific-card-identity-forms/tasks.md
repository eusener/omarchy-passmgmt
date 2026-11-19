# Tasks

## 1. Core: modelo e regras de formato

- [x] 1.1 Acrescentar os campos novos em `Card` (`kind`, `issuer`, `valid_from`) e `Identity` (`cpf`, `rg`, `rg_issuer`, `rg_state`, `cnh_number`, `cnh_category`, `cnh_expiry`, `passport_number`, `passport_expiry`, `other_document`, `address_number`, `neighborhood`). Todos levam `serde(default)` e `skip_serializing_if`, e as duas structs ganham `extra` com `flatten`. Verificação: teste de ida e volta em `crates/core`, em que um JSON com uma chave desconhecida volta com ela, e um item antigo serializa igual ao de antes.
- [x] 1.2 Criar `tests/fixtures/formats.json` com os vetores. Ele cobre bandeiras (Visa, Mastercard nas faixas 5 e 2, Amex, Elo, Hipercard e desconhecida), grupos, Luhn válido e inválido, CPF válido e inválido, máscaras de CPF, CEP e telefone (fixo, celular e `+` livre), validade `MM/AA` ↔ `MM/AAAA` e datas `DD/MM/AAAA` ↔ `AAAA-MM-DD`. Verificação: o arquivo existe e é lido pelos testes de 1.3 e 3.1.
- [x] 1.3 Implementar `crates/core/src/vault/formats.rs` (bandeira, grupos, Luhn, CPF, máscaras, conversão de datas e vencimento). Verificação: os testes do core passam com todos os vetores de `formats.json`.
- [x] 1.4 Implementar `Identity::migrate_document()`: um CPF válido vai para `cpf`, os demais casos para `other_document`, sem sobrescrever campo preenchido. Verificação: testes com "123.456.789-09", "MG-12.345.678" e um item que já tem CPF.

## 2. Daemon

- [x] 2.1 Aplicar a migração no `get`, no `fill` da extensão e ao salvar, sem reescrever o item na leitura. Verificação: teste de integração que salva uma identidade com só `document_number`, lê pelo `get` e encontra `cpf`, confirma que o armazenamento não mudou e, depois de salvar, encontra `document_number` vazio.
- [x] 2.2 Fazer o resumo da lista (`list_detail`) usar a bandeira detectada quando `brand` está vazio, e o `fill` de cartão entregar `exp_month` e `exp_year` a partir de `MM/AAAA`. Verificação: teste de um cartão sem bandeira com número Visa, cujo resumo é "Visa •••• 1111".

## 3. Desktop: componentes

- [x] 3.1 Criar `desktop/src/ui/Formats.js`, com as mesmas regras de 1.3, e `tests/qml/tst_formats.qml`, que lê `formats.json`. Verificação: o qmltestrunner passa com todos os vetores.
- [x] 3.2 Criar `MaskedField`, `FieldPair` e `StatePicker`. Verificação: `tst_form_fields.qml` cobre a máscara aplicada ao digitar, o valor canônico, o aviso com `invalid` sem bloquear, a linha virando coluna abaixo da largura mínima e as 27 UFs.
- [ ] 3.3 Criar `CardPreview`, com proporção ISO 7810, nome da bandeira, últimos 4 dígitos, nome, validade e etiqueta "Vencido". Verificação: teste de componente com um cartão vencido e outro em dia, e uma cena de GUI com captura.

## 4. Desktop: formulários

- [ ] 4.1 Criar `CardFields.qml` (leitura e edição) e ligá-lo em `ItemDetail.qml` no lugar da tabela `specs` para `card`. Inclui a bandeira detectada sem sobrescrever a escolhida à mão, o CVV com 3 ou 4 dígitos, o tipo segmentado e o banco. Verificação: um teste de GUI digita "4111111111111111" e vê o número agrupado, a bandeira Visa e a prévia com "•••• 1111"; um número com prefixo Amex mostra grupos 4-6-5 e CVV de 4 dígitos; um número inválido mostra o aviso e salva assim mesmo.
- [ ] 4.2 Criar `IdentityFields.qml` com as seções Pessoal, Documentos e Endereço, as linhas lado a lado e, na leitura, sem seções ou campos vazios. Ligá-lo em `ItemDetail.qml`. Verificação: um teste de GUI cobre o CPF "52998224725" formatado sem aviso, um CPF inválido com aviso, a CNH vencida marcada e uma identidade só com nome e e-mail mostrando apenas a seção Pessoal.
- [ ] 4.3 Atualizar o rascunho em branco por tipo em `backend.cpp` e os textos no catálogo pt-BR (`i18n_add.py`). Verificação: `tests/i18n_coverage.py` passa.
- [ ] 4.4 Comparar as capturas do cartão e da identidade, na leitura e na edição, no vidro e no opaco, e ajustar o espaçamento aos tokens do `Style`. Verificação: as capturas das cenas de GUI revisadas, sem sobreposição nem corte em 1168×720.

## 5. Extensão

- [ ] 5.1 Acrescentar em `forms.ts` os papéis `cpf`, `address-number` e `neighborhood`. Em `fill.ts`, mapear esses papéis e fazer o papel `document` receber o CPF ou o outro documento. Verificação: testes unitários de detecção em páginas de cadastro brasileiras e um e2e com CPF, CEP, número e bairro preenchidos nos campos certos.
- [ ] 5.2 Conferir o preenchimento da validade `MM/AA` a partir de `08/2030`. Verificação: um e2e preenche "08/30".

## 6. Importadores

- [ ] 6.1 Fazer o 1Password mapear os campos de identidade e cartão que têm equivalente (número do documento, tipo do cartão, banco, válido desde) e o Bitwarden mandar o documento para o CPF quando ele for válido, ou para "Outro documento". Verificação: testes dos importadores com os exemplos existentes atualizados.

## 7. Verificação final

- [ ] 7.1 Rodar `just check` (Rust, desktop e extensão) com tudo passando, e gerar o pacote.
- [ ] 7.2 Com o pacote instalado, criar um cartão e uma identidade reais de teste, abrir uma identidade antiga e preencher um cadastro pela extensão. Verificação: o usuário relata o que viu em cada passo.

## Workflow follow-up

- `/opsx:archive` depois da 7.2 confirmada.
