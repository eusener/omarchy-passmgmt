# Proposal

## Why

Os formulários de Cartão e Identidade são uma lista genérica de campos de texto, todos com o mesmo controle. Nada orienta nem valida o que o usuário digita, e a identidade junta CPF, RG e passaporte num único "Número do documento". O usuário pediu formulários específicos e precisos para cada caso, à altura do resto do app depois da mudança de visual.

## What Changes

- **Cartão**
  - **Prévia:** o detalhe ganha um cartão desenhado no topo, com a bandeira, os últimos 4 dígitos, o nome e a validade.
  - **Número:** aparece em grupos conforme a bandeira (4-4-4-4, ou 4-6-5 no Amex). A bandeira (Visa, Mastercard, Elo, Amex, Hipercard) é detectada pelo número, e um número que falha no Luhn recebe um aviso.
  - **Validade e CVV:** a validade usa a máscara MM/AA e mostra um aviso quando o cartão está vencido. O código de segurança tem 3 ou 4 dígitos conforme a bandeira e fica ao lado da validade.
  - **Campos novos:** tipo (crédito, débito ou múltiplo), banco emissor e "válido desde".
- **Identidade:** o formulário passa a ter seções.
  - **Pessoal:** nome, data de nascimento com máscara DD/MM/AAAA, e-mail e telefone com máscara brasileira.
  - **Documentos:**
    - CPF com máscara e dígito verificador.
    - RG com órgão emissor e UF.
    - CNH com número, categoria e validade.
    - Passaporte com número e validade.
  - **Endereço:** logradouro, número, complemento, bairro, cidade, UF numa lista, CEP com a máscara 00000-000 e país. Nada vai para a rede.
- **Migração do campo antigo:** o "Número do documento" vai para o campo novo quando o formato é reconhecido (CPF válido). Quando não é reconhecido, o valor fica num campo "Outro documento", sem perda.
- **Validação:** os erros de validação são avisos e não impedem salvar. Um valor importado fora do padrão continua sendo guardado.
- **Extensão:** passa a preencher CPF, número do endereço e bairro em campos próprios. Continua aceitando os campos de documento genéricos.
- **Compatibilidade:** sem **BREAKING**. Os campos novos são opcionais, e o formato serializado só ganha chaves. Dispositivos com a versão antiga ignoram as chaves novas. O risco de um cliente antigo apagá-las ao salvar está no design.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `vault-items`: novos requisitos para os campos e a validação do Cartão e da Identidade, e para a migração do documento antigo.
- `browser-extension`: o preenchimento de identidade cobre CPF, número e bairro em campos próprios.

## Impact

- **Core** (`crates/core/src/vault/item.rs`): campos novos em `Card` e `Identity`, com `serde(default)`. Também ficam aqui as funções puras de validação (Luhn, bandeira, CPF, máscaras e vencimento), para reuso no daemon e nos testes, e a migração do `document_number`.
- **Daemon:**
  - O resumo do item (`list_detail`) passa a usar a bandeira detectada quando o campo está vazio.
  - O `fill` da extensão entrega os campos novos.
  - A Watchtower não muda.
- **Desktop** (`ItemDetail.qml` e componentes de `desktop/src/ui`):
  - O formulário de cartão e o de identidade deixam de ser a lista `specs` e passam a ser formulários próprios.
  - Componentes novos: prévia do cartão, campo com máscara, seletor de UF e linha com dois campos lado a lado.
  - O `backend.cpp` (rascunho em branco por tipo) e o catálogo pt-BR também mudam.
- **Extensão:** `forms.ts` e `fill.ts`, para os papéis de CPF, número e bairro, e os testes e2e.
- **Importadores:** o Bitwarden (documento) e o 1Password (identidade e cartão) passam a mapear para os campos novos quando houver equivalente.
- **Fora do escopo:**
  - Busca de endereço pelo CEP, por decisão do usuário: sem rede.
  - Leitura do cartão pela câmera.
  - Documentos estrangeiros além do passaporte.
  - Mudanças nos outros tipos de item.
