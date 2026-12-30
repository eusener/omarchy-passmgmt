# omapasswd

![A janela do omapasswd: cofres à esquerda, a lista de itens no meio e o login aberto à direita](docs/images/omapasswd.png)

Gerenciador de senhas pessoal e auto-hospedado para o Omarchy, com criptografia
pós-quântica híbrida, sincronização zero-knowledge, extensão de navegador,
agente SSH, códigos 2FA, passkeys e backup de redes Wi-Fi.

**Novo por aqui?** O [manual do usuário](https://eusener.github.io/omarchy-passmgmt/manual.html) leva da instalação ao
uso do dia a dia, com a configuração e as dúvidas comuns.

> Em desenvolvimento. O plano completo está em
> `openspec/changes/archive/2026-12-04-build-omapasswd-v1/`.

| | |
|---|---|
| ![Detalhe de um cartão, com a prévia desenhada, o número agrupado, validade, código de segurança, tipo e banco](docs/images/cartao.png) | ![Detalhe de uma identidade, com as seções Pessoal, Documentos (CPF, RG, CNH e passaporte) e Endereço](docs/images/identidade.png) |
| **Cartão:** prévia, bandeira detectada pelo número e validade MM/AA | **Identidade:** CPF, RG, CNH e passaporte, com endereço brasileiro |
| ![O acesso rápido descendo da barra, com a busca "banco" e os atalhos de copiar](docs/images/acesso-rapido.png) | ![A Watchtower, com senhas vazadas, reutilizadas, fracas e logins sem 2FA](docs/images/watchtower.png) |
| **Acesso rápido:** desce da barra do Omarchy | **Watchtower:** vazadas, reutilizadas, fracas e sem 2FA |
| ![A tela de desbloqueio com a senha mestra e o login do sistema](docs/images/desbloqueio.png) | ![O popup da extensão no Chromium, com o login do site e os botões de copiar](docs/images/extensao.png) |
| **Desbloqueio:** senha mestra, chave de segurança ou digital | **Extensão:** logins, cartões, endereços e passkeys |

Os prints usam dados fictícios e saem de `desktop/tools/readme-shot.sh`.

## Instalação

São duas partes: o **app**, em cada computador (Arch ou Omarchy, com Hyprland), e o **servidor** de sincronização, numa VPS ou no homelab. Os dados viajam e ficam no servidor só cifrados pelos seus dispositivos.

O passo a passo para quem vai usar o app, com prints, está no [manual do usuário](https://eusener.github.io/omarchy-passmgmt/manual.html). Para subir e administrar o servidor, veja a página de [deploy e administração](https://eusener.github.io/omarchy-passmgmt/admin.html).

### 1. Servidor

Escolha um:

- **Dokploy:** crie um banco PostgreSQL no Dokploy (com os backups dele), depois um serviço Compose com este repositório e o Compose Path `./deploy/compose.dokploy.yaml`, defina `DOMAIN` e `DATABASE_URL` (a Internal Connection URL do banco) em Environment e ligue o domínio ao serviço `server`, porta 8080, com HTTPS. O Dokploy baixa a imagem pronta do servidor, sem compilar na VPS. Passo a passo em [docs/self-hosting.md › Dokploy](docs/self-hosting.md#dokploy).
- **Docker Compose com Caddy:** numa máquina com as portas 80 e 443 abertas:

  ```sh
  git clone https://github.com/eusener/omarchy-passmgmt.git omapasswd
  cd omapasswd/deploy
  cp .env.example .env && $EDITOR .env    # DOMAIN e POSTGRES_PASSWORD
  docker compose up -d
  ```

Depois, crie o convite da sua conta:

```sh
docker compose exec server omapasswd-server admin invite create --ttl 7d --note "eu"
```

### 2. App desktop

```sh
git clone https://github.com/eusener/omarchy-passmgmt.git omapasswd
cd omapasswd
bin/install        # makepkg -fsi e ativa o omapasswd.socket na sessão
```

`bin/install` compila o pacote `omapasswd` (CLI, daemon, app, host da extensão, regras do polkit e serviço do systemd) e o instala com o pacman. Para atualizar, `git pull && bin/install`. Cada build sobe a versão sozinho (veja [Versões](#versões)).

Abra o **Omapasswd** pelo lançador (`Super + Espaço`), escolha "Criar conta", informe o endereço do servidor, o convite e uma senha mestra, e confira a impressão digital do servidor com a que aparece em `omapasswd-server admin identity show`. **Imprima ou guarde o Emergency Kit:** ele tem a Secret Key, que, com a senha mestra, é a única forma de entrar num dispositivo novo ou abrir um backup.

### 3. Integração com o Omarchy (opcional)

- **Acesso rápido num atalho:** acrescente em `~/.config/hypr/bindings.lua`:

  ```lua
  o.bind("SUPER + CTRL + SLASH", "omapasswd quick access", "omapasswd quick")
  ```

- **Vidro no painel que desce da barra:** a regra de blur da camada `omapasswd`, em [Acesso rápido](#acesso-rápido).
- **Destravar com a digital:** `omarchy setup security fingerprint` e, no app, Configurações › Desbloqueio rápido.

### 4. Extensão do navegador

O pacote instala a extensão no Chrome, no Chromium e no Firefox: feche e abra o navegador. No Brave, carregue `/usr/share/omapasswd/extension/chromium` em `brave://extensions` (modo do desenvolvedor › Carregar sem compactação). Detalhes em [Extensão de navegador › Instalar](#instalar).

### 5. Bandeja e início com a sessão

O app inicia sozinho na bandeja da barra ao entrar no Omarchy, com um cadeado que mostra se o cofre está travado. Um ícone novo fica atrás da seta da bandeja: clique na seta e no alfinete ao lado do omapasswd para fixá-lo. O clique abre ou esconde a janela; o menu tem Abrir, Acesso rápido, Travar/Destravar, Sincronizar agora e Sair (que fecha o app até a próxima abertura ou sessão). "Destravar" desce da barra um painel pequeno, só com o desbloqueio, e deixa a janela como estava. Com o ícone ligado, fechar a janela só a esconde. Em Configurações › Barra e sessão, "Mostrar ícone na bandeja" e "Iniciar com a sessão" desligam cada coisa; a segunda vale só para o seu usuário (grava um `~/.config/autostart/omapasswd.desktop` com `Hidden=true`).

### 6. App Android (opcional)

O app do celular entra na mesma conta e funciona offline. A instalação é pelo APK da release; veja [Android](#android).

## Estrutura

| Caminho | O que é |
|---|---|
| `crates/core` | Núcleo: criptografia, modelo do cofre, sync, importadores |
| `crates/proto` | Tipos da API HTTP e do IPC local |
| `crates/omapasswd` | CLI, daemon local e host de native messaging |
| `crates/server` | Servidor de sincronização auto-hospedado |
| `crates/wifi-helper` | Helper privilegiado para perfis do iwd |
| `desktop/` | App desktop Qt/QML |
| `extension/` | Extensão para Chromium e Firefox |
| `crates/ffi` | Biblioteca do app Android (UniFFI sobre o `core`) |
| `mobile/android/` | App Android (Kotlin e Jetpack Compose) |
| `deploy/` | Docker Compose do servidor (com Caddy, ou para o Dokploy) |
| `docs/` | Modelo de ameaça, protocolo criptográfico, sync, auto-hospedagem |

## App desktop

`omapasswd open` abre a janela principal (ou `omapasswd` no lançador, Super + Espaço). A janela segue as cores do tema do Omarchy (fundos, textos, destaque e modo claro ou escuro), o arredondamento do Hyprland e o idioma escolhido em Configuração › Idioma, tudo ao vivo.

A janela é de vidro: translúcida, com o papel de parede e as janelas de trás desfocados pelo blur do Hyprland (`decoration:blur`, ligado no Omarchy). A opacidade sobe sozinha com papéis de parede claros, para o texto continuar legível. Sem Hyprland, com o blur desligado ou com "Transparência" desligada em Configurações › Aparência, a janela fica opaca, nas mesmas camadas do tema. A barra lateral filtra por favoritos e por categoria (logins, cartões, notas, identidades, redes Wi-Fi, chaves SSH), com a contagem de cada uma; o detalhe do item mostra a força da senha e o que a Watchtower achou nele.

Cartões e identidades têm formulários próprios. O cartão mostra uma prévia desenhada, com a bandeira e os últimos dígitos (nunca o número inteiro), agrupa o número conforme a bandeira, que é detectada pelo número (Visa, Mastercard, Elo, Amex e Hipercard), e confere o Luhn. Também usa validade e "válido desde" MM/AA, código de segurança de 3 ou 4 dígitos, tipo e banco. A identidade tem as seções Pessoal, Documentos (CPF com dígito verificador, RG com órgão e UF, CNH com categoria e validade, passaporte) e Endereço (CEP, número, bairro e UF numa lista, sem consulta na rede). Os avisos de formato nunca impedem salvar. Documentos vencidos aparecem marcados.

Qualquer item aceita anexos de até 50 MB ("Anexar arquivo…" na página do item). O anexo é cifrado com a chave do cofre, sobe ao servidor no sync antes do item que o cita e é baixado pelos outros dispositivos e membros do cofre. "Salvar…" grava uma cópia decifrada (modo 0600) onde você escolher.

| Atalho | O que faz |
|---|---|
| `Ctrl+F` | Buscar |
| `↑` `↓` e `Enter` | Navegar pela lista e abrir o item |
| `Ctrl+N` | Novo login (o botão `+` cria os outros tipos) |
| `Ctrl+E` / `Ctrl+S` / `Esc` | Editar, salvar e cancelar a edição |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Desfazer e refazer na edição |
| `Ctrl+C` | Copiar a senha (com texto selecionado, copia a seleção) |
| `Ctrl+Shift+C` | Copiar o usuário |
| `Ctrl+Alt+C` | Copiar o código 2FA |
| `Ctrl+R` | Sincronizar agora |
| `Ctrl+L` | Travar |
| `Ctrl+,` | Configurações |
| `?` | Mostrar os atalhos |
| `Q` | Sair (pergunta antes se houver edição não salva) |

### Travar junto com a tela

O cofre trava quando a tela do Omarchy trava (`omarchy system lock`, `Super + Ctrl + L` ou o bloqueio por inatividade). O daemon percebe o bloqueio pelo Hyprland, sem configuração. Se o Hyprland não estiver disponível, Configurações mostra "travar com a tela: inativo".

O pacote também traz um hook para o evento `lock` do Omarchy, que trava o cofre na hora em que a tela trava. O Omarchy ainda não dispara esse evento; se um dia disparar, o hook passa a valer sem atualizar nada. Para deixá-lo pronto, crie o link uma vez:

```sh
mkdir -p ~/.config/omarchy/hooks/lock.d
ln -s /usr/share/omapasswd/omarchy/lock-hook ~/.config/omarchy/hooks/lock.d/omapasswd
```

O hook não atrasa o bloqueio da tela e não inicia o serviço só para travar. Para desligar, apague o link.

### Acesso rápido

`omapasswd quick` abre a busca num painel que desce da barra do Omarchy: digite, escolha com as setas e copie com `Enter` ou `Ctrl+C` (senha), `Ctrl+Shift+C` (usuário) ou `Ctrl+Alt+C` (código 2FA). O painel sobe de volta depois de copiar, com `Esc` ou ao clicar fora; com o cofre travado, ele pede o desbloqueio primeiro. Os pedidos de outros programas (destravar para a extensão, o terminal ou o SSH, aprovar um terminal, uma assinatura SSH ou uma passkey) descem da barra do mesmo jeito. O de destravar diz quem pediu, aparece mesmo com o app na bandeja, fecha com `Esc` e expira em 90 segundos. Os painéis seguem o tema e as animações do Omarchy e não mudam nenhuma configuração dele.

O painel é uma superfície layer-shell (pacote `layer-shell-qt`) com o namespace `omapasswd`. Para ele ter o blur do vidro, como o menu e o dock, acrescente em `~/.config/hypr/looknfeel.lua` a regra que o pacote instala em `/usr/share/omapasswd/hypr/omapasswd.lua`:

```lua
hl.layer_rule({ match = { namespace = "^omapasswd$" }, blur = true, ignore_alpha = 0.3, no_anim = true, animation = "none" })
```

Sem a regra, o painel fica com a tinta mais forte, quase opaco.

O painel depende de o compositor aceitar superfícies layer-shell, como o Hyprland e o Sway. No X11, no GNOME ou com `OMAPASSWD_NO_PANEL=1`, os pedidos abrem num modal pequeno, com os mesmos campos, que pede para ficar acima das outras janelas, e o acesso rápido abre como janela comum, com o app id `omapasswd-quick`. No GNOME, o sistema decide a posição e pode abrir o modal sem foco, só com um aviso: clique nele antes de digitar.

Para abrir a busca com `Super + Ctrl + /` (livre nos atalhos padrão do Omarchy, ao lado do `Super + Shift + /` das senhas), acrescente em `~/.config/hypr/bindings.lua`:

```lua
o.bind("SUPER + CTRL + SLASH", "omapasswd quick access", "omapasswd quick")
```

### App do segundo plano

O ícone na bandeja, o início com a sessão, o acesso rápido e os pedidos são sempre de um app só: o atual ou, se estiver instalado, o app novo em Rust (`desktop-next/`, em desenvolvimento). A escolha fica nas Configurações do app novo, e o padrão é o atual.

- `omapasswd quick` abre o acesso rápido e `omapasswd tray` põe o ícone na bandeja, no app escolhido.
- Se o app novo não abrir, o atual assume: um pedido que ninguém mostrou em 5 segundos abre nele.
- `omapasswd-next --use-current` devolve o segundo plano ao app atual sem abrir janela.
- `OMAPASSWD_GUI=/caminho/do/app` vence a escolha nos comandos do terminal.

## Terminal

O `omapasswd` fala com o daemon local. Na primeira vez que um terminal pede segredos, um painel desce da barra e pede aprovação, com o app aberto, na bandeja ou fechado. Ela vale para aquela sessão de terminal por 10 minutos sem uso e cai quando o cofre trava. Todo comando aceita `--json`, termina com código 0 em sucesso e 1 em erro, e escreve os erros na saída de erro.

| Comando | O que faz |
|---|---|
| `omapasswd status` | Estado do cofre e do daemon |
| `omapasswd unlock` / `lock [--account ID]` | Destrava (senha pedida sem eco) ou trava |
| `omapasswd sync` | Sincroniza com o servidor |
| `omapasswd account list` / `add --server URL --email E` / `switch [E]` | Contas do dispositivo |
| `omapasswd vaults` | Cofres |
| `omapasswd list [--vault V]` / `search TEXTO` | Itens, sem segredos |
| `omapasswd get ITEM [--reveal]` | Um item (segredos ocultos sem `--reveal`) |
| `omapasswd read opw://cofre/item/campo` | Valor de um campo, sem quebra de linha |
| `omapasswd totp ITEM` | Código 2FA atual |
| `omapasswd create login --title T [--username U] [--url URL] (--generate-password \| --password-stdin)` | Cria um login |
| `omapasswd create note --title T < texto` | Cria uma nota segura |
| `omapasswd edit ITEM [--title] [--username] [--url] [--notes] [--password-stdin \| --generate-password] [--totp-stdin]` | Altera um item |
| `omapasswd delete ITEM` | Manda para a lixeira |
| `omapasswd generate [--length N] [--no-symbols] [--words N] [--pin N]` | Gera senha, frase-senha ou PIN |
| `omapasswd run [--env-file .env] [--env NOME=opw://…] -- comando` | Executa com segredos em variáveis de ambiente, escondidos na saída |
| `omapasswd skill install` | Instala a skill para agentes de código |
| `omapasswd open` / `quick` | Abre a janela principal ou a busca que desce da barra |

Senhas nunca entram por argumento (elas ficariam no histórico do shell): use `--password-stdin`, o prompt ou `--generate-password`.

```sh
# .env com referências em vez de valores
echo 'DATABASE_URL=opw://Dev/Postgres/url' > .env
omapasswd run --env-file .env -- ./app
```

## Agente SSH

As chaves SSH ficam no cofre (item "Chave SSH": gere uma Ed25519 ou RSA 4096, ou importe `~/.ssh/id_*`, inclusive com senha; o arquivo original não é alterado). O daemon expõe um agente compatível com o `ssh-agent` em `$XDG_RUNTIME_DIR/omapasswd/ssh-agent.sock`, com só as chaves marcadas "usar no agente".

```sh
omapasswd ssh setup        # mostra o trecho do ~/.ssh/config e pergunta antes de acrescentar
ssh-add -l                 # com SSH_AUTH_SOCK apontando para o agente
```

- Cada assinatura pede confirmação num painel que desce da barra, com a chave, o processo e o host de destino (o OpenSSH 8.9+ informa o host ao agente, e o nome vem do `known_hosts`). "Permitir até travar" vale para aquela chave, aquele host e aquela sessão de terminal; outro host pede de novo.
- Pedidos por encaminhamento (`ssh -A`) são recusados, a não ser que a chave tenha "permitir encaminhamento"; então cada uso pede confirmação mostrando o host intermediário e o de destino.
- Com o cofre travado, o `ssh` faz o painel pedir o desbloqueio antes.
- Vários pedidos aparecem um por vez, com 90 segundos cada. `Ctrl+C` no comando retira o pedido dele, `Esc` nega o que está na tela, e travar o cofre recusa todos.

### Assinar commits com SSH

```sh
git config --global gpg.format ssh
git config --global user.signingkey "key::$(omapasswd get "Notebook" --json | jq -r .item.data.public_key)"
git config --global commit.gpgsign true
# Para o git log --show-signature reconhecer as próprias assinaturas:
echo "$(git config user.email) $(git config user.signingkey | sed 's/^key:://')" >> ~/.ssh/allowed_signers
git config --global gpg.ssh.allowedSignersFile ~/.ssh/allowed_signers
```

Com `SSH_AUTH_SOCK` (ou o `IdentityAgent` do `ssh setup`) apontando para o agente, `git commit -S` assina pelo omapasswd, e a confirmação mostra "um commit do Git". No GitHub, cadastre a mesma chave pública como "Signing key".

## Wi-Fi

A tela Wi-Fi do app lista as redes salvas no computador e as do cofre. Marque as redes e escolha "Fazer backup" para guardá-las como itens Rede Wi-Fi (uma rede que já está no cofre é atualizada, não duplicada), ou "Restaurar" numa máquina nova. Antes de trocar a senha de uma rede que já existe no sistema, o app pergunta; IP, DNS e o resto da configuração dela não mudam. Cada rede do cofre tem um QR code para o celular de visitas entrar sem digitar a senha.

- **NetworkManager:** tudo vai pelo D-Bus, e o polkit pede sua senha se a política do sistema exigir. Redes com a senha guardada no chaveiro da sessão (e não no sistema) aparecem como "senha não disponível para backup".
- **iwd:** a lista vem do D-Bus do iwd; para ler as senhas e gravar perfis em `/var/lib/iwd`, o app chama o `omapasswd-wifi-helper` pelo `pkexec`, que pede a senha de administrador. O helper só lê e grava arquivos `.psk` e `.open`, com o nome no formato do iwd, e só as chaves `Passphrase`, `PreSharedKey`, `Hidden` e `AutoConnect`.
- Redes corporativas (802.1X) e WEP ficam de fora.

O teste com o NetworkManager de verdade cria e apaga redes de teste, por isso não roda no `just check`: `cargo test -p omapasswd --test wifi_nm -- --ignored`.

## Watchtower

A Watchtower, na barra lateral, lista as senhas vazadas, as reutilizadas (agrupadas por senha) e as fracas, e os logins de sites com domínio público que não têm código 2FA nem passkey. "Corrigir" abre o item já em edição; "Ignorar" tira o item da lista até a senha dele mudar (para uma senha de teste, por exemplo).

- **Vazamentos:** a checagem consulta a base Pwned Passwords por k-anonimato. Só os 5 primeiros caracteres hexadecimais do SHA-1 de cada senha saem do computador, com o preenchimento de respostas ligado; a comparação com o resto do hash é feita aqui. As respostas ficam num cache local cifrado por 7 dias.
- **Quando:** ao salvar um login com senha nova (se ela aparece em vazamentos, o app avisa antes de concluir e oferece gerar outra), uma vez por semana com o cofre destravado (se estiver travado na hora, logo depois do desbloqueio) e no botão "Checar agora".
- **Desligar:** em Configurações › Verificar senhas vazadas. Desligada, nenhuma consulta é feita; reutilizadas, fracas e logins sem 2FA continuam sendo analisados localmente.

## Importar, exportar e backups

A tela "Importar e backups" traz os itens de outros gerenciadores e cuida das cópias de segurança.

- **Importar:** `.1pux` do 1Password (logins, senhas, cartões, notas, identidades, documentos, chaves SSH, roteadores, TOTP e anexos), CSV do Apple Senhas, JSON não cifrado do Bitwarden (as pastas viram tags) e qualquer CSV, com a associação de cada coluna a um campo. A prévia mostra quantos itens de cada tipo entram, quais viram Nota segura por não ter equivalente (com todos os campos preservados) e quais já existem no cofre (mesmo título, site e usuário), para pular, mesclar ou importar mesmo assim. Cancelar não grava nada. O arquivo importado nunca é alterado; no fim, o app lembra de apagá-lo.
- **Exportar** a conta ou um cofre: um `.opwbackup` cifrado com uma senha escolhida (XChaCha20-Poly1305 em blocos de 64 KiB, chave Argon2id), que restaura itens, anexos e histórico em qualquer conta, ou um JSON em claro, que pede a senha mestra de novo e mostra o aviso de risco. A gravação é atômica e o arquivo fica com modo 0600.
- **Backup automático:** toda semana, com o cofre destravado (ou logo no próximo desbloqueio), uma cópia cifrada de cada conta vai para `~/.local/share/omapasswd/backups/` ou para a pasta escolhida, mantendo as 8 últimas. Ela abre só com a senha mestra e a Secret Key do Emergency Kit, sem servidor e sem outra senha. "Verificar backup" decifra o mais recente em memória; depois de 90 dias sem verificação, o app lembra.
- **Sem servidor:** `omapasswd backup decrypt <arquivo> --out dados.json` decifra um backup (de senha ou do Kit) direto no terminal, sem daemon. O JSON sai em claro: apague-o depois.

Backups antigos continuam exigindo o Emergency Kit da época em que foram feitos (por exemplo, depois do fluxo de conta comprometida ou de uma troca de senha mestra).

## Extensão de navegador

A extensão preenche logins, cartões, endereços e códigos 2FA, oferece senha gerada em cadastros e pergunta se quer salvar um login novo ou atualizar uma senha alterada. Ela fala só com o app local (native messaging pelo `omapasswd native-host`) e não guarda segredos no navegador.

- **Logins** correspondem ao domínio registrável do frame que pede (`gist.github.com` recebe o login de `github.com`, mas `github.com.login-seguro.example` não), ou ao host exato quando o item pede. Fora de HTTPS, só `localhost`, ou itens com "permitir HTTP" (roteadores), com aviso.
- **Cartões e códigos 2FA** só são preenchidos depois de um clique numa janela da extensão, fora do alcance da página.
- **Proteção contra clickjacking:** antes de preencher, a extensão confere que o campo e o próprio menu estão visíveis, opacos e sem nada por cima. Num menu transparente, coberto por um banner ou num campo invisível, nada é preenchido.
- `Ctrl+Shift+L` preenche o login da página (ou abre o menu, se houver mais de um). O atalho muda em `chrome://extensions/shortcuts` ou, no Firefox, em Complementos › Gerenciar atalhos.

Navegadores instalados por Flatpak ou Snap não conseguem executar o host nativo: use o Chromium, o Brave ou o Firefox do pacman.

### Passkeys

Quando um site pede para criar uma passkey, a extensão pergunta, na própria aba, se quer salvá-la no omapasswd (e em qual cofre). No login, ela lista as passkeys do site; em sites com preenchimento condicional, as passkeys aparecem no menu do campo de usuário. "Usar outro dispositivo" passa o pedido ao fluxo do próprio navegador (chave de segurança ou celular).

- As chaves (P-256 ou Ed25519) são geradas no dispositivo e ficam num item Passkey, sincronizado e compartilhável como qualquer outro item.
- O RP ID tem de ser o host do site ou um domínio registrável dele, nunca um sufixo público como `com.br`. Num iframe, a página precisa permitir `publickey-credentials-get`/`create`.
- A verificação do usuário (UV) só é informada ao site até 5 minutos depois de um desbloqueio completo (senha, chave FIDO2 ou autenticação do sistema). Se o site exigir UV depois disso, o omapasswd pede a autenticação do sistema antes de assinar.

**Testado em sites reais** (Chromium, novembro de 2026): cadastro e login com passkey funcionam em [webauthn.io](https://webauthn.io) e em [github.com](https://github.com). O GitHub sobrescreve os métodos da credencial (`toJSON`), o que o omapasswd passou a permitir depois desse teste.

### Instalar

O pacote `omapasswd` instala o host nativo para Chromium, Chrome, Brave e Firefox, copia a extensão para `/usr/share/omapasswd/extension/` e a instala nos navegadores:

| Navegador | Como |
|-----------|------|
| Chrome e Chromium | `.crx` assinado em `/usr/share/omapasswd/extension/omapasswd.crx`, apontado por um `<id>.json` (`external_crx`, `external_version`) em `/usr/share/google-chrome/extensions/`, `/opt/google/chrome/extensions/` e `/usr/share/chromium/extensions/`. O navegador instala em todos os perfis ao abrir, atualiza quando o `external_version` sobe e remove quando o arquivo some. Verificado no Chrome e no Chromium 159. |
| Firefox | `.xpi` assinado no AMO em `/usr/lib/firefox/browser/extensions/extension@omapasswd.dev.xpi` (escopo da aplicação). Ainda não verificado num Firefox real; se não aparecer, instale o `.xpi` da página de releases (Complementos › engrenagem › Instalar de arquivo). |
| Brave e outros | À mão: `brave://extensions` › Modo do desenvolvedor › Carregar sem compactação › `/usr/share/omapasswd/extension/chromium`. |

O ID no Chromium é `cjlgafjmohgphialochobbgifkkdbkin`, fixado pela chave em `CHROMIUM_KEY` (`extension/src/manifest.ts`). A chave privada só existe no segredo `CHROMIUM_CRX_KEY` do repositório e numa cópia fora dele; o `extension/scripts/pack-crx.mjs` recusa qualquer outra. O host nativo ainda aceita o ID antigo, `jplaacjndnnlppcdgafkfepeccmhibof`, da extensão carregada à mão: o app avisa quando ela se conecta, para que seja removida em `chrome://extensions`.

**Build local:** sem a chave do `.crx` e sem o `.xpi` assinado, o `pkgbuild/extension-files` baixa os dois da última release e só os usa se o `SHA256SUMS` dela estiver assinado pela chave das releases (`1D94BD5B20DDB3DC57B83E84D3A46EFF3C0440FB`) e o hash conferir. Senão, o pacote sai sem a extensão daquele navegador, e o makepkg e o pacman avisam. `tests/extension-files.sh` cobre esses casos com chaves de teste.

**Firefox sem assinatura:** para testar, use `about:debugging` › Este Firefox › Carregar extensão temporária e escolha `/usr/share/omapasswd/extension/firefox/manifest.json` (ela some ao fechar o navegador).

### Atualizar

**Chrome e Chromium:** atualizar o pacote troca o `.crx` e sobe o `external_version`; o navegador instala a versão nova ao reiniciar.

**Brave (carregada à mão):** atualizar o pacote atualiza os arquivos em `/usr/share/omapasswd/extension/chromium`; o navegador carrega a versão nova ao reiniciar (ou no botão de recarregar em `brave://extensions`).

**Firefox:** o manifest aponta `update_url` para o `updates.json` da última release do GitHub, e o Firefox procura versões novas sozinho. O `.xpi` assinado e o `updates.json` saem do workflow de release (veja [Publicar uma versão](#publicar-uma-versão)).

### Desenvolver

```sh
cd extension
npm test           # detecção de formulários e porta nativa (vitest)
npm run test:e2e   # Chromium do sistema com um host nativo falso (Playwright)
```

## Android

O app Android acessa os mesmos cofres do desktop: lista, busca, copia com limpeza automática da área de transferência, mostra códigos 2FA, cria e edita itens, anexa arquivos, gera senhas, mostra a Watchtower e compartilha cofres. Ele funciona offline e manda as mudanças na próxima conexão. Destrava com a senha mestra ou com a digital (ou o rosto), e trava ao apagar a tela, ao sair do app e depois do tempo de inatividade.

**Requisitos:** Android 14 ou mais novo e um bloqueio de tela (PIN, padrão ou senha). A Secret Key fica guardada no Android Keystore, que só a libera com o aparelho destravado. Sem bloqueio de tela, o app não entra na conta.

**Instalar:**

1. Baixe o `omapasswd-X.Y.Z.apk` e o `SHA256SUMS` da [última release](https://github.com/eusener/omarchy-passmgmt/releases/latest).
2. Confira o hash num computador: `sha256sum --check --ignore-missing SHA256SUMS`. Para ter certeza de que a lista é do projeto, confira também a assinatura dela: baixe o `SHA256SUMS.sig` e rode `gpg --verify SHA256SUMS.sig SHA256SUMS`, com a chave das releases importada (veja [Publicar uma versão](#publicar-uma-versão)).
3. Opcional: `apksigner verify --print-certs omapasswd-X.Y.Z.apk` mostra o certificado `CN=omapasswd`, com SHA-256 `d1914ed15df469716c371bd3d33ca7c0e1b743e29e3822fd12d4855e64a3b247`. Toda versão sai com esse mesmo certificado, e por isso o Android aceita a atualização por cima, sem perder os dados.
4. Passe o APK para o celular e abra-o. O Android pede para permitir a instalação vinda daquele app (o navegador ou o gerenciador de arquivos).

**Entrar:** no desktop, abra "Adicionar dispositivo" e leia o QR com o celular. Outras formas: o Emergency Kit (digitando servidor, e-mail e Secret Key, ou lendo o QR do Kit) ou uma conta nova com um convite. Em todas, o último passo é a senha mestra.

**Atualizar:** baixe o APK da versão nova e instale-o por cima. Os dados ficam.

**Ainda não tem**, e fica para as próximas versões: preenchimento automático em outros apps, provedor de passkeys do Android, Wi-Fi (conectar a uma rede do cofre e o QR de visitas), agente SSH para o Termux e publicação na Google Play.

## Testes

- `just check`: formatação, clippy e todos os testes (Rust, desktop e extensão). Os testes do daemon e do servidor usam o PostgreSQL de teste em `127.0.0.1:55432` (ou `TEST_DATABASE_URL`). Eles incluem a suíte de servidor adversário (`crates/omapasswd/tests/adversarial.rs`) e a conferência do `pg_dump` sem texto em claro (`security_review.rs`).
- `tests/e2e.sh`: sobe o `deploy/compose.yaml` num projeto à parte (portas 18080 e 18443) e roda dois clientes e uma segunda conta contra ele. Cobre convite, pareamento por QR, sync em segundo plano, conflito offline, compartilhamento, remoção de membro, revogação e o TLS com X25519MLKEM768. No fim, derruba tudo, inclusive os volumes.
- `tests/e2e-dokploy.sh`: o mesmo, com o `deploy/compose.dokploy.yaml` atrás de um Traefik chamado `dokploy-traefik`, com as labels que o Dokploy injeta (porta 19443). Compila a imagem do código atual, e confere também os limites do contêiner, a memória com anexos grandes e que um deploy sem imagem não para o servidor.
- `tests/server-image.sh IMAGEM`: confere a imagem do servidor (só o sistema base e o binário, sem root, no ar com um PostgreSQL temporário). O workflow `.github/workflows/server-image.yml` o roda nos PRs e antes de publicar.
- App Android (em `mobile/android`): `./gradlew :app:testDebugUnitTest :app:verifyRoborazziDebug :app:lintDebug` roda os testes na JVM (Robolectric), confere as capturas de tela e roda o lint. `tools/connected-test.sh` roda os testes instrumentados num emulador ou aparelho no `adb`, com o servidor de teste no ar. O workflow `.github/workflows/android.yml` roda tudo isso e o `cargo test --workspace` a cada mudança em `mobile/`, `crates/` ou `Cargo.*`.
- Opcionais, com rede: `cargo test -p omapasswd-core -- --ignored real_api interop` (API de senhas vazadas e TLS híbrido com a Cloudflare).

O resultado da revisão de segurança está em `docs/threat-model.md`.

## Versões

A versão mora no arquivo `VERSION` e segue o versionamento semântico. Cada build do pacote (`makepkg` ou `bin/install`) roda `bin/version-bump`, que olha os commits desde a última tag `vX.Y.Z`:

| Commit | Sobe |
|---|---|
| `tipo!: ...` no título, ou `BREAKING CHANGE:` no corpo | major (1.4.2 → 2.0.0) |
| `feat: ...` ou `feat(escopo): ...` | minor (1.4.2 → 1.5.0) |
| qualquer outro (`fix:`, `docs:`, `chore:`...) | patch (1.4.2 → 1.4.3) |

Sem commits novos, a versão fica. A versão nova vai para o `Cargo.toml`, o `Cargo.lock`, a extensão, o `PKGBUILD` e a imagem do `deploy/compose.dokploy.yaml`, num commit `chore(release): X.Y.Z` com a tag `vX.Y.Z`; outras mudanças em andamento ficam fora dele. `bin/version-bump --dry-run` mostra a próxima versão sem gravar, e `OMAPASSWD_NO_BUMP=1 makepkg -f` refaz o pacote sem subir.

### Publicar uma versão

O push da tag `vX.Y.Z` publica a imagem do servidor, `ghcr.io/eusener/omapasswd-server:X.Y.Z`, pelo workflow `.github/workflows/server-image.yml`, sempre e sem outros segredos. É ela que o Dokploy baixa. Uma versão publicada não muda. Se a publicação falhar, repita em Actions › server-image › Run workflow, com a tag. O resto da release é à parte:

O workflow `.github/workflows/release.yml` monta a release da tag `vX.Y.Z` num Arch limpo, com `bin/release-build`:

- o pacote `omapasswd-X.Y.Z-1-x86_64.pkg.tar.zst` e o banco do repositório pacman `omapasswd` (`omapasswd.db`, `omapasswd.files`), tudo assinado com GPG, mais a chave pública `omapasswd-keyring.asc`;
- o `.xpi` do Firefox assinado no AMO (canal unlisted) e o `updates.json` que aponta para ele;
- o `.crx` do Chromium, assinado com a chave da extensão (o mesmo que vai no pacote);
- o APK do app Android, `omapasswd-X.Y.Z.apk`, assinado com a chave de release (esquemas v2 e v3) num job à parte, `android`. O job `build` depende dele: sem o APK, não há release;
- o `SHA256SUMS` de todos os arquivos e a assinatura GPG dele, `SHA256SUMS.sig`, que o build local confere antes de usar o `.crx` e o `.xpi`.

O `.xpi` é assinado antes de o pacote ser montado, para que o pacote instale a extensão desta mesma versão.

Dessa parte, nada é publicado por padrão. No push de uma tag, ele só roda com a variável do repositório `RELEASE_ENABLED=true`. Em Actions › release › Run workflow, ele monta os arquivos e os guarda como artefato do workflow; a release só é criada com "publish" marcado. Publicar exige os segredos `PACMAN_GPG_PRIVATE_KEY`, `PACMAN_GPG_KEY_ID`, `AMO_JWT_ISSUER`, `AMO_JWT_SECRET` e `CHROMIUM_CRX_KEY` (a chave privada da extensão, em PEM). Sem eles, o build sai sem assinatura, sem `.xpi` e sem `.crx`, só para conferir. O APK é diferente: o job `android` falha sem os quatro segredos `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` e `ANDROID_KEY_PASSWORD`, e com ele o workflow inteiro, porque a release nunca leva um APK sem assinatura.

**Chaves de release e backup.** Três chaves assinam as releases, e cada uma fica no segredo do GitHub e numa cópia fora do repositório:

| Chave | Cópia local | Segredos |
|---|---|---|
| GPG do repositório pacman (Ed25519, `1D94BD5B…3C0440FB`) | `~/.gnupg` | `PACMAN_GPG_PRIVATE_KEY`, `PACMAN_GPG_KEY_ID` |
| Extensão no Chromium (RSA, PEM) | `~/.config/omapasswd-release/chromium-extension.pem` | `CHROMIUM_CRX_KEY` |
| App Android (keystore PKCS12, alias `omapasswd`) | `~/.config/omapasswd-release/android-release.jks`, com as senhas em `android-release.env` | `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` |

Guarde as três juntas num backup cifrado fora desta máquina (`gpg --armor --export-secret-keys 1D94BD5B20DDB3DC57B83E84D3A46EFF3C0440FB` e a pasta `~/.config/omapasswd-release/`). Perder uma delas tem custo: sem a do Android, as próximas versões não instalam por cima das antigas, e quem usa o app teria de desinstalar e entrar de novo. Sem a da extensão, o ID dela no Chromium muda. Sem a GPG, cada máquina precisa confiar numa chave nova.

Para cadastrar os segredos do Android a partir da cópia local:

```sh
. ~/.config/omapasswd-release/android-release.env
base64 -w0 ~/.config/omapasswd-release/android-release.jks | gh secret set ANDROID_KEYSTORE_B64
printf %s "$ANDROID_KEYSTORE_PASSWORD" | gh secret set ANDROID_KEYSTORE_PASSWORD
printf %s "$ANDROID_KEY_ALIAS" | gh secret set ANDROID_KEY_ALIAS
printf %s "$ANDROID_KEY_PASSWORD" | gh secret set ANDROID_KEY_PASSWORD
```

Para testar o build sem o GitHub, num Arch como usuário comum: `bin/release-build /tmp/release` (com `GPGKEY=<id>` para assinar, `OMAPASSWD_CRX_KEY=<pem>` para o `.crx` e `OMAPASSWD_SIGNED_XPI=<xpi>` para o `.xpi`).

Depois de publicada, uma máquina instala pelo repositório assim:

```sh
curl -LO https://github.com/eusener/omarchy-passmgmt/releases/latest/download/omapasswd-keyring.asc
sudo pacman-key --add omapasswd-keyring.asc
sudo pacman-key --lsign-key 1D94BD5B20DDB3DC57B83E84D3A46EFF3C0440FB
```

Antes do `--lsign-key`, confira que a chave baixada tem essa impressão digital (`gpg --show-keys omapasswd-keyring.asc`). É a chave `omapasswd repository signing key` (Ed25519).

Depois, no `/etc/pacman.conf`:

```ini
[omapasswd]
Server = https://github.com/eusener/omarchy-passmgmt/releases/latest/download
```

Daí, `sudo pacman -Sy omapasswd`, e `pacman -Syu` traz as versões novas.


## Licença

MIT
