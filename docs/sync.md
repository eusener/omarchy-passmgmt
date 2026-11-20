# Sincronização e integridade dos cofres

Este documento descreve como os cofres sincronizam e como os clientes verificam o que o servidor entrega. Os formatos criptográficos estão em `crypto.md`, e o que é e o que não é garantido está em `threat-model.md`. O código fica em `crates/core/src/vault/{members,grants,itemlog,checkpoint,fork,merge}.rs` e em `crates/core/src/sync.rs`.

## Princípio

O servidor guarda e ordena. Ele não decide nada sobre segurança. Membros, permissões, épocas de chave e alterações de itens são registros assinados pelas contas, e cada cliente reconstrói o estado verificando esses registros. Uma resposta que não fecha com o que foi verificado congela o cofre e alerta o usuário.

## Dois logs por cofre

### Log de membros (`members.rs`)

Cada entrada é `(cofre, seq, hash_anterior, autor, horário, item_head_seq, operação)`, assinada pela chave de assinatura do autor (propósito `member-log`). As entradas são encadeadas por hash desde a criação.

| Operação | Quem pode |
|---|---|
| `Create` (seq 0) | o criador. A chave dele precisa ser a que o cliente já conhece (fixada) |
| `AddMember`, `RemoveMember`, `SetPermission`, `RotateEpoch` | um gerente no estado anterior |
| `PromoteOnOrphan` | o membro de escrita mais antigo, só quando não sobrou gerente |

**Ligação entre os logs.** `item_head_seq` é a cabeça do log de itens que o autor via ao assinar. A mudança vale para as entradas de item com sequência maior. Assim, o cliente sabe, sem depender da ordem que o servidor apresenta:
- se o autor de uma entrada de item podia escrever naquele ponto (o que rejeita ex-membro e membro somente leitura);
- qual era a época de chave vigente (o que rejeita a chave de uma época encerrada).

O log de membros nunca é podado.

### Entregas de chave e épocas (`grants.rs`)

Uma entrega é `(cofre, época, destinatário, concedente, X-Wing(chave))`, assinada pelo concedente. O cliente só aceita a chave se existir um estado verificado do log em que:
1. a época vigorava;
2. o concedente era gerente;
3. o destinatário era membro.

Isso vale também para o cofre Pessoal: o servidor não consegue fazer o cliente adotar uma chave que ele mesmo gerou.

`RotateEpoch` carrega a chave nova cifrando a anterior (`epoch-chain`). Quem tem a época N desce a cadeia até a época de qualquer item antigo.

### Log de itens (`itemlog.rs`)

Cada entrada é `(cofre, seq, hash_anterior, item, rev, época, autor, horário, apagado, conflito, SHA-256 do envelope)`, assinada pelo autor (propósito `item-log`). O texto cifrado vai junto, mas fora da assinatura: o hash dele está nela.

**Servidor.** Aceita só `seq = cabeça + 1` com `hash_anterior = cabeça`. Caso contrário, responde 409 com a cabeça atual. O cliente refaz o merge se o item mudou, reassina na nova posição e reenvia. Duas escritas concorrentes terminam em sequência, sem perda.

**Cliente.** Para cada entrada nova, verifica:
1. a cadeia contínua desde o último `(seq, hash)` verificado;
2. o hash do envelope;
3. a assinatura do autor com a chave registrada no log de membros;
4. a permissão de escrita e a época, no estado de membros que vale para aquela sequência.

Além disso, o cliente:
- recusa uma cabeça anunciada menor que a já verificada (rollback), ou igual com outro hash;
- guarda as próprias entradas confirmadas e exige que elas apareçam na cadeia (detecção de omissão).

## Rodada de sincronização (`sync.rs`)

1. `GET /v1/info`. Se o cliente está abaixo da versão mínima, para, sem enviar nada, e o app avisa.
2. `GET /v1/vaults`. Depois, para cada cofre:
   1. Baixa as entradas novas do log de membros e verifica o log inteiro.
   2. Baixa as entregas, aceita a de época mais alta e desce a cadeia de épocas.
   3. Confere a cabeça anunciada, baixa as entradas novas de itens, verifica e aplica.
   4. Envia a fila offline (a versão mais recente de cada item pendente).
3. Qualquer erro de integridade congela o cofre (`frozen`) e é devolvido ao app.

**Merge (`merge.rs`).** Quando chega uma alteração remota de um item com edição local pendente, o cliente faz um merge em três vias por campo (base, local, remoto), usando a base guardada no cache. Se só um lado mudou um campo, vale esse lado. Se os dois mudaram o mesmo campo, vence o `updated_at` mais recente, a versão perdedora vai para o histórico com a marca de conflito e o item ganha `conflict_resolved`.

**Notificações.** `GET /v1/events` (SSE) avisa quando um cofre mudou, e o cliente sincroniza em seguida. Sem SSE, ele consulta a cada 5 minutos (`SyncLoop`).

## Checkpoints e limpeza (`checkpoint.rs`)

A cada 500 entradas, um cliente com escrita publica um checkpoint assinado: a cabeça e, para cada item, a entrada que o representa. A limpeza diária do servidor (`vaults::prune`) só age antes do checkpoint mais recente e:
- remove itens cuja última entrada é uma remoção com mais de 30 dias;
- mantém as 50 revisões mais recentes de cada item;
- mantém por 90 dias as revisões perdedoras de conflito;
- nunca apaga uma entrada citada pelo checkpoint.

Um dispositivo novo que encontra buracos no log verifica pelo checkpoint:
1. o checkpoint precisa ser assinado por quem tinha escrita naquele ponto;
2. cada entrada antiga que restou precisa estar na lista assinada e ser válida;
3. os itens vivos da lista precisam ter vindo;
4. depois do checkpoint, a cadeia precisa ser contínua.

## Cabeças assinadas e bifurcação (`fork.rs`)

**Cabeças assinadas.** Toda resposta de log, e o 201 de um envio, traz a cabeça atual assinada pela chave de identidade do servidor (propósito `server-head`). Com a chave do servidor fixada, o cliente:
- exige essa cabeça em toda resposta;
- confere a assinatura;
- confere que ela não está atrás da cabeça verificada (nem igual com outro hash);
- guarda as cabeças recebidas.

**Bifurcação (fork).** Um servidor malicioso pode mostrar ramos diferentes do mesmo cofre a dispositivos diferentes. Sem comparar com outro dispositivo, nenhum cliente consegue perceber isso. Quando dois dispositivos da conta comparam as cabeças assinadas (pareamento por QR, rede local ou código manual):
- mesma sequência com hash diferente é fork;
- sequências diferentes exigem as entradas intermediárias, e se elas não estendem a cabeça menor também é fork.

O fork congela o cofre e guarda as duas cabeças assinadas como prova, que o servidor não tem como negar. A tela "Integridade" mostra o alerta e, em "Mostrar prova", as duas cabeças em JSON (cofre, log, sequência, hash, data e assinatura), para enviar a quem administra o servidor. Para cada cofre ela mostra também a data da última comparação ou "nunca comparado".

**Limites:**
- A detecção não é contínua. Ela acontece quando dois dispositivos comparam, e o app sugere uma conferência depois de 30 dias sem comparação.
- Uma conta com um único dispositivo não consegue comparar, e a tela "Integridade" mostra isso.
- Membros de outras contas num cofre compartilhado não comparam entre si na v1.

### Comparação na rede local (`core::lan`, `daemon::lan`)

**Descoberta.** O daemon anuncia `_omapasswd._tcp` na porta 47630 pelo avahi. O registro TXT leva só `tag=HMAC(chave de descoberta, janela de 10 min)[..8]`. A chave de descoberta é derivada da chave de conta, então só os dispositivos da conta reconhecem o tag, e ele muda a cada janela.

**Canal.** Handshake X-Wing efêmero, com o transcript assinado pela chave de cada dispositivo. Cada assinatura é conferida contra o certificado emitido pela conta e contra as revogações sincronizadas. Depois disso, as mensagens são cifradas (propósito `lan-compare`) e numeradas, o que impede reenvio e reordenação.

**Comparação.** Os dois lados trocam as cabeças assinadas. Quem está atrás pede as entradas intermediárias e decide. A comparação roda:
- ao descobrir um par;
- depois de cada sync, no máximo a cada 15 minutos por par;
- sob demanda (`lan.compare`).

**Firewall.** O daemon não altera o firewall. Se um par anuncia mas não é alcançável, a tela "Integridade" mostra a regra do ufw. Endereços IPv6 link-local anunciados sem a interface são ignorados.

O código curto mostrado em "Integridade" (`sync::integrity_code`) resume as duas cabeças, para a conferência manual.

## Testes que sustentam este documento

| Comportamento | Teste |
|---|---|
| Log de membros: operações, não-gerente, membro inserido pelo servidor, cadeia, órfão, estado por item | `core::vault::members::tests` |
| Entregas: cofre Pessoal, época injetada, concedente sem permissão, cadeia de épocas | `core::vault::grants::tests` |
| Log de itens: rollback, reordenação, omissão, ex-membro, somente leitura, época encerrada, envelope | `core::vault::itemlog::tests` |
| Merge por campo | `core::vault::merge::tests` |
| Escrita concorrente, isolamento, somente leitura no servidor | `server/tests/vault_logs.rs` |
| Sync de ponta a ponta, merge, conflito, SSE, consulta periódica, versão mínima, cabeças assinadas | `server/tests/sync_e2e.rs` |
| Checkpoints, limpeza com relógio injetado, dispositivo novo depois da limpeza | `core::vault::checkpoint::tests`, `server/tests/prune.rs` |
| Fork detectado, congelado e provado | `core::vault::fork::tests` |

## Sync em segundo plano

Com o cofre destravado, o daemon sincroniza sozinho (`daemon/syncloop.rs`):

- logo depois de cada alteração local, juntando as que chegam em sequência (300 ms);
- quando o servidor avisa, pelo canal `/v1/events`, que outro dispositivo ou membro mudou um cofre;
- de qualquer modo a cada 60 segundos, ou a cada 30 segundos enquanto está offline.

Sem canal de avisos (servidor antigo, proxy que derruba a conexão), o laço volta ao intervalo normal em vez de girar sem parar. Uma alteração chega ao outro dispositivo em cerca de 1 segundo (`tests/background_sync.rs` e `tests/e2e.sh`).

## Anexos

Os anexos são envelopes à parte, cifrados com a chave do cofre e ligados ao cofre, ao id do anexo e à época. No sync, cada cofre:

1. envia os anexos gravados aqui e ainda não enviados (`PUT /v1/vaults/{cofre}/attachments/{id}`), **antes** dos itens que os citam, para que nenhum dispositivo receba um item cujo anexo ainda não existe. Um 409 (já enviado) conta como enviado;
2. depois de receber itens, anota os anexos citados que faltam e os baixa. Um anexo que o servidor não tem (404) deixa de ser procurado, e o item o mostra como ausente.

Remover um anexo tira a referência do item; o envelope continua no servidor, porque versões anteriores do item no histórico ainda o citam. Um envelope adulterado pelo servidor falha na decifração.
