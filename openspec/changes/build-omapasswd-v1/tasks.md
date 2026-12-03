# Tasks

## 1. Fundação do repositório

- [x] 1.1 Rodar `git init`, criar `.gitignore` (target/, build/, dist/, node_modules/), `LICENSE` e um `README.md` esqueleto. Verificar com `git status` que nenhum artefato de build aparece.
- [x] 1.2 Fixar a versão do Rust em `rust-toolchain.toml`. Verificar com `cargo --version` dentro do repositório.
- [x] 1.3 Criar o workspace Cargo com `crates/core`, `crates/proto`, `crates/omapasswd`, `crates/server` e `crates/wifi-helper` (vazios, compilando). Verificar com `cargo build --workspace`.
- [x] 1.4 Criar `desktop/` no formato da skill omarchy-app (`omapasswd.pro`, `bin/build`, `bin/test`, `src/main.cpp`, `Main.qml`, `theme`, `translator`, `i18n/pt-BR.json`) e verificar que `desktop/bin/build` gera `build/omapasswd-gui`, que abre uma janela vazia com o destaque do tema.
- [x] 1.5 Criar `extension/` (TypeScript, esbuild, `webextension-polyfill`, vitest), com builds `dist/chromium` (service worker) e `dist/firefox` (`background.scripts`). Verificar com `npm run build && npm test` e conferindo os dois `manifest.json` gerados.
- [x] 1.6 Adicionar `justfile` com `check` (fmt, clippy -D warnings, testes Rust, `desktop/bin/test`, testes da extensão). Verificar que `just check` passa no esqueleto.
- [x] 1.7 Escrever `docs/threat-model.md` a partir da tabela do design (adversários, o que é e o que não é garantido). Verificar revisando que cada linha da tabela aponta para o requisito de spec que a sustenta.

## 2. Núcleo criptográfico (vault-crypto)

- [x] 2.1 Implementar o envelope AEAD versionado (XChaCha20-Poly1305, AAD com versão, propósito e ids) e o preenchimento até 256 bytes. Verificar com testes de ida e volta, de byte adulterado, de AAD trocado e de propósito trocado, que falham como esperado.
- [x] 2.2 Implementar a derivação 2SKD (Argon2id + Secret Key → AUK e auth_secret), o gerador e o formato da Secret Key, e o piso dos parâmetros da KDF. Verificar com vetores fixos, com um teste mostrando que AUK e auth_secret são independentes e com um teste que recusa parâmetros abaixo do piso.
- [x] 2.3 Implementar o KEM X-Wing (libcrux ML-KEM-768 + X25519). Verificar com os KATs do ML-KEM, os vetores do draft do X-Wing e a referência cruzada com o crate `x-wing` nos testes.
- [x] 2.4 Implementar a assinatura composta Ed25519 + ML-DSA-65 (versão fixada do `libcrux-ml-dsa`, posterior à correção conhecida). Verificar com os KATs do ML-DSA e com testes que rejeitam a assinatura quando qualquer metade é inválida.
- [x] 2.5 Implementar a chave de conta intermediária (embrulhada pela AUK), a geração de conta (chaves híbridas, cofre Pessoal) e a troca de senha (reembrulho da chave de conta). Verificar com um teste em que a senha antiga deixa de destravar e os itens continuam legíveis.
- [x] 2.6 Implementar a revogação de método com troca da chave de conta (recifra as privadas e reembrulha para os métodos restantes). Verificar com um teste em que um embrulho antigo recupera só a chave de conta antiga e não decifra as chaves privadas atuais.
- [x] 2.7 Implementar o fluxo "conta comprometida" no `core` (nova Secret Key, nova chave de conta, novos pares, registro de troca de chave pública assinado pelas chaves antiga e nova). Verificar com um teste em que a Secret Key antiga deixa de funcionar e os clientes aceitam as chaves públicas novas pela assinatura cruzada.
- [x] 2.8 Garantir `zeroize` e `secrecy` em todos os tipos de chave, e escrever `docs/crypto.md` (hierarquia, rótulos HKDF, propósitos, formatos). Verificar revisando o documento contra o código e com `cargo test -p omapasswd-core crypto`.

## 3. Modelo do cofre e itens (vault-items)

- [x] 3.1 Definir os tipos de item (Login, Nota, Cartão, Identidade, Documento, Chave SSH, Wi-Fi, Passkey), os campos comuns e os personalizados com serde e `schema_version`, mais o mecanismo de migração de esquema. Verificar com testes de serialização de cada tipo e um teste de migração de v1 para uma v2 fictícia.
- [x] 3.2 Implementar o cache local SQLite (cofres, logs, itens cifrados, revisões, outbox, cursores) com migrações. Verificar com testes usando um diretório temporário.
- [x] 3.3 Implementar CRUD de itens e cofres, mover item entre cofres (recifrando sem levar o histórico), histórico de revisões (mínimo de 50, conflitos por 90 dias) e lixeira de 30 dias. Verificar com testes de restaurar revisão, restaurar item da lixeira e mover sem histórico.
- [x] 3.4 Implementar anexos cifrados com limite de 50 MB. Verificar com testes de anexo de 3 MB e de recusa de 80 MB.
- [x] 3.5 Implementar o gerador de senhas, frases (lista de 7.776 palavras embutida) e PINs com RNG do SO e estimativa `zxcvbn`. Verificar com testes de comprimento, conjunto de caracteres e entropia mínima.
- [x] 3.6 Implementar a busca local (título, usuário, URL, tags, notas) com filtros e ordenação por favoritos e uso. Verificar com testes sobre um cofre de exemplo.

## 4. Servidor e contas (accounts)

- [x] 4.1 Criar o servidor axum + sqlx com migrações embutidas (tabelas do D6), os endpoints `/healthz` e `/v1/info` (versão, protocolos, versão mínima de cliente) e logs sem corpos nem tokens. Verificar subindo com Postgres local (`docker run postgres:17`) e chamando os dois endpoints.
- [x] 4.2 Implementar os convites e o cadastro (somente com convite válido, de uso único e com validade). Verificar com testes de integração de convite válido, expirado e já usado.
- [x] 4.3 Implementar o pré-login indistinguível (salt HMAC para e-mails inexistentes), o login com `auth_secret` (verificador Argon2id), os tokens opacos com hash e rotação e o registro de dispositivos. Verificar com testes de login correto e errado, a checagem de que o verificador do banco não autentica e um teste de que o pré-login de e-mail inexistente é estável e tem o mesmo formato.
- [x] 4.4 Implementar o isolamento entre contas em todas as rotas (404 para recursos alheios). Verificar com um teste de integração em que a conta A tenta ler, alterar e apagar o cofre da conta B.
- [x] 4.5 Implementar a listagem e a revogação de dispositivos (com a opção "roubado ou perdido"), invalidando as sessões na hora. Verificar com um teste em que o dispositivo revogado recebe 401 no sync seguinte.
- [x] 4.6 Implementar o rate limit por IP real com `SmartIpKeyExtractor` confiando só no proxy, e o atraso progressivo por conta, sem bloqueio. Verificar com testes: 20 falhas de um IP em 5 minutos recebem 429, outro IP pelo mesmo proxy continua atendido e a conta sob ataque ainda aceita o login correto.
- [x] 4.7 Elevar o limite de corpo só na rota de anexos. Verificar com testes de upload de 49 MB (aceito) e de 51 MB (413).
- [x] 4.8 Implementar os comandos `omapasswd-server admin invite create|revoke`, `account list|disable|delete` (sem acesso a dados cifrados). Verificar com testes do CLI admin.
- [x] 4.9 Implementar o pareamento de dispositivo por QR no servidor (relé de mensagens cifradas, código de uso único, expira em 5 minutos) e no `core` (troca efêmera X25519 + ML-KEM, entrega da Secret Key). Verificar com um teste de ponta a ponta de pareamento e com testes de código expirado e reutilizado.
- [x] 4.10 Criar `deploy/Dockerfile`, `compose.yaml` (server, postgres, caddy, backup com `pg_dump` diário e retenção de 14 dias), `Caddyfile`, script de restauração, `.env.example` e `docs/self-hosting.md` (DNS, TLS, certificado autoassinado com chave de identidade, backup, restauração, migração de servidor, atualização). Verificar com `docker compose up` local, criação de convite, HTTPS negociando X25519MLKEM768 (`openssl s_client -groups X25519MLKEM768`) e um ciclo de backup e restauração do banco.
- [x] 4.11 Implementar a chave de identidade do servidor (Ed25519 + ML-DSA-65 no volume de dados, `admin identity show|rotate`, troca assinada pela chave anterior) e a atestação dos certificados TLS que o proxy apresenta (`GET /v1/identity`, renovada a cada 10 minutos). Verificar com testes: atestação válida contém o certificado servido, rotação aceita só com a assinatura da chave anterior, e um teste com o compose real em que a atestação contém o certificado do Caddy.
- [x] 4.12 Implementar no cliente a fixação TOFU da chave do servidor (confirmação da impressão digital, alerta de identidade alterada sem opção de ignorar) e a aceitação de uma conexão só quando o certificado dela estiver atestado. Verificar com testes de primeiro acesso, de chave trocada sem assinatura (recusada), de atestação velha (recusada) e de intermediário com outro certificado (recusado).
- [x] 4.13 Implementar as chaves de dispositivo (par gerado no registro, certificado por registro assinado pela conta, revogação sincronizada). Verificar com um teste em que a chave de um dispositivo revogado deixa de ser aceita pelos outros.

## 5. Logs assinados e sincronização (sync, vault-sharing)

- [x] 5.1 Implementar no `core` o log de membros (criação assinada, add, remove, permissão, rotação de época, promoção de órfão) e a reconstrução local de membros, permissões e época vigente. Verificar com testes unitários de cada tipo de entrada e de assinatura de quem não era gerente, que é rejeitada.
- [x] 5.2 Implementar as entregas de chave assinadas (vinculadas a cofre, época, destinatário e concedente) e a cadeia de épocas (a chave N cifra a N-1). Verificar com o teste "servidor injeta época" no cofre Pessoal, que é recusada, e com um membro novo lendo item da época 1 a partir da época 4.
- [x] 5.3 Implementar no servidor os dois logs com serialização por cabeça (aceita só `seq = cabeça+1` com `hash_anterior` correto, senão 409) e `GET /v1/vaults/{id}/log?since=`. Verificar com testes de integração de escrita concorrente de itens diferentes, em que as duas acabam no log.
- [x] 5.4 Implementar no cliente a verificação do log de itens (assinatura, autor com escrita na época, época não encerrada, cadeia contínua) e a detecção de omissão das próprias entradas. Verificar com um servidor de teste adversário que faz rollback, reordenação, omissão e escrita de ex-membro e de membro somente leitura, tudo rejeitado com alerta.
- [x] 5.5 Implementar o cliente de sync incremental com outbox offline, cursores, rebase e reassinatura em 409, e o indicador "pendente de sync" por item. Verificar com um teste de ponta a ponta contra o servidor de teste: editar offline, reconectar e ver o item no segundo cliente.
- [x] 5.6 Implementar o merge em três vias por campo, com o perdedor indo para o histórico e a marca `conflict_resolved`. Verificar com testes dos cenários "campos diferentes" e "mesmo campo" da spec.
- [x] 5.7 Implementar no servidor o SSE `/v1/events` e no cliente o fallback para consulta a cada 5 minutos. Verificar com um teste em que um cliente recebe o evento depois do push de outro, e com outro teste em que, sem SSE, o cliente sincroniza por consulta.
- [x] 5.8 Implementar os checkpoints assinados (a cada 500 entradas), a verificação a partir de checkpoint num dispositivo novo e o job de limpeza (50 revisões, conflitos por 90 dias, tombstones após 30 dias, o log de membros nunca podado). Verificar com testes do job usando relógio injetado e com um dispositivo novo verificando depois da limpeza.
- [x] 5.9 Implementar o bloqueio de envio quando o cliente está abaixo da versão mínima (continua offline com aviso) e a tela "Integridade" (código curto das cabeças). Verificar com um teste que sobe a versão mínima no servidor de teste e confere que o cliente para de enviar sem perder dados.
- [x] 5.10 Implementar as cabeças assinadas pelo servidor em toda resposta de log, o armazenamento das cabeças recebidas no cliente e a recusa de respostas sem assinatura válida. Verificar com um teste de servidor que omite ou falsifica a assinatura da cabeça.
- [x] 5.11 Implementar no `core` a comparação de cabeças entre dois dispositivos (mesma sequência com hash diferente, verificação de extensão pelas entradas intermediárias), o congelamento do cofre com a prova guardada e o alerta de 30 dias sem comparação. Verificar com testes de um servidor adversário que bifurca o cofre entre dois clientes: a comparação detecta, congela e guarda as duas cabeças assinadas.
- [x] 5.12 Documentar os dois logs, os checkpoints e o limite de fork em `docs/sync.md`. Verificar revisando o documento contra os testes de 5.1 a 5.11, incluindo cabeças assinadas e detecção de fork.

## 5A. Comparação na rede local (sync)

- [x] 5A.1 Implementar no daemon a descoberta DNS-SD via avahi (`_omapasswd._tcp`, porta 47630, tag HMAC rotativo de 10 minutos, sem e-mail nem nome no anúncio). Verificar com `avahi-browse -r _omapasswd._tcp` mostrando só o tag e com um teste de que o tag muda entre janelas e não é reconhecido por outra conta.
- [x] 5A.2 Implementar o canal autenticado (handshake X25519 + ML-KEM-768 com transcript assinado pelas chaves de dispositivo, AEAD) e o protocolo de troca de cabeças e entradas intermediárias. Verificar com testes de par legítimo, de dispositivo revogado (recusado) e de dispositivo de outra conta (recusado).
- [x] 5A.3 Disparar a comparação ao descobrir um par, depois de sync (no máximo a cada 15 minutos por par), sob demanda e no fim do pareamento por QR. Verificar com dois daemons no loopback, comparando sozinhos depois de um sync.
- [ ] 5A.4 Detectar o bloqueio pelo firewall (anúncio visto sem par alcançável, ou `ufw status` legível) e mostrar o comando `ufw` exato, sem alterar o firewall, além da opção de desativar a comparação. Verificar nesta máquina com o ufw ativo: a mensagem aparece, e depois de aplicar a regra a comparação entre desktop e notebook acontece.
- [x] 5A.5 Mostrar em "Integridade" a data da última comparação por cofre, o alerta de fork com a prova e o aviso de detecção indisponível para contas com um só dispositivo, e documentar a comparação em `docs/sync.md`. Verificar pelo harness com estados simulados (consistente, fork, nunca comparado, um só dispositivo).

## 6. Daemon local e sessão (vault-unlock)

- [x] 6.1 Implementar `omapasswd daemon` com socket Unix em `$XDG_RUNTIME_DIR/omapasswd/` (0700), JSON-RPC 2.0, checagem de UID por `SO_PEERCRED` e papéis de conexão com lista fechada de métodos (`gui`, `cli`, `native-host`). Verificar com testes de rejeição de outro UID e de método fora do papel (por exemplo, `export` pelo canal `native-host`).
- [x] 6.2 Aplicar a proteção de memória: `PR_SET_DUMPABLE=0`, `RLIMIT_CORE=0` (e `LimitCORE=0` na unit) e aviso de swap em disco. Verificar com `kill -ABRT` no daemon sem novo core dump em `coredumpctl list` (um `SIGSEGV` mandado por `kill` é engolido pelo tratador de estouro de pilha do Rust), e com a leitura de `/proc/<pid>/mem` pelo mesmo usuário sendo negada.
- [x] 6.3 Implementar o primeiro acesso (servidor, e-mail, senha e Secret Key, com confirmação e fixação da chave de identidade do servidor), o desbloqueio offline por senha, o atraso crescente após erros e as mensagens que não revelam qual segredo falhou. Verificar com testes do fluxo e de desbloqueio sem rede.
- [x] 6.4 Implementar o bloqueio por inatividade (padrão de 10 minutos), por `PrepareForSleep` e `Lock` do logind, e por comando, apagando as chaves. Verificar com testes do temporizador e com sinais `PrepareForSleep` e `Lock` emitidos num barramento D-Bus privado (o teste faz o papel do logind), travando o daemon.
- [x] 6.5 Implementar a detecção do bloqueio do Omarchy (eventos do `.socket2.sock` do Hyprland + `hyprctl -j monitors` com `LOCK` em `solitaryBlockedBy`) e o indicador "travar com a tela: inativo". Verificar com `omarchy system lock` travando o cofre nesta máquina e com um teste de unidade sobre saídas gravadas do `hyprctl`.
- [x] 6.6 Preparar o hook do pacote para o evento `lock` do Omarchy (`omapasswd lock` em segundo plano, só com o serviço ativo), entregue em `/usr/share/omapasswd/omarchy/lock-hook` e ligado pelo usuário com um link em `~/.config/omarchy/hooks/lock.d/` documentado no README. A proposta upstream do evento fica fora do escopo. Verificar com um teste do script do hook.
- [x] 6.7 Implementar várias contas por dispositivo (diretório por conta, com `CACHEDIR.TAG`), destravar em lote quando a senha coincide e travar por conta. Verificar com um teste de duas contas em servidores de teste diferentes.
- [x] 6.8 Implementar o desbloqueio rápido (chave efêmera em memória por 12 horas, action polkit `dev.omapasswd.unlock`, descartada ao reiniciar). Verificar com um teste de expiração e manualmente com `pkcheck` e a digital ou a senha do usuário.
- [x] 6.9 Implementar a área de transferência via `wl-copy --sensitive`, com limpeza após 90 segundos só se o conteúdo ainda for o segredo, e erro visível sem `WAYLAND_DISPLAY`. Verificar com um teste usando um `wl-copy` falso no PATH e manualmente pelo acesso rápido.
- [x] 6.10 Implementar o mecanismo de prompts (GUI aberta ou `systemd-run --user --collect omapasswd-gui --prompt <id>`) e o fluxo de eventos para os clientes. Verificar com um teste usando um cliente de prompt falso e com um teste de que reiniciar o daemon não fecha a janela do prompt.
- [x] 6.11 Criar a unit systemd de usuário com ativação por socket. Verificar com `systemctl --user start omapasswd.socket` e uma conexão que inicia o daemon.

## 7. Integração com o terminal (cli)

- [x] 7.1 Implementar a resolução de referências `opw://cofre/item/campo` (nome ou id, erro de ambiguidade listando candidatos). Verificar com testes unitários e com `omapasswd read` contra um daemon de teste.
- [x] 7.2 Implementar a autorização por sessão de terminal (SID + TTY + `starttime` do líder, aprovação na GUI, 10 minutos sem uso, revogada ao travar). Verificar com testes: o mesmo terminal reaproveita a aprovação, um processo de outra sessão pede de novo e travar revoga.
- [x] 7.3 Implementar `list`, `get`, `search`, `create`, `edit`, `delete`, `generate`, `lock`, `unlock`, `status`, `sync` e `account list|add|switch`, com `--json`, códigos de saída 0/1 e erros na saída de erro. Verificar com testes de CLI (assert_cmd) para cada comando.
- [x] 7.4 Implementar `omapasswd run` com `--env-file`, referências em variáveis e mascaramento dos valores na saída do filho (`--no-masking` para desligar). Verificar com um teste que roda `env`, confere que o valor chega ao filho e aparece como `<oculto>` no terminal, e que o `.env` fica intacto.
- [x] 7.5 Implementar o desbloqueio pelo terminal: prompt da GUI com sessão gráfica, leitura sem eco num TTY e falha imediata sem os dois. Verificar com testes que forçam a ausência de TTY e de `WAYLAND_DISPLAY`.
- [x] 7.6 Garantir que `create` e `edit` não aceitam segredos por argumento (só stdin, prompt ou `--generate-password`). Verificar com um teste em que `--password=xyz` é rejeitado.
- [x] 7.7 Implementar `omapasswd skill install` com a skill embutida (orientação, não controle de acesso) e documentar o CLI no README (tabela de comandos). Verificar instalando num diretório temporário.

## 8. App desktop (desktop-app)

- [x] 8.1 Implementar o `Backend` C++ (cliente JSON-RPC sobre `QLocalSocket`, propriedades de estado, sinais de eventos) com interface abstrata para testes, descartando os modelos com dados decifrados ao travar. Verificar com o Qt Test usando um daemon falso (`desktop/bin/test`), incluindo modelos vazios depois do evento de bloqueio.
- [x] 8.2 Implementar o onboarding (cadastro com convite, login completo com leitura do QR do Emergency Kit, login por QR de outro dispositivo, confirmação da impressão digital do servidor) e a tela de desbloqueio (senha e rápido; o botão de FIDO2 entra com a 12.2). Verificar pelo harness offscreen, com capturas de cada fluxo.
- [x] 8.3 Implementar o Emergency Kit (PDF com `QPdfWriter`, QR da Secret Key, impressão digital do servidor fixada, confirmação obrigatória e reexibição com a senha mestra pedida de novo) e a tela "Adicionar dispositivo" com o QR de pareamento. Verificar gerando o PDF num diretório temporário e capturando a tela de pareamento.
- [x] 8.4 Implementar a janela principal em três colunas (contas e cofres, lista, detalhe com edição inline), o editor por tipo de item com desfazer e refazer, e o Ctrl+C que copia o texto selecionado quando há seleção. Verificar pelo harness navegando só com teclado e testando o Ctrl+C com e sem seleção.
- [x] 8.5 Implementar o gerador na UI, a cópia via daemon, o histórico de versões, a lixeira, o status de sync, o "pendente de sync" por item e a tela "Integridade". Verificar pelo harness, com captura de cada estado (sincronizado, offline, erro, desatualizado).
- [x] 8.6 Implementar o acesso rápido (`omapasswd quick`, app id `omapasswd-quick`): busca flutuante, Ctrl+C, Ctrl+Shift+C e Ctrl+Alt+C, fechando depois de copiar e pedindo desbloqueio quando travado. Verificar pelo harness e manualmente com o bind Lua e a window rule documentados.
- [x] 8.7 Implementar as janelas de aprovação (terminal, SSH com host de destino, reverificação para passkey) e a sobreposição de atalhos (`?`) com Q pedindo confirmação. Verificar pelo harness com prompts falsos e enviando as teclas.
- [x] 8.8 Implementar as mensagens de erro visíveis (daemon parado, servidor inacessível, extensão não conectada, travar com a tela inativo, ferramenta ausente, `WAYLAND_DISPLAY` ausente) e as configurações (bloqueio automático, desbloqueio rápido, limpeza do clipboard, breach check, backups). Verificar pelo harness simulando cada falha.
- [x] 8.9 (Depende da rotação de época da 10.2: implementar logo depois dela.) Implementar a revogação de dispositivo com a opção "roubado ou perdido", que oferece o fluxo de conta comprometida, e a própria tela desse fluxo, que mostra o novo Emergency Kit. Verificar pelo harness contra o servidor de teste.
- [x] 8.10 Traduzir toda a interface para pt-BR e en, incluindo o `.desktop`, e manter o layout espelhado para idiomas da direita para a esquerda. Verificar com `omarchy language pt`, `en` e `ar`, em capturas sem texto cortado nem resto de inglês, e com o layout espelhado em árabe.
- [x] 8.11 Fazer o ícone SVG e conferir o tema ao vivo e o `theme.radius`, e documentar no README o bind Lua com uma tecla livre (conferida contra os binds padrão do Omarchy) e a window rule do acesso rápido. Verificar com `omarchy capture screenshot fullscreen save` antes e depois da troca de tema e conferindo a tecla escolhida em `/usr/share/omarchy/default/hypr/bindings/`.

## 9. Empacotamento e atualização

- [x] 9.1 Escrever `pkgbuild/PKGBUILD`, que compila o workspace Rust, o desktop e a extensão e instala os binários, o `.desktop`, o ícone, as units systemd, as actions polkit (unlock e wifi-helper) e os manifests de native messaging (Chromium, Chrome, Brave e Firefox). Verificar com `namcap` e `makepkg -f`.
- [x] 9.2 Criar `bin/install` (`makepkg -fsi`) e o hook que ativa `omapasswd.socket` para o usuário. Verificar que, depois do `bin/install`, o app aparece no lançador (Super + Space) e `omapasswd status` responde.
- [ ] 9.3 Configurar o repositório pacman próprio (CI que gera o pacote e o banco assinados com GPG nas releases do GitHub) e documentar a linha do `pacman.conf`. Na mesma release, publicar o `.xpi` da extensão assinado no AMO (canal unlisted) e o `updates.json` que o `update_url` do Firefox consulta. Verificar instalando a partir do repositório numa VM ou contêiner Arch limpo, instalando o `.xpi` assinado num perfil limpo do Firefox e confirmando que ele encontra uma versão nova pelo `update_url`.

## 10. Cofres compartilhados (vault-sharing)

- [x] 10.1 Implementar no servidor convites de membro, a aplicação das permissões (ler, escrever, gerenciar) segundo o log de membros e a remoção que encerra a época. Verificar com testes de integração em que um membro somente leitura recebe 403 ao escrever.
- [x] 10.2 Implementar no `core` o fluxo de compartilhar (entrega assinada), o registro (pinning) de chaves públicas conhecidas com alerta de mudança e a remoção de membro com rotação de época. Verificar com testes: o servidor troca a chave pública de um e-mail já verificado (alerta) e o membro removido não decifra itens novos.
- [x] 10.3 Implementar a promoção de cofre órfão e a exibição em destaque da promoção para todos os membros. Verificar com um teste em que o gerente é apagado, o membro mais antigo se promove e rotaciona, e outro cliente recusa a promoção quando ainda existe gerente ativo no log.
- [x] 10.4 Implementar na GUI o diálogo de compartilhar (e-mail, impressão digital, permissão), a lista de membros e os indicadores, e na extensão o nome do cofre compartilhado nas sugestões. Verificar pelo harness com duas contas de teste e com um teste vitest do componente de sugestão.

## 11. Códigos 2FA (totp)

- [x] 11.1 Implementar o TOTP (RFC 6238, SHA-1, SHA-256 e SHA-512, de 6 a 8 dígitos, período configurável) e o parser de `otpauth://`. Verificar com os vetores de teste da RFC 6238.
- [x] 11.2 Implementar os códigos de recuperação com a marcação de usados. Verificar com testes do modelo.
- [x] 11.3 Implementar a leitura de QR da tela (`grim` + `slurp` + `rqrr`) e de arquivo de imagem, com erro claro quando faltar ferramenta. Verificar com um teste de decodificação de imagem fixa e manualmente pela GUI.
- [x] 11.4 Implementar o alerta de desvio de relógio maior que 30 segundos, a partir do cabeçalho `Date` do servidor. Verificar com um teste que usa um relógio injetado.
- [x] 11.5 Exibir na GUI o código com o indicador de tempo e o comando `omapasswd totp`. Verificar pelo harness e com um teste do CLI.

## 12. Desbloqueio por FIDO2 e segundo fator (vault-unlock, accounts)

- [x] 12.1 Integrar a libfido2 no daemon: cadastrar credencial com `hmac-secret` e UV obrigatório, recusar chaves sem `hmac-secret`, embrulhar a chave de conta e sincronizar o método. Verificar com um teste usando um autenticador simulado e manualmente com uma YubiKey.
- [x] 12.2 Implementar o desbloqueio por chave FIDO2 com PIN pedido pela GUI (botão na tela de desbloqueio e aviso de leitor FIDO2 ausente, vindos da 8.2 e da 8.8), a remoção do método com troca da chave de conta (usando 2.6) e a regra dos 14 dias. Verificar com testes do temporizador e com um teste de remoção que se propaga a outro dispositivo.
- [x] 12.3 Implementar no servidor o segundo fator WebAuthn opcional para registrar dispositivos (`webauthn-rs` com origem `https://<host>`) e no cliente nativo a montagem do `clientDataJSON`. Verificar com um teste de integração em que o registro sem asserção é recusado e com asserção válida é aceito.

## 13. Extensão de navegador (browser-extension)

- [x] 13.1 Implementar `omapasswd native-host` (conexão de papel `native-host`) e a porta `connectNative`, com os estados "app ausente", "navegador em Flatpak" e "cofre travado". Verificar com um teste do relé e carregando a extensão no Chromium e no Firefox.
- [x] 13.2 Implementar no daemon a correspondência por eTLD+1 com a PSL embutida, o host exato por item e por padrão para cartão e TOTP, e o HTTP só com "permitir HTTP". Verificar com testes unitários de `github.com`, `github.com.login-seguro.example`, iframe de outra origem e `http://192.168.0.1` com e sem a opção.
- [x] 13.3 Implementar a detecção de campos de login, cadastro, troca de senha, cartão, identidade e 2FA. Verificar com testes vitest sobre páginas de exemplo (fixtures HTML).
- [x] 13.4 Implementar o menu inline (iframe da extensão no top layer via `popover`) com checagem de visibilidade do campo e do menu, e o atalho Ctrl+Shift+L. Verificar com testes Playwright no Chromium, incluindo páginas de ataque com o menu transparente, encoberto por um banner e com o campo de opacidade zero, em que nada é preenchido.
- [x] 13.5 Implementar a confirmação extra, em janela da extensão, para cartão e TOTP. Verificar com um teste Playwright em que o clique na página sozinho não preenche o cartão.
- [x] 13.6 Implementar salvar login novo, "Nunca para este site" e atualizar senha alterada (guardando a anterior no histórico). Verificar com testes Playwright de cadastro e de troca de senha.
- [x] 13.7 Implementar a senha gerada em campos de nova senha (com rascunho) e o preenchimento de cartão, identidade e TOTP. Verificar com testes Playwright.
- [x] 13.8 Fazer o popup (busca da origem atual, copiar, travar, status) seguindo o visual do app, configurar `update_url` do Firefox e documentar a instalação e a atualização no README. Verificar seguindo a documentação num perfil limpo de cada navegador.

## 14. Provedor de passkeys (passkey-provider)

- [x] 14.1 Implementar no `core` a criação de credencial (P-256 e Ed25519), `authenticatorData` (UP, BE e BS, contador 0, AAGUID), atestação `none` em CBOR e a asserção, com UV só para desbloqueio completo há menos de 5 minutos. Verificar com testes que validam a saída com `webauthn-rs` como RP e com um teste de UV com relógio injetado.
- [x] 14.2 Implementar o shim no MAIN world, a validação do RP ID contra a origem e a PSL no background, `crossOrigin`/`topOrigin` e a Permissions Policy em iframes. Verificar com testes que recusam RP ID de outro domínio, RP ID `com.br` e iframe sem permissão.
- [x] 14.3 Implementar a confirmação na própria aba (top layer, com checagem de visibilidade), a reverificação quando o site exige UV, a opção "Usar outro dispositivo" e as passkeys no menu inline. Verificar com testes Playwright contra uma página RP local: cadastro, login, fallback sem `NotAllowedError` e reverificação.
- [x] 14.4 Verificar manualmente o cadastro e o login com passkey em pelo menos dois sites reais (por exemplo, github.com e webauthn.io) e registrar o resultado no README.

## 15. Agente SSH (ssh-agent)

- [x] 15.1 Implementar a geração (Ed25519 e RSA 4096) e a importação de chaves OpenSSH, incluindo as protegidas por senha, sem tocar o arquivo original. Verificar com testes que importam chaves de exemplo e conferem a impressão digital com `ssh-keygen -lf`.
- [x] 15.2 Implementar o socket do agente (list e sign) só com as chaves marcadas "usar no agente", o desbloqueio sob demanda e a extensão `session-bind@openssh.com`. Verificar com `SSH_AUTH_SOCK=… ssh-add -l` e `ssh -T` contra um `sshd` de teste em contêiner, conferindo que o host de destino chega ao prompt.
- [x] 15.3 Implementar a confirmação por uso (processo identificado por pid + `starttime`, host de destino, "aprovar uma vez" e "lembrar até travar" por chave, host e sessão) e a recusa de pedidos encaminhados, a não ser que a chave permita encaminhamento. Verificar com testes de integração: outro host pede nova confirmação e um pedido via `ForwardAgent` é recusado.
- [x] 15.4 Implementar `omapasswd ssh setup` (mostrar e, com confirmação, acrescentar ao `~/.ssh/config`) e documentar a assinatura de commits com SSH. Verificar com `git commit -S` num repositório temporário e `git log --show-signature`.

## 16. Backup de Wi-Fi (wifi-backup)

- [x] 16.1 Implementar a detecção de NetworkManager ou iwd e o backup e a restauração via D-Bus do NetworkManager (sem duplicar, confirmando antes de substituir, marcando senhas guardadas no agente do usuário). Verificar nesta máquina (que usa NM) com uma rede de teste criada e removida, incluindo um SSID com acento e emoji.
- [x] 16.2 Implementar o `omapasswd-wifi-helper` (via pkexec, só `.psk`/`.open`, nome codificado no formato `=hex` do iwd, conteúdo restrito a `Passphrase`, `PreSharedKey`, `Hidden` e `AutoConnect`). Verificar com testes do helper sobre um diretório temporário, incluindo SSID com `../` e campos extras rejeitados, e manualmente numa VM ou máquina com iwd.
- [x] 16.3 Implementar a tela de Wi-Fi na GUI (lista do sistema e do cofre, backup e restauração em lote, autorização negada, "senha não disponível") e o QR code de rede. Verificar pelo harness e lendo o QR com um celular.

## 17. Senhas vazadas e Watchtower (breach-check)

- [x] 17.1 Implementar a consulta HIBP por prefixo com `Add-Padding`, o cache cifrado de 7 dias e o desligamento nas configurações. Verificar com um teste contra um servidor HTTP falso que confere que só o prefixo de 5 caracteres é enviado e que nada é enviado com a checagem desligada.
- [x] 17.2 Implementar a detecção local de senhas reutilizadas e fracas, os logins sem 2FA e a opção "Ignorar" até a senha mudar. Verificar com testes sobre um cofre de exemplo.
- [x] 17.3 Implementar a checagem ao salvar (aviso antes de concluir), a checagem semanal e a tela Watchtower na GUI. Verificar pelo harness com um cofre de exemplo contendo senhas vazadas e reutilizadas.

## 18. Importação, exportação e backup (data-import)

- [x] 18.1 Implementar o importador `.1pux` (logins, notas, cartões, identidades, TOTP, chaves SSH e anexos). Verificar com um arquivo de exemplo inventado nos testes.
- [x] 18.2 Implementar os importadores do CSV do Apple Senhas, do JSON do Bitwarden e do CSV genérico com mapeamento de colunas. Verificar com arquivos de exemplo para cada um.
- [x] 18.3 Implementar a prévia (contagem por tipo, itens convertidos em nota, cofre de destino), a detecção de duplicatas (pular, mesclar ou importar) e o lembrete de apagar a exportação. Verificar com um teste em que reimportar com "pular duplicatas" não cria itens.
- [x] 18.4 Implementar a exportação `.opwbackup` cifrada com senha (STREAM, gravação atômica) com restauração, e o JSON em claro com nova confirmação da senha mestra. Verificar com um teste de exportar e restaurar num servidor de teste novo, comparando todos os itens, anexos e históricos.
- [x] 18.5 Implementar o backup local automático semanal (chave derivada da senha mestra e da Secret Key, 8 cópias, execução no próximo desbloqueio se estiver travado), a verificação de backup e o lembrete de 90 dias. Verificar com um teste que restaura sem servidor só com senha e Secret Key, e com um teste da rotação de 8 cópias.
- [x] 18.6 Implementar os assistentes de importação, exportação e backups na GUI, com o seletor de arquivos via portal. Verificar pelo harness com um seletor falso injetado.

## 19. Verificação integrada

- [x] 19.1 Rodar um teste de ponta a ponta com dois clientes e um servidor em compose: cadastro por convite, pareamento por QR, item criado num cliente e visível no outro em menos de 10 segundos, conflito offline resolvido, compartilhamento e remoção de membro, e dispositivo revogado. Verificar com o script `tests/e2e.sh` passando.
- [x] 19.2 Rodar a suíte de servidor adversário de ponta a ponta (injetar época, injetar membro, rollback, omissão, rebaixar a KDF, trocar chave pública, bifurcar o cofre entre dois dispositivos, trocar a chave de identidade sem assinatura) contra clientes reais. Verificar que todos os casos geram alerta e nenhum altera dados, e que o fork é detectado na primeira comparação na rede local.
- [x] 19.3 Revisar a segurança: conferir no `pg_dump` do servidor de teste que não há texto em claro (busca por títulos e senhas conhecidas), que o socket rejeita outro UID e métodos fora do papel, que não há core dump do daemon e que o TLS negocia X25519MLKEM768. Registrar o resultado em `docs/threat-model.md`.
- [ ] 19.4 Fazer o dogfooding: implantar na VPS ou no homelab, importar os dados reais dos três gerenciadores, usar por uma semana no desktop com a extensão, o agente SSH e o bloqueio de tela, testar uma restauração do backup automático e registrar os problemas encontrados como novas mudanças OpenSpec.
- [x] 19.5 Capturar a tela do README pelo harness offscreen com o destaque padrão e dados inventados, e conferir que `just check` passa limpo.

## Workflow follow-up

- Arquivar a mudança (`/opsx:archive`) depois do dogfooding da 19.4.
- Abrir uma nova mudança OpenSpec para os apps mobile (crate `ffi` com UniFFI, Keystore e Secure Enclave, pareamento por QR, Android Credential Manager e iOS AuthenticationServices).
