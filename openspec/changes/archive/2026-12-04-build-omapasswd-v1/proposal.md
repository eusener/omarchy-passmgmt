# Proposal

## Why

Quero um gerenciador de senhas pessoal com o polimento do 1Password e do Apple Senhas, mas auto-hospedado e com dados que eu controlo de ponta a ponta, sem depender de assinatura nem de um fornecedor. Hoje senhas, códigos 2FA, chaves SSH, passkeys e senhas de Wi-Fi ficam espalhados em ferramentas diferentes. A criptografia precisa resistir também a ataques futuros com computadores quânticos ("guarde agora, decifre depois").

## What Changes

Projeto novo (greenfield). Esta mudança entrega a v1 do **omapasswd**:

- **Servidor de sincronização auto-hospedado** (Rust + PostgreSQL atrás de HTTPS, deploy via Docker em VPS/homelab, acessível de qualquer lugar). Ele é *zero-knowledge*: só armazena dados cifrados.
- **Várias contas no mesmo servidor**, isoladas entre si, com cadastro só por convite e **cofres compartilhados** entre contas, cifrados de ponta a ponta. Há três permissões (ler, escrever, gerenciar), e tanto as entregas de chave quanto as mudanças de membros são assinadas e verificadas pelos clientes, para que nem um servidor comprometido consiga ler ou alterar os cofres.
- **Criptografia pós-quântica híbrida**: chaves simétricas de 256 bits para os dados e troca de chaves híbrida clássica + ML-KEM para compartilhar cofres e proteger o transporte.
- **Desbloqueio**: senha mestra + Secret Key (com Emergency Kit) no primeiro acesso de cada dispositivo. Nos dispositivos já cadastrados, o cofre também destrava com chave de segurança FIDO2 USB/NFC ou com a autenticação do sistema (desbloqueio rápido).
- **Identidade do servidor estilo SSH**: o servidor tem uma chave de assinatura que os clientes fixam no primeiro acesso, autenticando-o mesmo com certificado autoassinado. Ele assina as cabeças do histórico de cada cofre, e os dispositivos da conta comparam essas cabeças entre si (no pareamento por QR e automaticamente na rede local) para detectar, com prova, um servidor que mostre versões diferentes do cofre a cada dispositivo.
- **Resiliência**: backup local automático cifrado, restaurável sem o servidor; inclusão de um dispositivo novo por QR a partir de outro já logado; e um fluxo de "conta comprometida" que troca a Secret Key e todas as chaves.
- **Itens do cofre**: logins, notas seguras, cartões, identidades, arquivos anexos, chaves SSH, redes Wi-Fi e passkeys, além de gerador de senhas, busca e histórico de versões.
- **App desktop para Omarchy** (Qt/QML, segue o tema e o idioma do Omarchy, guiado pelo teclado), com acesso rápido por atalho global.
- **Integração com o terminal**: CLI para ler segredos, injetar variáveis de ambiente em comandos e fazer scripts.
- **Extensão de navegador** (Chromium/Brave e Firefox) para preencher automaticamente, salvar logins novos e atualizar senhas alteradas. Ela fala com o app local via native messaging.
- **Provedor de passkeys**: criar e usar passkeys de sites (WebAuthn) guardadas no cofre.
- **Agente SSH** embutido, que serve as chaves do cofre com confirmação de uso.
- **Códigos 2FA (TOTP)**, cadastrados por URI `otpauth://` ou QR code capturado da tela.
- **Backup e restauração de senhas Wi-Fi** do NetworkManager e do iwd.
- **Checagem de senhas vazadas** (Have I Been Pwned por k-anonimato) e de senhas fracas ou reutilizadas.
- **Importação** de 1Password (.1pux), Apple Senhas (CSV), Bitwarden (JSON) e CSV genérico, além de exportação.

Fora de escopo nesta mudança: apps mobile Android/iOS (ficam para uma segunda etapa, mas o núcleo é projetado para ser reaproveitado), desktop para macOS e Windows, autopreenchimento fora do navegador, CA SSH, monitoramento de vazamento por e-mail e qualquer recurso de monetização ou multi-tenant em escala.

## Capabilities

### New Capabilities

- `vault-crypto`: hierarquia de chaves, criptografia pós-quântica híbrida dos dados e do compartilhamento, Secret Key, Emergency Kit, rotação de chaves e recuperação de conta comprometida.
- `vault-unlock`: desbloqueio por senha mestra + Secret Key, por chave FIDO2 e pela autenticação do sistema; bloqueio automático integrado ao Omarchy; proteção da memória; sessão local compartilhada por app, CLI, navegador e agente SSH.
- `vault-items`: tipos de item, CRUD, anexos, gerador de senhas, busca, favoritos e histórico de versões.
- `accounts`: cadastro por convite, várias contas isoladas por servidor, dispositivos autorizados e administração do servidor auto-hospedado.
- `vault-sharing`: cofres compartilhados entre contas, com permissões e revogação.
- `sync`: sincronização offline-first entre dispositivos e o servidor, com resolução de conflitos sem perda de dados, integridade verificada e detecção de bifurcação por comparação entre dispositivos.
- `desktop-app`: app desktop Omarchy, com navegação, acesso rápido, convenções de tema, idioma e teclado.
- `cli`: integração com o terminal (ler, listar, gerar, injetar segredos em comandos, saída JSON).
- `browser-extension`: preenchimento automático, salvar logins e atualizar senhas em Chromium e Firefox.
- `passkey-provider`: criação e autenticação com passkeys de sites guardadas no cofre.
- `ssh-agent`: geração e importação de chaves SSH e agente SSH com confirmação de uso.
- `totp`: códigos 2FA baseados em tempo, com cadastro por URI ou QR code.
- `wifi-backup`: backup das redes Wi-Fi do sistema para o cofre e restauração.
- `breach-check`: checagem de senhas vazadas, fracas e reutilizadas.
- `data-import`: importação de outros gerenciadores, exportação dos dados e backup local automático.

### Modified Capabilities

Nenhuma (projeto novo, sem specs existentes).

## Impact

- **Código novo**: núcleo Rust (criptografia, modelo do cofre, cliente de sync, importadores), daemon local, CLI, servidor Rust, app desktop Qt/QML, extensão WebExtension em TypeScript e empacotamento (PKGBUILD para Arch/Omarchy, imagem Docker + compose para o servidor).
- **Dependências**: Rust stable (via mise; ainda não está instalado nesta máquina), Qt 6 (já disponível), PostgreSQL 16+, bibliotecas de ML-KEM/ML-DSA, Argon2id, XChaCha20-Poly1305 e libfido2.
- **Omarchy**: o bloqueio de tela do Omarchy (`omarchy-system-lock`) não emite o sinal `Lock` do logind, então o daemon detecta o bloqueio pelo Hyprland e o pacote deixa pronto um hook para um evento `lock` do Omarchy, que ainda não existe.
- **Rede local**: a comparação entre dispositivos usa DNS-SD (avahi, já ativo no Omarchy) e a porta 47630/tcp. O ufw do Omarchy bloqueia conexões de entrada, então o usuário precisa liberar a porta para a rede local; o app mostra o comando e não altera o firewall.
- **Sistema**: unidade systemd de usuário para o daemon, manifests de native messaging para cada navegador, socket do agente SSH em `$XDG_RUNTIME_DIR`, acesso ao NetworkManager via D-Bus e, para o iwd, um helper com privilégio via polkit.
- **Serviços externos**: API Pwned Passwords do HIBP (só prefixos de hash).
