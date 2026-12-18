# Spec Delta

## ADDED Requirements

### Requirement: Diagnóstico da atestação pelo administrador
O servidor MUST oferecer um comando administrativo que mostra o endereço público configurado, o endereço onde lê o certificado do proxy e o certificado que o proxy apresenta para o host público: sujeito, emissor, nomes do SAN, validade e SHA-256. O comando MUST dizer se o certificado vale para o host e sair com 0 quando vale, 1 quando não vale e 2 quando faltar configuração ou o proxy não responder.

#### Scenario: Domínio configurado errado
- **WHEN** o administrador roda o comando de diagnóstico com o endereço público `https://castilho.dev.br`, e o proxy só tem certificado para `passwd.castilho.dev.br`
- **THEN** o comando mostra o certificado padrão do proxy, diz que ele não vale para `castilho.dev.br`, sugere conferir `DOMAIN`/`PUBLIC_URL` e sai com 1

#### Scenario: Configuração correta
- **WHEN** o administrador roda o comando, e o proxy apresenta um certificado válido para o host público
- **THEN** o comando mostra os dados do certificado, diz que ele vale para o domínio e sai com 0

#### Scenario: Proxy inacessível
- **WHEN** o endereço do proxy não responde
- **THEN** o comando mostra o endereço tentado e o erro de conexão e sai com 2

#### Scenario: Configuração ausente
- **WHEN** o comando roda num shell sem `PUBLIC_URL` ou sem `ATTEST_TLS_ADDR`
- **THEN** o comando diz qual variável falta, lembra que ela vem do compose do servidor e sai com 2
