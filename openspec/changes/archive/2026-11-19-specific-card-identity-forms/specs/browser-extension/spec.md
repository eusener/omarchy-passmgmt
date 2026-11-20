# Spec Delta

## MODIFIED Requirements

### Requirement: Preencher cartões, identidades e 2FA
A extensão MUST preencher campos de cartão de crédito e de endereço/identidade a partir dos itens correspondentes, e o código TOTP do login no campo de 2FA. Na identidade, CPF, número do endereço e bairro MUST ir para os campos próprios quando a página os tiver. Um campo de documento genérico MUST receber o CPF ou, sem ele, o outro documento. O número do cartão MUST ser preenchido só com os dígitos, e a validade no formato que o campo da página pede.

#### Scenario: Código 2FA após login
- **WHEN** depois do login o site pede o código de autenticação
- **THEN** o menu inline oferece o código atual do item usado no login

#### Scenario: Cadastro brasileiro
- **WHEN** a página de cadastro tem campos de CPF, CEP, número e bairro, e o usuário escolhe uma identidade com esses dados
- **THEN** cada valor vai para o campo correspondente, com o CPF e o CEP no formato do item

#### Scenario: Validade com ano de dois dígitos
- **WHEN** o campo de validade da página pede MM/AA e o cartão vence em 08/2030
- **THEN** a extensão preenche "08/30"
