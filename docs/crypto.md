# Protocolo criptográfico do omapasswd (v1)

Este documento descreve as construções implementadas em `crates/core/src/crypto/`. Ele é a referência para revisão: qualquer divergência entre este texto e o código é um bug. O modelo de ameaça está em `threat-model.md`.

O protocolo **não foi auditado**. Ele usa apenas primitivas padrão e bibliotecas conhecidas, e todo formato é versionado para poder evoluir.

## Primitivas

| Uso | Primitiva | Implementação |
|---|---|---|
| Cifra autenticada | XChaCha20-Poly1305 (chave 256 bits, nonce aleatório 192 bits) | `chacha20poly1305` (RustCrypto) |
| Derivação de senha | Argon2id v1.3 | `argon2` (RustCrypto) |
| Derivação de chaves | HKDF-SHA256 | `hkdf`, `sha2` |
| KEM híbrido | X-Wing (X25519 + ML-KEM-768), draft-connolly-cfrg-xwing-kem | montado sobre `libcrux-ml-kem` =0.0.11 (verificado formalmente) e `x25519-dalek` |
| Assinatura | Composta Ed25519 + ML-DSA-65 (FIPS 204) | `ed25519-dalek`, `libcrux-ml-dsa` =0.0.11 |
| Aleatoriedade | `getrandom` (CSPRNG do sistema) | — |

**Versões fixadas.** `libcrux-ml-dsa` e `libcrux-ml-kem` estão fixadas em `=0.0.11`, posterior às correções conhecidas do ML-DSA: saída dependente de plataforma (nov/2025) e AVX2 `use_hint` e iNTT (0.0.9). A verificação formal do libcrux cobre o ML-KEM. A do ML-DSA é parcial, por isso a implementação é conferida pelos testes abaixo.

**Testes de conformidade** (`crates/core/tests/`):
- `xwing.rs`: os 3 vetores oficiais do draft do X-Wing, que embutem a geração de chave, o encapsulamento e o decapsulamento completos do ML-KEM-768, mais a referência cruzada com o crate `x-wing` em 32 sementes.
- `mldsa.rs`: 10 vetores oficiais do NIST ACVP (`ML-DSA-keyGen-FIPS204`, ML-DSA-65), mais a referência cruzada com o crate `ml-dsa`, em que cada implementação aceita as assinaturas da outra.

## Rótulos e propósitos

Todo uso de chave tem um **propósito** (`purpose.rs`), com um byte e um rótulo textual. O rótulo completo é `omapasswd/v1/<propósito>`. Ele entra nos dados autenticados dos envelopes, na informação do HKDF e na mensagem assinada, para que nada produzido num contexto seja aceito em outro.

| Byte | Rótulo | Uso |
|---|---|---|
| 1 | `item` | conteúdo de item |
| 2 | `attachment` | anexo |
| 3 | `vault-key-grant` | entrega de chave de cofre a um membro |
| 4 | `epoch-chain` | chave da época N embrulhando a da época N-1 |
| 5 | `account-key` | chave de conta embrulhada por um método de desbloqueio |
| 6 | `private-keys` | chaves privadas cifradas com a chave de conta |
| 7 | `unlock-method` | metadados de método de desbloqueio |
| 8 | `backup` | backup cifrado |
| 9 | `device-link` | pareamento de dispositivo por QR |
| 10 | `server-tls-attestation` | atestação dos certificados TLS pela chave de identidade do servidor |
| 11 | `server-head` | cabeça de log assinada pelo servidor |
| 12 | `server-key-rotation` | troca da chave de identidade do servidor |
| 13 | `device-key` | certificado de chave de dispositivo |
| 14 | `lan-compare` | comparação de cabeças na rede local |
| 15 | `vault-name` | nome de cofre |
| 16 | `member-log` | registro do log de membros |
| 17 | `item-log` | entrada do log de itens |
| 18 | `checkpoint` | checkpoint assinado |
| 19 | `local-cache` | cache local |
| 20 | `account-key-change` | troca das chaves públicas da conta (conta comprometida) |

## Envelope AEAD (`envelope.rs`)

```text
envelope   = versão (1, = 0x01) | propósito (1) | nonce (24) | AEAD(texto, aad) com tag (16)
texto      = tamanho (u32 BE) | dados | zeros
aad        = versão | propósito | lp(rótulo) | lp(contexto_1) | … | lp(contexto_n)
lp(x)      = tamanho de x (u32 BE) | x
```

- Com `Padding::Bucket256`, o texto é preenchido até um múltiplo de 256 bytes, para o servidor não ver o tamanho exato dos itens. Ao decifrar, o preenchimento precisa ser todo zero.
- O contexto vincula o envelope a identificadores. Para itens, `[vault_id, item_id, época]`. O prefixo de tamanho impede que `("ab","c")` e `("a","bc")` produzam o mesmo AAD.
- Uma versão desconhecida é recusada. O byte de propósito do cabeçalho tem que ser o esperado, e ainda assim ele é autenticado pelo AAD.

## Derivação em dois segredos (`kdf.rs`)

```text
k_pw        = Argon2id(NFKD(senha), salt_16, m, t, p) → 32 bytes
AUK         = HKDF-SHA256(salt = Secret Key, ikm = k_pw, info = "omapasswd/v1/auk"  | account_id)
auth_secret = HKDF-SHA256(salt = Secret Key, ikm = k_pw, info = "omapasswd/v1/auth" | account_id)
```

- **Parâmetros:**
  - padrão: 128 MiB, t=3, p=4;
  - piso recusado pelo cliente: 64 MiB, t=2, p=1 (impede rebaixamento pelo servidor);
  - teto: 4 GiB, t=64, p=64 (impede travar o cliente).

  O cliente endurece a conta no próximo desbloqueio quando ela está abaixo do padrão.
- **Normalização:** a senha é normalizada em NFKD, para que teclados diferentes produzam os mesmos bytes.
- **Ramos independentes:** a AUK e o `auth_secret` saem de ramos distintos do HKDF. O servidor recebe o `auth_secret` e guarda só um verificador dele, mas não consegue derivar a AUK.
- **Secret Key:** 128 bits aleatórios, exibidos como `OP1-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX-XXX`, em Base32 de Crockford: 26 símbolos de dados mais 2 de verificação, que são os 10 bits iniciais de `SHA-256("omapasswd/v1/secret-key" | bytes)`. A leitura ignora caixa, espaços e hífens e aceita `O→0` e `I/L→1`. A Secret Key nunca vai ao servidor.

## X-Wing (`kem.rs`)

Segue o draft sem alterações:

```text
expandido     = SHAKE256(sk_32, 96)
(pk_M, sk_M)  = ML-KEM-768.KeyGen_internal(expandido[0..32], expandido[32..64])
sk_X          = expandido[64..96];   pk_X = X25519(sk_X, base)
pk            = pk_M | pk_X                                          (1216 bytes)
Encaps(pk, eseed_64):
  (ss_M, ct_M) = ML-KEM-768.Encaps(pk_M, eseed[0..32])
  ct_X = X25519(eseed[32..64], base);  ss_X = X25519(eseed[32..64], pk_X)
  ss   = SHA3-256(ss_M | ss_X | ct_X | pk_X | "\.//^\")
  ct   = ct_M | ct_X                                                 (1120 bytes)
```

As chaves públicas recebidas passam pela validação de chave do ML-KEM.

## Assinatura composta (`sign.rs`)

```text
sk  = semente Ed25519 (32) | semente ML-DSA ξ (32)
pk  = Ed25519 (32) | ML-DSA-65 (1952)
M'  = "omapasswd/v1/sig" | len(rótulo) (1) | rótulo | SHA-256(pk) | mensagem
sig = Ed25519.Sign(M') | ML-DSA-65.Sign(M', context = rótulo, rnd aleatório)   (64 + 3309 bytes)
```

- A assinatura só é válida se **as duas** metades forem válidas. O Ed25519 é verificado em modo estrito.
- O hash da chave pública em `M'` impede recortar uma metade e reaproveitá-la com outra chave. Os testes cobrem a troca de metades entre assinaturas.
- O ML-DSA é "hedged", ou seja, usa aleatoriedade nova a cada assinatura.

## Embrulho para chave pública (`grant.rs`)

```text
(ct, ss) = X-Wing.Encaps(pk_destinatário)
kek      = HKDF-SHA256(salt = ct, ikm = ss, info = "omapasswd/v1/<propósito>")
embrulho = ct (1120) | Envelope(kek, propósito, contexto, chave_32)
```

Numa entrega de chave de cofre, o contexto é `[vault_id, época (u32 BE), destinatário, concedente]`. A assinatura do concedente sobre a entrega é responsabilidade do log de membros (ver `sync.md`).

## Hierarquia de chaves da conta (`account.rs`)

```text
AUK ─────────────┐
KEK FIDO2 ───────┼─ Envelope(account-key, [account_id, method_id]) ─▶ chave de conta (aleatória)
KEK rápido ──────┘                                                       │
                     Envelope(private-keys, [account_id]) ◀───────────────┘
                     = X-Wing sk (32) | assinatura sk (64)
```

- **Criação:** gera a Secret Key, o salt, a chave de conta, os pares X-Wing e de assinatura, e o cofre Pessoal. A chave do cofre Pessoal é entregue à própria conta (época 0).
- **Desbloqueio:**
  1. Abre o embrulho do método.
  2. Decifra as chaves privadas.
  3. Confere que elas correspondem às chaves públicas publicadas.

  Senha errada e Secret Key errada produzem o mesmo erro.
- **Troca de senha:** gera novo salt, nova AUK e reembrulha a mesma chave de conta. As chaves privadas, as de cofre e os itens não mudam.
- **Troca da chave de conta (revogação):**
  1. Gera uma chave de conta nova.
  2. Recifra as chaves privadas.
  3. Embrulha a chave nova só para os métodos cujas KEKs o usuário apresentou de novo (senha digitada, toque nas chaves FIDO2 que ficam).

  Um embrulho antigo, mesmo guardado por um atacante que ainda tenha o método revogado, abre só a chave de conta antiga, que não decifra as chaves privadas atuais. Métodos cuja KEK não foi apresentada precisam ser recadastrados.

## Conta comprometida (`recovery.rs`)

Gera nova Secret Key, salt, chave de conta e pares de chaves, e uma **declaração de troca de chave**:

```text
m = lp(account_id) | lp(geração nova, u32 BE) | lp(pk_antiga) | lp(pk_nova)
declaração = m, assinada (propósito account-key-change) pela chave de assinatura antiga e pela nova
```

Os clientes só aceitam as chaves novas se a chave antiga for a que eles já tinham registrado e as duas assinaturas conferirem. A rotação das chaves de cofre e o encerramento das sessões ficam com as camadas de cofre e de servidor.

## Atestação do certificado TLS (`server_identity.rs`, `net.rs`, servidor `identity.rs`)

```text
host = host do PUBLIC_URL (minúsculas, sem porta nem ponto final)
der  = certificado folha que o proxy (ATTEST_TLS_ADDR) apresenta com SNI = host
se der vale para host pelo SAN:  lista = [SHA-256(der), …até 5, vistos nos últimos 30 dias]
atestação = sign(server-tls-attestation, lista | issued_at)
```

- O servidor lê o certificado do próprio proxy e o assina com a chave de identidade. O cliente só aceita uma conexão cujo certificado esteja numa atestação válida, com no máximo 7 dias, da chave fixada. Ele confere isso antes de mandar qualquer credencial e, depois, no próprio handshake TLS.
- Só entra na lista o certificado que vale para o host público pelo SAN: nome DNS, IP ou curinga. O CN não conta. Um certificado com outro nome, como o padrão do Traefik quando o `DOMAIN` está errado, é descartado. O servidor registra o erro no log, e `/v1/identity` responde 503 `attestation_name_mismatch` enquanto não houver atestação.
- Depois de uma leitura que atestou, a próxima vem em 10 minutos. Sem isso, vem em 15 s nos primeiros 5 minutos e em 45 s depois. Assim, o certificado emitido pelo Let's Encrypt logo depois do deploy entra em segundos.
- O código do 503 chega por um canal ainda não verificado. O cliente usa esse código só para escolher uma de duas mensagens fixas ("mal configurado" ou "ainda preparando") e nunca mostra texto do servidor. Nada nesse caminho afrouxa a verificação.

## Higiene de memória

- Chaves e segredos ficam em tipos que zeram o conteúdo no `Drop` (`zeroize`). São eles: `SymmetricKey`, `SecretKey`, `AuthSecret`, `XWingSecretKey`, `SigningSecretKey` e `SharedSecret`.
- Nenhum desses tipos imprime o conteúdo em `Debug`, e há um teste para isso.
- Valores intermediários (saída do Argon2id, texto em claro decifrado, senha normalizada) ficam em `Zeroizing`.
- Senhas entram na API como `secrecy::SecretString`.
- A proteção do processo contra dumps e ptrace é feita pelo daemon (`vault-unlock`, task 6.2).
