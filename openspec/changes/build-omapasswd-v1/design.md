# Design

## Context

Projeto novo: o repositório tem apenas o `openspec/`. A motivação está em `proposal.md` (Why), e os requisitos estão nas specs desta mudança. Restrições que moldam o design:

- Uso pessoal, com poucas contas e poucos dispositivos. Simplicidade vale mais que escala.
- O desktop é só Omarchy/Linux e segue as convenções da skill `omarchy-app`: C++/Qt Quick, qmake6, tema e idioma ao vivo, pacote Arch.
- Mobile (Android/iOS) virá depois e precisa reaproveitar criptografia, modelo de dados e sync sem reescrita.
- Servidor em VPS/homelab, em Rust + PostgreSQL atrás de HTTPS, acessível de qualquer lugar.
- Estado desta máquina: Rust, Qt 6/qmake6, Docker, psql e pkexec presentes. O NetworkManager está ativo e o iwd inativo, mas o Omarchy usa iwd por padrão, então os dois precisam ser suportados.
- A configuração do Hyprland no Omarchy é em Lua (`~/.config/hypr/bindings.lua`, `o.bind(...)`). O bloqueio de tela é feito por `omarchy-system-lock`, que chama `omarchy-shell lock` e não emite o sinal `Lock` do logind.
- Este design incorpora uma revisão crítica independente. Os achados dela estão refletidos nas decisões abaixo.

## Goals / Non-Goals

**Goals:**
- Toda a lógica sensível (criptografia, modelo, sync, importadores, TOTP, passkeys, SSH) numa única biblioteca Rust, testável e reaproveitável pelo mobile via UniFFI.
- Uma única sessão destravada por usuário, servida a GUI, CLI, navegador e agente SSH por um processo local.
- Um servidor que só armazena e ordena: nenhuma decisão de segurança depende dele ser honesto, exceto disponibilidade e a ausência de fork (ver modelo de ameaça).
- Servidor simples: um binário, um banco, uma instância.

**Non-Goals:**
- Alta disponibilidade, réplicas, filas ou cache distribuído no servidor.
- Auditoria formal da criptografia na v1. O protocolo fica documentado para revisão futura.
- Detecção *contínua* de fork. O fork é detectado quando dois dispositivos da conta comparam as cabeças assinadas pelo servidor (pareamento por QR, rede local ou código manual), não a cada sync. Membros de outras contas num cofre compartilhado não comparam entre si na v1.
- Recuperação de conta sem Emergency Kit. Perder senha mestra e Secret Key significa perder os dados; o backup local automático, restaurável com o Kit, é a rede de segurança.
- Wi-Fi corporativo (802.1X) no backup de redes.
- Passkeys de celular (transporte híbrido) para destravar o cofre no Linux.

## Modelo de ameaça

| Adversário | Garantido | Não garantido |
|---|---|---|
| **Servidor passivo** (dump do banco, backups vazados) | Nenhum conteúdo, título, URL ou senha em claro. Ataque offline à senha é inviável sem a Secret Key. Pré-login não revela quais e-mails existem. | Metadados: e-mails, quantidade e tamanho aproximado dos itens, horários, grafo de compartilhamento. |
| **Servidor ativo/malicioso** | Não consegue injetar chaves de cofre, membros, permissões ou alterações de itens (tudo assinado e verificado no cliente). Rollback, reordenação e omissão dentro da cadeia já vista são detectados. Rebaixar a KDF é recusado. Um fork entre dispositivos da conta é detectado, com prova assinada, na próxima comparação fora do servidor. | Negar serviço. Manter um fork enquanto os dispositivos não comparam cabeças. Apagar a conta. Mentir que um gerente foi apagado, o que permite a autopromoção do membro mais antigo (ver Riscos). |
| **Impostor do servidor** (DNS, MITM, certificado emitido indevidamente) | Não autentica: a chave de identidade fixada estilo SSH precisa assinar o valor vinculado à sessão TLS. | — |
| **Malware com o mesmo UID** | Não lê a memória do daemon (não-dumpável, ptrace bloqueado). Não usa o CLI sem aprovação por sessão de terminal. Não assina SSH nem usa passkey sem confirmação visível. | Pode registrar teclas (keylogger) no Wayland via processos privilegiados, ler a área de transferência durante a janela de 90 segundos, ou falsificar a janela de aprovação. Linux sem sandbox não protege um usuário contra os próprios processos. |
| **Notebook roubado** (desligado ou travado) | O cache é só texto cifrado. Revogar o dispositivo corta o sync. O fluxo "conta comprometida" invalida a Secret Key roubada. | Com Secret Key e cache em mãos, o ladrão pode tentar adivinhar a senha mestra offline (Argon2id torna isso caro, não impossível). |
| **Site malicioso** | Não recebe credenciais de outro domínio, nem preenchimento em campos invisíveis ou encobertos, nem passkeys de outro RP ID. | Um subdomínio com XSS no mesmo eTLD+1 pode receber o login do domínio (configurável para host exato por item; cartão e TOTP já usam host exato por padrão). |
| **Extensão comprometida** | Só obtém itens da origem em que está, não lista nem exporta o cofre. | Os itens dos sites que o usuário visitar enquanto ela estiver comprometida. |

## Decisions

### D1. Layout do monorepo

```text
Cargo.toml                 workspace Rust
crates/core/               omapasswd-core: cripto, modelo, cache local, cliente de sync,
                           importadores, TOTP, passkeys, SSH, breach. Sem dependência de UI/SO.
crates/proto/              tipos da API HTTP e do IPC local (serde), compartilhados
crates/omapasswd/          binário `omapasswd`: CLI + `daemon` + `native-host` + `ssh setup`
crates/server/             binário `omapasswd-server`: API + `admin …`
crates/wifi-helper/        binário mínimo para iwd, executado via pkexec
desktop/                   app Qt (omapasswd.pro, src/, tests/), gera `omapasswd-gui`
extension/                 WebExtension em TypeScript (Chromium + Firefox)
pkgbuild/                  PKGBUILD, .desktop, ícone, units systemd, manifests NM, polkit
deploy/                    Dockerfile, compose.yaml, Caddyfile, backup, .env.example
docs/                      threat-model.md, crypto.md, sync.md, self-hosting.md
```

O desktop segue o formato da skill `omarchy-app` dentro de `desktop/` (src flat, `bin/build`, `bin/test`). O `bin/install` fica na raiz e empacota tudo.

*Alternativa considerada:* lógica em C++ dentro do app Qt, como os apps do Omarchy fazem. Foi descartada porque o mobile, o CLI, o native host e o servidor precisariam reimplementar a criptografia.

### D2. Modelo de processos: daemon local como dono da sessão

```text
 omapasswd-gui (Qt/QML) ─┐
 omapasswd (CLI) ────────┼─ JSON-RPC 2.0 / socket Unix ─┐
 omapasswd native-host ──┘   $XDG_RUNTIME_DIR/omapasswd/ │
   ▲ stdio (native messaging)                           ▼
 extensão do navegador                      omapasswd daemon (systemd --user)
                                              ├─ chaves em memória (mlock, MADV_DONTDUMP, zeroize)
 ssh / git ── ssh-agent.sock ───────────────▶ ├─ cache local SQLite (só texto cifrado)
                                              ├─ sync (HTTPS + SSE) ──▶ omapasswd-server ──▶ PostgreSQL
                                              └─ logind D-Bus, Hyprland IPC, NM D-Bus, wl-copy
```

- O daemon é ativado por socket (systemd user) e mantém as chaves só enquanto destravado.
- O acesso é autorizado por `SO_PEERCRED`: apenas o mesmo UID. O socket fica num diretório com modo 0700.
- **Proteção de memória (A5):** `prctl(PR_SET_DUMPABLE, 0)` logo na inicialização, que também bloqueia `/proc/<pid>/mem` e ptrace pelo mesmo UID, e `RLIMIT_CORE=0` (também `LimitCORE=0` na unit). Com o `systemd-coredump` e `fs.suid_dumpable=2` do Arch, os dois juntos impedem o core de ser gravado, conferido empiricamente. *`mlock` foi descartado na implementação:* as chaves ficam espalhadas pelo heap, e um `mlockall` travaria também os 128 MiB do Argon2id, acima do `RLIMIT_MEMLOCK` de 8 MiB de um serviço de usuário. O daemon detecta swap em disco (não zram) e o app avisa, recomendando zram ou swap cifrado. A GUI, ao travar, destrói os modelos QML com dados decifrados. Strings em `QString` não podem ser zeradas com garantia, e isso fica documentado.
- **Canais com escopo (A7):** cada conexão tem um papel, e cada papel tem uma lista fechada de métodos.
  - `gui`: completo.
  - `cli`: precisa de aprovação por sessão de terminal. A sessão é identificada por (SID do processo, TTY, `starttime` do líder de sessão em `/proc/<sid>/stat`), validade de 10 minutos sem uso, e revogada ao travar.
  - `native-host`: só sugerir, preencher, salvar e atualizar, gerar senha, passkey, destravar e travar, sempre com a origem passada pelo background da extensão.
  - `ssh-agent`: socket separado.
- **Prompts:** quando o daemon precisa de interação e não há GUI aberta, ele inicia `omapasswd-gui --prompt <id>` via `systemd-run --user --collect`, fora do cgroup do daemon. Reiniciar o daemon não mata a janela, e o processo herda o ambiente gráfico da sessão.
- **Ambiente gráfico:** o daemon depende de `WAYLAND_DISPLAY` importado no ambiente do systemd do usuário (o uwsm do Omarchy faz isso). Sem ele, a cópia para a área de transferência e os prompts falham com erro visível, sem degradar em silêncio.
- `omapasswd open` e `omapasswd quick` executam a GUI. O `.desktop` chama `omapasswd open`, e a GUI usa `setDesktopFileName("omapasswd")`. O acesso rápido usa um app id próprio, `omapasswd-quick`, para permitir uma window rule de flutuação.

*Alternativa:* a própria GUI ficar residente. Foi descartada porque o agente SSH e o CLI precisam funcionar com a janela fechada, e o Omarchy prefere apps de uma janela só.

### D3. Primitivas criptográficas

| Uso | Escolha |
|---|---|
| KDF de senha | Argon2id, 128 MiB, t=3, p=4 (parâmetros por conta; piso fixo no cliente: 64 MiB, t=2) |
| Derivações | HKDF-SHA256 com rótulos de domínio (`omapasswd/v1/<propósito>`) |
| AEAD | XChaCha20-Poly1305 (chave de 256 bits, nonce aleatório de 192 bits) |
| KEM de conta | X-Wing (X25519 + ML-KEM-768) |
| Assinatura de conta | composta Ed25519 + ML-DSA-65 (as duas precisam validar) |
| Transporte | TLS 1.3 via rustls/aws-lc-rs com X25519MLKEM768; Caddy no servidor |

**Bibliotecas:**
- `libcrux-ml-kem` (implementação formalmente verificada) e `libcrux-ml-dsa`, cuja verificação é parcial: fixar uma versão posterior à correção de saída dependente de plataforma.
- O X-Wing é montado sobre o libcrux e validado contra os vetores de teste do draft. O crate `x-wing` (RustCrypto), não auditado, serve só de referência cruzada nos testes.
- RustCrypto para `argon2`, `hkdf`, `chacha20poly1305`, `x25519-dalek`, `ed25519-dalek` e `p256`, além de `zeroize`/`secrecy`.
- KATs do NIST e da RFC fazem parte das tasks.

Os dados simétricos com chave de 256 bits já resistem a ataques quânticos. O risco do "guarde agora, decifre depois" está nas chaves assimétricas, usadas no compartilhamento e no TLS, por isso a parte híbrida fica lá. O ML-DSA na assinatura protege a autenticidade futura do log, por exemplo quando um dispositivo novo verifica registros antigos depois que existirem computadores quânticos.

**Envelope (L2):** todo envelope, embrulho e registro assinado leva `versão | propósito | account_id ou vault_id | ids relevantes` no AAD ou na mensagem assinada. Os propósitos são distintos: `item`, `attachment`, `vault-key-grant`, `epoch-chain`, `account-key`, `private-keys`, `unlock-method`, `backup`, `device-link`, `server-tls-attestation`, `server-head`, `server-key-rotation`, `device-key`, `lan-compare`.

### D4. Hierarquia de chaves

```text
senha mestra ─Argon2id(salt)─▶ k_pw ─┐
Secret Key (128 bits, A3-XXXXXX-…) ──┴─HKDF─▶ AUK ─────────────┐
                                     └─HKDF─▶ auth_secret ──▶ servidor guarda Argon2id(auth_secret)
                                                               ▼
FIDO2 hmac-secret ─HKDF─▶ KEK_fido ──────────────▶ embrulha  CHAVE DE CONTA (aleatória, 256 bits)
desbloqueio rápido ─ chave efêmera em memória ──▶ embrulha        │
                                                                  ▼ AEAD
                                    chaves privadas da conta (X-Wing + Ed25519/ML-DSA)
chave pública X-Wing ──encapsula (entrega assinada)──▶ chave de cofre (por cofre e por época)
chave de cofre ──AEAD──▶ itens, anexos, nome do cofre
```

- **Chave de conta intermediária (A3):** AUK, FIDO2 e desbloqueio rápido embrulham uma chave de conta aleatória. Para revogar um método, o cliente gera uma nova chave de conta, recifra as chaves privadas e reembrulha só para os métodos restantes. As chaves de cofre não mudam: nenhum dos métodos dava acesso direto a elas sem a chave de conta, e a chave de conta antiga já não decifra as chaves privadas novas.
- Cada item é cifrado com a chave do cofre. O AAD inclui `versão | vault_id | item_id | época`, e o texto em claro (JSON) é preenchido até múltiplos de 256 bytes.
- **Login no servidor:** o cliente envia `auth_secret` por TLS. O servidor compara com o verificador Argon2id e emite um token de sessão opaco (guardado com hash e rotacionado). O `auth_secret` não deriva a AUK, e a Secret Key no meio impede ataque offline mesmo com o verificador vazado. *Alternativa:* OPAQUE/SRP, descartada por complexidade. O método de autenticação é versionado, então dá para migrar depois.
- **Pré-login (L1):** para e-mails inexistentes, o servidor devolve `salt = HMAC(segredo_do_servidor, e-mail)` e os parâmetros padrão, com o mesmo formato e tempo de resposta.
- **Troca de senha (M1):** gera novo salt e nova AUK, reembrulha a chave de conta e troca o verificador. Os outros dispositivos recebem pelo sync o novo embrulho e travam. Um dispositivo offline continua aceitando a senha antiga até sincronizar, e isso fica documentado.
- **Conta comprometida (M1):** gera nova Secret Key, nova chave de conta e novos pares de chaves. Publica as chaves públicas novas, com registro assinado pela chave antiga e pela nova. Rotaciona a época de todos os cofres que a conta gerencia, encerra todas as outras sessões e emite um novo Emergency Kit. Nos cofres em que a conta não é gerente, o app pede ao gerente uma rotação. Backups automáticos antigos continuam exigindo o Emergency Kit antigo, e o app avisa.
- **Secret Key no dispositivo (M2):** fica em `~/.local/share/omapasswd/<conta>/device.json` (modo 0600). O app grava um `CACHEDIR.TAG` e documenta que essa pasta deve ser excluída de backups do home. Selar a Secret Key no TPM fica para depois.
- **Inclusão por QR (accounts):** o dispositivo já logado gera um par X25519 + ML-KEM efêmero e mostra num QR o endereço do servidor, um id de pareamento e a chave pública. O dispositivo novo encapsula para essa chave e envia pelo servidor (que só repassa). O logado responde com a Secret Key cifrada e só então o novo pede a senha mestra. O código de pareamento expira em 5 minutos e só pode ser usado uma vez.
- **Identidade do servidor estilo SSH (M12):** detalhada em D6. A chave pública fixada fica em `device.json`, sincronizada como dado da conta, e sua impressão digital é impressa no Emergency Kit.
- **Chaves de dispositivo:** cada dispositivo gera um par de assinatura Ed25519 + ML-DSA no registro. A chave pública é certificada por um registro assinado pela conta, sincronizado, e revogada junto com o dispositivo. Ela autentica a comparação na rede local (D15).

### D5. Desbloqueio por FIDO2 e desbloqueio rápido

- **FIDO2 (M7):** o daemon usa a **libfido2** (FFI) para chaves USB e NFC. A credencial é criada com `hmac-secret` e UV obrigatório (PIN ou biometria), e o UV é sempre pedido no uso, porque o hmac-secret produz saídas diferentes com e sem UV. A saída passa por HKDF e vira a KEK, que embrulha a chave de conta. O método de desbloqueio (id da credencial, salt e embrulho) é sincronizado pelo servidor. A Secret Key continua necessária no primeiro acesso de cada dispositivo. A regra dos 14 dias para exigir a senha mestra é controlada por dispositivo. O transporte híbrido (celular) fica fora; a `libwebauthn` é candidata para o futuro.
- **Segundo fator no servidor:** o mesmo credencial FIDO2 pode ser exigido para registrar dispositivos novos. O cliente nativo monta o `clientDataJSON` com a origem sintética `https://<host-do-servidor>`, e o servidor configura o `webauthn-rs` com essa origem e com o host como RP ID. A extensão não participa desse fluxo.
- **Desbloqueio rápido:** ao destravar com a senha ou o FIDO2, o daemon embrulha a chave de conta com uma chave aleatória que fica só na memória dele (protegida como as outras chaves) e expira em 12 horas. Destravar rápido significa autenticar pelo polkit (action `dev.omapasswd.unlock`, `auth_self`, que aceita senha do usuário ou digital via fprintd) e desembrulhar. Reiniciar o daemon descarta a chave efêmera.

### D6. Servidor

- **Stack:** `axum` + `tokio-postgres`/`deadpool-postgres` (PostgreSQL 17, migrações SQL embutidas no binário e aplicadas por um executor próprio com tabela de versão) + `tower-governor` + `tracing`. Os logs nunca registram corpos de requisição nem tokens. *O `sqlx` foi descartado na implementação:* ele arrasta o `sqlx-sqlite` como dependência opcional, e o `libsqlite3-sys` dele conflita (`links = "sqlite3"`) com o do `rusqlite` usado no cache local do `core`.
- **Tabelas:** `accounts` (e-mail, parâmetros da KDF, verificador, chaves públicas, embrulhos da chave de conta e das privadas), `devices`, `sessions`, `invites`, `unlock_methods`, `pairings`, `vaults`, `vault_log` (log de membros e épocas), `vault_grants` (entregas assinadas por membro e época), `item_log` (seq, hash, autor, assinatura, texto cifrado), `checkpoints`, `attachments` (`bytea`, até 50 MB).
- **Limites (M4):** `DefaultBodyLimit` de 51 MB só na rota de anexos; as outras mantêm 2 MB.
- **Rate limit (M3):** `SmartIpKeyExtractor` confiando apenas no IP do container do Caddy (`X-Forwarded-For` só é lido quando o par TCP é o proxy). Os limites por IP valem para login, cadastro, convite e pré-login. Por conta, só um atraso progressivo (até 5 segundos), sem bloqueio.
- **Versões:** `GET /v1/info` informa a versão do servidor, os protocolos aceitos e a versão mínima de cliente.
- **Chave de identidade (estilo SSH):**
  - Par Ed25519 + ML-DSA-65 gerado na primeira execução, em `/data/identity.key` (volume, modo 0600). Os comandos `omapasswd-server admin identity show` (impressão digital para conferir no primeiro acesso) e `identity rotate` (nova chave mais um registro de troca assinado pela antiga, publicado em `/v1/info`).
  - **Atestação do certificado TLS:** o TLS termina no Caddy, então o servidor não enxerga a sessão do cliente e não pode assinar o *TLS exporter* (ideia descartada na implementação). Em vez disso, a cada 10 minutos o servidor se conecta ao próprio `PUBLIC_URL`, lê o certificado folha que o proxy apresenta e publica em `GET /v1/identity` uma atestação assinada `(SHA-256 dos certificados vistos recentemente, horário)`. O cliente captura o certificado da própria conexão e só segue (antes de enviar qualquer credencial) se o hash dele estiver numa atestação recente (menos de 7 dias) assinada pela chave fixada. Um intermediário com outro certificado, mesmo emitido por uma CA confiável, não consegue atestação. Funciona com qualquer proxy, e as renovações do certificado entram na próxima atestação.
  - **Certificado TLS:** com certificado público (Let's Encrypt), a validação normal da CA continua valendo, e a atestação vem em seguida. Com certificado autoassinado, o cliente aceita só se o certificado estiver atestado pela chave fixada, ou no primeiro acesso com a confirmação da impressão digital. Isso substitui a fixação de CA da versão anterior do plano.
- **Cabeças assinadas:** cada resposta de `GET /v1/vaults/{id}/log` inclui `server_head = assinatura(vault_id | log | seq | hash | horário)`. O cliente guarda a cabeça assinada mais recente de cada cofre.
- **Notificações:** endpoint SSE `/v1/events`, alimentado por um `tokio::broadcast` em processo. Os clientes caem para consulta a cada 5 minutos se o SSE cair.
- **Administração:** `omapasswd-server admin invite create --ttl 7d`, `invite revoke`, `account list|disable|delete`, executados com `docker compose exec`.
- **Deploy:** `deploy/compose.yaml` com `server`, `postgres`, `caddy` e `backup` (container com `pg_dump` diário, retenção de 14 dias num volume, e um script de restauração testado). O Caddy faz TLS automático, e a troca híbrida PQ já vem ativa. Para homelab, `docs/self-hosting.md` cobre o desafio DNS, o certificado autoassinado com a chave de identidade fixada e como migrar para outro servidor (restaurar o `pg_dump`, ou recriar a partir do backup local de um dispositivo).

### D7. Logs assinados: itens, membros e épocas

Cada cofre tem dois logs encadeados, os dois verificados no cliente.

**Log de membros (`vault_log`):**
- A primeira entrada é a criação do cofre, assinada pelo criador.
- Cada entrada seguinte (`add_member`, `remove_member`, `set_permission`, `rotate_epoch`, `promote_on_orphan`) é assinada por quem tinha permissão de gerenciar no estado anterior e contém `hash_anterior`.
- O cliente reconstrói, localmente, o conjunto de membros e permissões e a época vigente.
- **Entregas (C1):** cada `vault_grant` contém `(vault_id, época, destinatário, concedente, encapsulamento X-Wing)`, assinado pelo concedente. O cliente só aceita a chave de uma época se a entrada `rotate_epoch` correspondente estiver no log verificado e a entrega vier de quem era gerente. Isso vale também para o cofre Pessoal, que é um cofre de um membro só.
- **Cadeia de épocas (M5):** a chave da época N cifra a chave da época N-1 (`epoch-chain`), guardada no `vault_log`. Um membro novo recebe só a entrega da época vigente e desce a cadeia.
- **Cofre órfão (L10):** quando o log não tem mais gerente ativo, porque o servidor reporta a conta como apagada, o membro de escrita mais antigo assina `promote_on_orphan`. Os demais clientes aceitam a entrada só se não houver gerente ativo segundo o próprio log, e a atenuação para o risco do servidor mentir está em Riscos.

**Log de itens (`item_log`):**
- Cada entrada contém `(vault_id, seq, hash_anterior, item_id, rev, época, hash_do_texto_cifrado)` e é assinada pelo autor (A2).
- O servidor só aceita a entrada cujo `seq` seja a cabeça atual + 1 e cujo `hash_anterior` seja a cabeça. Caso contrário, responde 409 com a cabeça atual, e o cliente refaz o merge do item se precisar, reassina e reenvia.
- **Verificação no cliente:** assinatura válida, autor com escrita naquela época segundo o `vault_log`, época não encerrada antes da posição da entrada (rejeita ex-membro, A1) e cadeia contínua desde o último `(seq, hash)` conhecido.
- **Omissão:** o cliente guarda os `seq` das próprias entradas confirmadas e verifica que elas aparecem na cadeia.
- **Pull:** `GET /v1/vaults/{id}/log?since=<seq>`, para os dois logs.
- **Merge:** em três vias por campo (base, local, remoto), com a base guardada no cache. Quando o mesmo campo mudou dos dois lados, vence o timestamp mais recente, a outra versão vai para o histórico e o item recebe `conflict_resolved`. Roda no `core`.
- **Checkpoints e limpeza (A2, M6):**
  - Um cliente com escrita publica, a cada 500 entradas, um checkpoint assinado `(vault_id, seq, hash, hash_do_estado)`.
  - O job diário do servidor apaga entradas do `item_log` anteriores ao checkpoint mais recente só quando elas são revisões além das 50 mais recentes de cada item ou tombstones com mais de 30 dias. Revisões marcadas `conflict_resolved` ficam por 90 dias.
  - Um dispositivo novo verifica a partir do checkpoint.
  - O `vault_log` (membros) nunca é podado.
- **Fork:** as cabeças assinadas pelo servidor tornam a bifurcação provável. Dois dispositivos que comparam cabeças (D15) conseguem distinguir três casos:
  - mesma sequência com hash diferente é fork;
  - sequências diferentes: quem tem a maior envia as entradas intermediárias, e o outro verifica que elas estendem a sua cabeça; se não estendem, é fork;
  - as cabeças coincidem ou se estendem: tudo consistente.

  Detectado o fork, o cofre é congelado para sync nos dois dispositivos e o alerta guarda as duas cabeças assinadas como prova. A recuperação é manual: restaurar a partir do dispositivo confiável num servidor confiável.
- **Movimentação entre cofres:** é uma entrada nova no cofre de destino, sem histórico, mais um tombstone no de origem.

### D8. App desktop (Qt/QML)

- Segue a skill `omarchy-app`: `QGuiApplication`, Material Dark, `Theme` e `Translator` dos templates, `Shortcut` com `Qt.ApplicationShortcut`, `theme.radius` e seletor de arquivos via portal (padrão do Omacut) para importar, exportar e anexar.
- **Telas:**
  - onboarding: cadastro por convite, login completo e login por QR de outro dispositivo, com confirmação da impressão digital do servidor no primeiro acesso;
  - desbloqueio: senha, FIDO2 e rápido;
  - janela principal em três colunas, editor de item por tipo, configurações e Watchtower;
  - Wi-Fi, importação, backups, "Integridade", aprovação de terminal, aprovação SSH e Emergency Kit (PDF com `QPdfWriter` e QR da Secret Key);
  - acesso rápido.
- **Área de transferência:** passa pelo daemon usando `wl-copy --sensitive` (flag disponível no wl-clipboard 2.3) e `wl-copy --clear`, e não pelo `QClipboard`, que perde o conteúdo quando a janela fecha no Wayland. O daemon confere com `wl-paste` se o conteúdo ainda é o segredo antes de limpar. Ctrl+C com texto selecionado num campo copia o texto.
- **Bloqueio de tela do Omarchy (A4):**
  - O daemon assina o socket de eventos do Hyprland (`.socket2.sock`) e, a cada evento e também a cada 2 segundos enquanto destravado, consulta `hyprctl -j monitors`. Se algum monitor tiver `LOCK` em `solitaryBlockedBy`, o daemon trava. É o mesmo critério do `omarchy-hyprland-session-locked`.
  - Além disso, deixar pronto um hook para um evento `lock` do Omarchy (`omarchy-hook lock` em `omarchy-system-lock`, onde já existe o tratamento especial do 1Password). O evento ainda não existe e a proposta upstream ficou fora do escopo. O Omarchy só procura hooks em `~/.config/omarchy/hooks/`, onde o pacote não grava: o pacote entrega o hook em `/usr/share/omapasswd/omarchy/lock-hook` (executa `omapasswd lock` em segundo plano, só com o serviço ativo) e o README mostra o link para `~/.config/omarchy/hooks/lock.d/`, seguindo a regra de o app não alterar a configuração do Omarchy.
  - `PrepareForSleep` e `Lock` do logind continuam sendo observados.
  - Se nem o Hyprland nem o hook estiverem disponíveis, as configurações mostram "travar com a tela: inativo".
- **Atalho global (M11):** o app não altera a configuração do Omarchy. O README e a tela de boas-vindas mostram a linha pronta para `~/.config/hypr/bindings.lua`, com uma tecla livre verificada contra os binds padrão (`SUPER + SHIFT + P` já é do Google Photos), e a window rule de flutuação para `omapasswd-quick`.
- **Captura de QR:** `grim -g "$(slurp)"` gera a imagem, e o daemon decodifica com `rqrr`. Se faltar alguma ferramenta, a janela avisa.
- **Testes:** Qt Test com um cliente de daemon falso injetado, e o harness offscreen da skill para as telas.

### D9. Extensão de navegador

- TypeScript + esbuild + `webextension-polyfill`, Manifest V3. O build diverge onde precisa: service worker no Chromium, `background.scripts` (event page) no Firefox. Ele gera `dist/chromium` e `dist/firefox`.
- **Native messaging:** a porta `connectNative("dev.omapasswd")` mantém o background vivo. O host é `omapasswd native-host`, que abre uma conexão de papel `native-host` no daemon (lista fechada de métodos, D2). Os manifests do host fixam o ID da extensão. Navegadores em Flatpak ou Snap não executam o host, e o popup mostra essa causa quando detecta o caminho do perfil típico de Flatpak.
- **Correspondência de domínio no daemon:** a extensão envia a URL do frame (tirada de `sender`), e o daemon decide com a Public Suffix List embutida. Cartões e TOTP usam host exato por padrão. HTTP só é aceito com a opção do item.
- **Anti-clickjacking (A6):**
  - O menu inline é um iframe da extensão, e antes de agir o content script verifica a visibilidade real do campo e do iframe: opacidade efetiva da cadeia de ancestrais, `elementsFromPoint` no centro do elemento, `IntersectionObserver` v2 com `trackVisibility` onde houver, e `checkVisibility()`.
  - O menu é inserido no top layer, via `popover`, para não ser encoberto por `z-index`.
  - Cartão, TOTP e passkey pedem confirmação no popup ou numa janela da extensão (`chrome.windows.create` com tipo popup), fora do alcance da página.
- **Detecção de formulários:** heurísticas por `autocomplete`, tipo e nome dos campos. Para salvar e atualizar, o envio é detectado por submit, por clique no botão principal e por navegação logo após preencher o campo de senha.
- **Distribuição e atualização:** no Firefox, assinatura "unlisted" no AMO, com `update_url` apontando para um `updates.json` publicado nas releases do GitHub. No Chromium e no Brave, a extensão descompactada fica em `/usr/share/omapasswd/extension/chromium` e é atualizada pelo pacote (o navegador recarrega ao reiniciar), com o aviso de modo desenvolvedor documentado.

### D10. Provedor de passkeys

- Um script no MAIN world substitui `navigator.credentials.create/get` e `PublicKeyCredential.isConditionalMediationAvailable`, repassando ao content script, depois ao background e depois ao daemon.
- **Confirmação dentro da página (M8):** a confirmação aparece na própria aba, como elemento no top layer, com a checagem de visibilidade de D9. Assim a aba não perde o foco e o fallback para `navigator.credentials` original continua válido.
- **Montagem da resposta:** o background monta o `clientDataJSON` com a origem real do frame, `crossOrigin` e `topOrigin` para iframes. Ele valida o RP ID contra a origem e contra a PSL (o RP ID não pode ser sufixo público) e respeita a Permissions Policy (`publickey-credentials-get/create`, conferida pelo content script via `document.featurePolicy`/`permissionsPolicy`).
- O daemon gera a chave (P-256 ou Ed25519), monta `authenticatorData` (UP, BE e BS, contador 0, AAGUID próprio), usa atestação `none` e codifica em CBOR (`ciborium`).
- **UV:** só com desbloqueio completo nos últimos 5 minutos. Se o site exigir UV e o desbloqueio for mais antigo, a extensão pede reverificação (senha, FIDO2 ou rápido) antes de assinar.

### D11. Agente SSH

- Usa `ssh-agent-lib` e `ssh-key` no daemon, com o socket em `$XDG_RUNTIME_DIR/omapasswd/ssh-agent.sock`.
- **Processo solicitante:** identificado por `SO_PEERCRED` (pid) + `starttime` de `/proc/<pid>/stat` (resistente à reutilização de PID), e pela cadeia de pais até o líder de sessão, que é o terminal.
- **`session-bind@openssh.com` (M10):** o agente implementa a extensão (OpenSSH 8.9+), que informa a chave do host de destino e se o pedido é encaminhado. O host aparece na confirmação, por nome conhecido via `known_hosts` ou pela impressão digital. Pedidos encaminhados são recusados, a não ser que a chave tenha "permitir encaminhamento", e mesmo então pedem confirmação a cada uso.
- **Escopo da aprovação lembrada:** (chave, host de destino, sessão de terminal), até o cofre travar.
- Só as chaves marcadas "usar no agente" são expostas, o que evita estourar o `MaxAuthTries`.

### D12. Wi-Fi

- **NetworkManager:** via D-Bus (`zbus`), com `Settings.ListConnections`, `GetSettings`, `GetSecrets("802-11-wireless-security")` e `AddConnection`, com o polkit pedindo autorização quando preciso. Conexões com `psk-flags` de agente (senha no chaveiro do usuário) aparecem como "senha não disponível".
- **iwd:** os perfis ficam em `/var/lib/iwd/`. O `omapasswd-wifi-helper` roda via `pkexec` com uma action polkit própria e:
  - só lista, lê e grava `.psk`/`.open`;
  - codifica o nome do arquivo no formato do iwd (SSID alfanumérico simples direto, qualquer outro como `=<hex>`);
  - na gravação, aceita só as chaves `Passphrase`, `PreSharedKey`, `Hidden` e `AutoConnect` nas seções `[Security]` e `[Settings]`, rejeitando todo o resto.
  - O iwd detecta os perfis novos sozinho.

### D13. Breach check, importação, exportação e backup

- **HIBP:** `GET https://api.pwnedpasswords.com/range/{prefixo}` com `Add-Padding: true`, feito pelo daemon, com cache cifrado por prefixo por 7 dias. A força das senhas é estimada com `zxcvbn`.
- **Importadores no `core`:** `.1pux`, CSV do Apple Senhas, JSON do Bitwarden e CSV genérico com mapeamento de colunas.
- **Exportação `.opwbackup`:** um tar com JSON + anexos, cifrado com chave Argon2id de uma senha escolhida (XChaCha20-Poly1305 STREAM, blocos de 64 KiB). A gravação é atômica.
- **Backup automático (M9):** usa o mesmo formato, mas a chave vem do Emergency Kit: `HKDF(Argon2id(senha, salt_do_backup), Secret Key)`, com o salt no cabeçalho, porque restaurar sem servidor exige derivar sem nada além do Kit. Roda semanalmente no daemon (precisa estar destravado; se não estiver na hora, roda no próximo desbloqueio), em `~/.local/share/omapasswd/backups/` ou numa pasta escolhida, com as 8 últimas cópias. Inclui um botão "Verificar backup".

### D15. Comparação de cabeças na rede local

- **Descoberta:** DNS-SD via avahi (que já roda no Omarchy), serviço `_omapasswd._tcp`, porta fixa 47630/tcp. O anúncio não leva e-mail nem nome. O registro TXT contém só `tag = HMAC(chave_de_descoberta_da_conta, janela_de_10_min)[..8]`, em que a chave de descoberta é derivada da chave de conta. Só dispositivos da mesma conta reconhecem o tag, e o identificador muda a cada 10 minutos.
- **Canal:** conexão TCP com handshake efêmero X25519 + ML-KEM-768, transcript assinado pelas duas chaves de dispositivo (D4), cada uma verificada contra o certificado da conta e a lista de revogação sincronizada. Depois, AEAD. Nenhuma senha nem chave de cofre trafega: só cabeças assinadas e, quando preciso, entradas do log (já cifradas e assinadas).
- **Quando:** ao descobrir um par, depois de cada sync bem-sucedido (com limite de uma vez a cada 15 minutos por par) e sob demanda em "Integridade". O pareamento por QR (D4) faz a mesma comparação no fim.
- **Firewall:** o Omarchy ativa o ufw, que bloqueia conexões de entrada. O app nunca altera o firewall. Ele detecta a falha (nenhum par alcançável apesar de anúncios vistos, ou `ufw status` legível) e mostra o comando `sudo ufw allow from <rede local> to any port 47630 proto tcp comment omapasswd`. Também é possível desativar a comparação na rede local nas configurações.
- **Mobile:** a mesma comparação roda no celular, que pela rede local de casa vira o comparador mais frequente do desktop.

*Alternativas consideradas:*
- **Gossip pelo próprio servidor**, com cada cliente incluindo nas próprias entradas a última cabeça que viu: não detecta um fork mantido para sempre, porque o servidor nunca mostra a entrada de um ramo para o outro.
- **Log público de transparência ou testemunha externa:** é infraestrutura demais para uso pessoal.

### D14. Versões, atualizações e prontidão para mobile

- **Formatos:** todo envelope tem byte de versão; o esquema dos itens tem `schema_version` e migrações no `core`; o cache SQLite tem migrações próprias; a API tem prefixo `/v1` e anuncia a versão mínima de cliente.
- **Atualização do desktop:** um repositório pacman próprio, publicado nas releases do GitHub e assinado com GPG, com a linha para `/etc/pacman.conf` documentada. O `bin/install` serve para desenvolvimento.
- **Mobile:** o `omapasswd-core` expõe uma fachada sem tipos de SO. O daemon é só um adaptador. Na etapa mobile, entra um crate `crates/ffi` com UniFFI. A Secret Key e a chave de conta ficam no Android Keystore e no iOS Secure Enclave/Keychain, atrás de biometria, e o pareamento por QR (D4) é o onboarding padrão do celular. Isso fica registrado aqui para que o formato de `device.json` e o pareamento não precisem mudar depois.

## Risks / Trade-offs

- [Protocolo criptográfico próprio, sem auditoria] → Usar só construções padrão e bibliotecas verificadas, KATs nos testes, documentar o protocolo em `docs/crypto.md` e o modelo de ameaça em `docs/threat-model.md`, e versionar todo envelope.
- [Complexidade dos logs assinados de membros e itens] → Concentrada no `core`, com testes de servidor adversário (injetar época, membro, rollback e omissão) como critério de aceitação.
- [O servidor pode mentir que o gerente foi apagado e assim permitir a autopromoção do membro mais antigo] → Esse membro já tem escrita e a chave do cofre, então o ganho é só poder convidar ou remover. A promoção aparece em destaque para todos os membros, e o gerente original, se ainda existir, vê a entrada e pode revertê-la.
- [Fork só é detectado quando dispositivos comparam cabeças; conta com um único dispositivo nunca compara] → Comparação automática na rede local, comparação no pareamento por QR e alerta após 30 dias sem comparação. Com um dispositivo só, "Integridade" mostra que a detecção de fork está indisponível.
- [A porta da rede local amplia a superfície de ataque] → Ela só aceita pares autenticados por chave de dispositivo da mesma conta, só troca dados já públicos para o servidor (cabeças e entradas cifradas), a liberação no firewall é restrita à rede local e a comparação pode ser desativada.
- [Perda ou vazamento da chave de identidade do servidor] → A chave fica no volume de dados, incluída no backup do servidor. Se ela vazar, o atacante consegue se passar pelo servidor, mas não ler nem forjar dados, que continuam protegidos pelas assinaturas dos clientes. A troca é feita com `identity rotate`. Se ela for perdida sem backup, os clientes precisam fixar a nova manualmente, conferindo a impressão digital.
- [Malware com o mesmo UID] → Aprovação por terminal, confirmações visíveis, memória não-dumpável, bloqueio agressivo. É o teto possível no Linux sem sandbox, e está documentado no modelo de ameaça.
- [A detecção do lock do Omarchy depende de um detalhe do `hyprctl` (`solitaryBlockedBy`)] → É o mesmo critério que o próprio Omarchy usa. Além disso, deixar pronto o hook para um evento `lock` e mostrar na UI quando a integração estiver inativa.
- [O shim de WebAuthn pode quebrar em alguns sites] → Sempre existe "Usar outro dispositivo", há testes contra uma página RP local e o teste manual em sites reais está nas tasks.
- [O servidor vê metadados] → Aceito para uso pessoal. O preenchimento até 256 bytes reduz o vazamento de tamanho.
- [Merge com "o mais recente vence" depende do relógio] → O perdedor nunca é descartado e fica pelo menos 90 dias. O alerta de desvio de relógio ajuda.
- [Backups antigos exigem o Emergency Kit da época em que foram feitos] → O app avisa ao rodar o fluxo de conta comprometida e sugere guardar o Kit antigo até os backups antigos expirarem.
- [Escopo grande para um projeto pessoal] → Fatias verticais: o núcleo, o servidor, o sync, o daemon, o CLI e o desktop básico já entregam um gerenciador utilizável antes da extensão, das passkeys, do SSH e do Wi-Fi.

## Migration Plan

Não há dados existentes. Ordem de implantação:

1. Subir `deploy/compose.yaml` na VPS ou no homelab, com domínio e TLS (ou certificado autoassinado). Anotar a impressão digital de `admin identity show`. Confirmar que o container de backup grava o `pg_dump` diário.
2. `docker compose exec server omapasswd-server admin invite create`.
3. Instalar o pacote no desktop, criar a conta com o convite e guardar o Emergency Kit.
4. Importar os dados do 1Password, do Apple Senhas e do Bitwarden. Conferir e apagar as exportações em claro.
5. Adicionar os outros dispositivos por QR.

**Rollback:** como o projeto é novo, voltar atrás significa manter o gerenciador atual em paralelo até confiar no omapasswd. O `.opwbackup`, o backup automático e o JSON exportado garantem saída a qualquer momento. As migrações do banco são só para frente, e o `pg_dump` diário é o rollback do servidor.

## Open Questions

- Distribuição da extensão no Chrome: publicar como "não listada" na Chrome Web Store (taxa única) ou ficar no modo desenvolvedor/Brave. Não muda o código.
- Domínio e método de TLS do homelab (HTTP-01, desafio DNS ou autoassinado com a chave de identidade). Isso afeta só a documentação de deploy.
- Ícone e identidade visual do app.
