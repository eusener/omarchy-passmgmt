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

A task 19.3 confere estas garantias contra o sistema implementado e registra o resultado aqui.
