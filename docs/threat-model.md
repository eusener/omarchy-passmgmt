# Modelo de ameaça do omapasswd

Este documento diz, para cada adversário, o que o omapasswd garante e o que não garante. Cada garantia aponta para o requisito de spec que a sustenta (`openspec/changes/build-omapasswd-v1/specs/<capability>/spec.md`, "Requirement: …"). Uma garantia sem requisito é um bug neste documento.

## Ativos

- Conteúdo dos itens: senhas, notas, cartões, anexos, segredos TOTP, chaves SSH, passkeys, senhas Wi-Fi.
- Segredos da conta: senha mestra, Secret Key, chave de conta, chaves privadas da conta, chaves de cofre.
- Integridade: quem pode ler, escrever e gerenciar cada cofre, e o histórico de alterações.

## Adversários

### Servidor passivo
Dump do banco, backup vazado, operador curioso.

**Garantido**
- Nenhum conteúdo, título, URL ou senha em claro. → `vault-crypto`: *Criptografia de ponta a ponta zero-knowledge*; *Cifra simétrica autenticada de 256 bits*.
- Ataque offline à senha mestra é inviável sem a Secret Key. → `vault-crypto`: *Derivação da chave de conta em dois segredos*; `accounts`: *Autenticação sem revelar segredos ao servidor*.
- O pré-login não revela quais e-mails têm conta. → `accounts`: *Pré-login sem enumeração de contas*.
- Dados capturados hoje continuam protegidos contra computadores quânticos. → `vault-crypto`: *Chaves de conta híbridas pós-quânticas*; *Transporte com troca de chaves pós-quântica*.

**Não garantido**
- Metadados: e-mails, quantidade e tamanho aproximado dos itens (há preenchimento até 256 bytes), horários e grafo de compartilhamento.

### Servidor ativo ou malicioso
Servidor comprometido que altera respostas.

**Garantido**
- Não injeta chaves de cofre, membros nem permissões. → `vault-sharing`: *Log de membros assinado*; *Entrega de chave autenticada*.
- Não faz um cliente aceitar escrita de membro somente leitura ou de ex-membro. → `vault-sharing`: *Permissões por membro*; *Remoção de membro com rotação de chave*.
- Rollback, reordenação e omissão dentro da cadeia já vista são detectados. → `sync`: *Integridade do estado do cofre*.
- Um fork entre dispositivos da conta é detectado, com prova assinada, na próxima comparação fora do servidor. → `sync`: *Cabeças do log assinadas pelo servidor*; *Detecção de bifurcação entre dispositivos*.
- Não rebaixa os parâmetros da KDF. → `vault-crypto`: *Formatos versionados e piso de parâmetros*.

**Não garantido**
- Disponibilidade: o servidor pode negar serviço ou apagar a conta. O backup local continua restaurável. → `data-import`: *Backup local automático*.
- Manter um fork enquanto os dispositivos não comparam cabeças. → `sync`: *Limite declarado da detecção de bifurcação*.
- Mentir que o único gerente de um cofre foi apagado, o que permite a autopromoção do membro mais antigo (que já tem escrita). → `vault-sharing`: *Cofre sem gerente*.

### Impostor do servidor
DNS sequestrado, MITM, certificado emitido indevidamente.

**Garantido**
- Não autentica como o servidor, porque precisa provar a posse da chave de identidade fixada, vinculada à sessão TLS. → `vault-crypto`: *Chave de identidade do servidor*; *Certificado TLS autoassinado no homelab*.

### Malware com o mesmo UID
Processo malicioso rodando como o usuário (pacote npm, extensão do editor, agente de IA).

**Garantido**
- Não lê a memória do processo do cofre nem obtém um core dump dele. → `vault-unlock`: *Proteção da memória*.
- Não usa o CLI sem aprovação na GUI por sessão de terminal. → `cli`: *Autorização por sessão de terminal*.
- Não assina SSH nem usa passkeys sem confirmação visível. → `ssh-agent`: *Confirmação de uso*; `passkey-provider`: *Verificação do usuário*.
- Processos de outros usuários do sistema não acessam a sessão. → `vault-unlock`: *Sessão local compartilhada*.

**Não garantido**
- Captura de teclas por processos privilegiados, leitura da área de transferência durante os 90 segundos e falsificação da janela de aprovação. O Linux sem sandbox não protege um usuário contra os próprios processos.

### Notebook roubado
Desligado ou travado.

**Garantido**
- O cache local é só texto cifrado, e o cofre está travado. → `vault-unlock`: *Bloqueio automático*.
- Revogar o dispositivo corta o sync, e o fluxo de conta comprometida invalida a Secret Key roubada. → `accounts`: *Dispositivos autorizados*; `vault-crypto`: *Recuperação de conta comprometida*.

**Não garantido**
- Com a Secret Key e o cache, o ladrão pode tentar adivinhar a senha mestra offline. O Argon2id torna isso caro, não impossível.

### Site malicioso

**Garantido**
- Não recebe credenciais de outro domínio. → `browser-extension`: *Preenchimento por correspondência de domínio*.
- Não consegue preenchimento por clickjacking nem em campos invisíveis. → `browser-extension`: *Proteção contra clickjacking*.
- Não usa passkeys de outro RP ID. → `passkey-provider`: *Vínculo com a origem*.

**Não garantido**
- Um subdomínio com XSS dentro do mesmo domínio registrável recebe o login do domínio, a não ser que o item exija o host exato. Cartões e TOTP já exigem host exato por padrão.

### Extensão comprometida

**Garantido**
- Só obtém itens da origem em que está. Não lista, não exporta e não apaga o cofre. → `browser-extension`: *Acesso restrito da extensão*.

**Não garantido**
- Os itens dos sites visitados enquanto ela estiver comprometida.

## Verificação

Revisão feita em 2026-11-08 (task 19.3), contra o código do commit que a acompanha. Cada item aponta o teste que o sustenta; todos rodam no `just check`, menos os marcados como manuais ou de compose.

### Servidor passivo: o banco não tem texto em claro
`crates/omapasswd/tests/security_review.rs` usa o sistema como uma pessoa usaria (login com TOTP e histórico, cartão, identidade, anexo, cofre compartilhado com nome) e roda o `pg_dump` de verdade do banco do servidor. Nenhum dos 13 valores conhecidos aparece, nem como texto nem como `bytea` em hexadecimal: títulos, senhas atuais e antigas, usuários, URLs, segredo 2FA, notas, nome do cofre, número de cartão, número de documento, nome e conteúdo do anexo. Aparecem os e-mails das contas, que são metadados admitidos acima. **Resultado: ok.**

### Servidor ativo ou malicioso
`crates/omapasswd/tests/adversarial.rs` adultera o PostgreSQL (ou a chave do servidor) com daemons reais conectados. Em todos os casos o cliente dá o alerta e nenhum item muda:

| Ataque | O que o cliente faz |
|---|---|
| Injetar época (entrega forjada para a época 1) | Alerta de integridade "a época 1 não existe no log de membros verificado"; o cofre congela e não aceita gravação. |
| Injetar membro (entrada assinada de outro cofre) | Alerta de integridade (cadeia quebrada); o cofre congela. |
| Rollback (some a última entrada) | Alerta "o servidor voltou o cofre para um estado anterior". |
| Omissão (some uma entrada do meio, ou o começo do log) | Alerta de integridade no dispositivo que já estava sincronizado e no dispositivo novo. |
| Rebaixar a KDF para quem entra num dispositivo novo | Login recusado: "o servidor pediu parâmetros de derivação abaixo do mínimo seguro". |
| Trocar a chave pública de um membro | O compartilhamento para com `KEY_CHANGED`, e o próprio membro recebe o alerta de que o servidor mostra chaves que não são as dele. |
| Bifurcar o cofre entre dois dispositivos da conta | Detectado na primeira comparação pela rede local: o cofre congela com as duas cabeças assinadas como prova. |
| Trocar a chave de identidade sem rotação assinada | Sync recusado ("a identidade do servidor mudou sem uma troca assinada"), e um dispositivo novo não entra com a impressão digital antiga. |

**Resultado: ok.** Três correções saíram desta revisão: o alerta específico para a KDF rebaixada (antes aparecia "senha incorreta"), o alerta para a própria chave pública trocada no servidor (antes passava calado) e o alerta de integridade quando falta o começo do log sem checkpoint (antes era um erro 404).

### Impostor do servidor e TLS
- O cliente agora oferece **X25519MLKEM768** no TLS 1.3 (`crates/core/src/crypto/tls_pq.rs`, ML-KEM-768 do libcrux com X25519). Antes, o provedor `ring` do rustls só oferecia X25519 e curvas P, então a troca de chaves era clássica. Os testes cobrem a negociação entre os nossos dois lados, a volta para X25519 com um par clássico e a recusa de partes malformadas.
- Interoperabilidade: negociado com a Cloudflare (`interop_with_cloudflare`, opcional) e com o Caddy do `deploy/compose.yaml` (`tests/e2e.sh`). **Resultado: ok.**
- A chave de identidade fixada continua sendo o que autentica o servidor (casos acima).

### Malware com o mesmo UID e outros usuários
- Socket: o diretório tem modo 0700 (`tests/daemon.rs`) e cada conexão passa pela checagem de UID por `SO_PEERCRED` (`authorize_peer`, teste unitário em `daemon/server.rs`). Um teste com outro usuário de verdade precisa de root e não roda no `just check`. Para conferir à mão: `sudo -u nobody socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/omapasswd/daemon.sock` tem de falhar.
- Métodos fora do papel são recusados: `method_outside_the_role_is_refused` (`tests/daemon.rs`), mais as conferências de que o terminal e a extensão não chegam a importar, exportar, restaurar, Watchtower nem anexos (`import_export.rs`, `breach.rs`, `attachments.rs`).
- Sem core dump do daemon: `crash_does_not_produce_a_core_dump` derruba o processo com SIGSEGV e confere que nada é gravado; `memory_is_not_readable_by_the_same_user` confere que `/proc/<pid>/mem` fica fechado (`tests/harden.rs`).
- **Resultado: ok**, com a ressalva do teste manual de outro UID.

### Ponta a ponta
`tests/e2e.sh` sobe o compose (Caddy, servidor, PostgreSQL) e roda dois clientes e uma segunda conta. Ele cobre cadastro por convite, pareamento por QR, sync em segundo plano (item no outro cliente em menos de 1 s, com limite de 10 s), conflito offline com as duas edições preservadas, compartilhamento e remoção de membro, e dispositivo revogado recusado. **Resultado: ok.**
