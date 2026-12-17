# Auto-hospedando o servidor do omapasswd

O servidor guarda só dados cifrados e assinados pelos seus dispositivos. Mesmo assim, ele precisa de HTTPS, de backup e de atualizações. Este guia cobre uma VPS ou um homelab com Docker.

## Requisitos

- Docker com o plugin Compose.
- Um domínio apontando para a máquina (registro A/AAAA), com as portas 80 e 443 acessíveis. Para homelab sem porta aberta, veja "Homelab" abaixo.
- 1 GB de RAM e alguns GB de disco bastam para uso pessoal.

## Primeira instalação

```sh
git clone <este repositório> omapasswd
cd omapasswd/deploy
cp .env.example .env
$EDITOR .env      # DOMAIN e POSTGRES_PASSWORD (openssl rand -base64 32)
docker compose up -d
docker compose ps # os quatro serviços devem estar "running"
```

O Caddy obtém o certificado do Let's Encrypt sozinho na primeira requisição. Confira:

```sh
curl https://SEU-DOMINIO/healthz          # ok
echo | openssl s_client -connect SEU-DOMINIO:443 -groups X25519MLKEM768 2>&1 | grep group
# Negotiated TLS1.3 group: X25519MLKEM768   (troca de chaves pós-quântica híbrida)
```

## Dokploy

Para quem já usa o [Dokploy](https://dokploy.com), o `deploy/compose.dokploy.yaml` traz só o servidor, sem o Caddy: o HTTPS fica com o Traefik do Dokploy, e o PostgreSQL é um serviço de banco do próprio Dokploy, com os backups agendados dele.

1. **Create Service › Database › PostgreSQL**, de preferência na versão 17, com usuário e banco `omapasswd` e uma senha forte (`openssl rand -base64 32`). Não exponha a porta externa: o servidor chega ao banco pela `dokploy-network`. Anote a **Internal Connection URL** (`postgresql://omapasswd:SENHA@NOME-INTERNO:5432/omapasswd`).
2. No mesmo banco, em **Backups**, cadastre um destino S3 (em **Settings › S3 Destinations**) e agende o backup diário. O dump guarda só dados cifrados. Use um destino fora da VPS.
3. **Create Service › Compose**, no mesmo projeto, com este repositório como fonte (Git ou GitHub) e **Compose Path** `./deploy/compose.dokploy.yaml`.
4. Em **Environment**, cole as variáveis do `deploy/.env.dokploy.example` e ajuste-as (o `deploy/.env.example` é do outro compose, com Caddy e banco próprio):

   ```sh
   DOMAIN=senhas.exemplo.com
   DATABASE_URL=postgresql://omapasswd:SENHA@NOME-INTERNO:5432/omapasswd
   # Opcional:
   # ATTEST_TLS_ADDR=dokploy-traefik:443
   ```

5. Em **Domains**, adicione o `DOMAIN` para o serviço `server`, porta `8080`, com HTTPS e o certificado do Let's Encrypt. **O domínio cadastrado aqui precisa ser idêntico ao `DOMAIN` do Environment** (por exemplo, `senhas.exemplo.com` nos dois, e não `exemplo.com` num e `senhas.exemplo.com` no outro). Se forem diferentes, o servidor não consegue atestar o certificado, e o app diz que o servidor está mal configurado. Veja [Servidor mal configurado](#servidor-mal-configurado-ou-certificado-não-atestado).
6. **Deploy**. Confira com `curl https://SEU-DOMINIO/healthz` (responde `ok`) e, no terminal do contêiner `server`, com `omapasswd-server admin identity check` (termina em "vale para SEU-DOMINIO"). Logo depois do primeiro deploy, enquanto o Let's Encrypt emite o certificado, o `check` pode mostrar o certificado padrão do Traefik: espere um minuto e rode de novo. Depois, crie o primeiro convite num terminal do contêiner `server` (pelo terminal de contêiner do Dokploy, ou `docker exec` no host):

   ```sh
   omapasswd-server admin invite create --ttl 7d --note "eu"
   ```

7. **Guarde a chave de identidade.** Ela fica no volume `server-data`, fora do backup do banco, e só muda com `omapasswd-server admin identity rotate`. Copie-a uma vez para um lugar seguro fora da VPS, e de novo depois de cada rotação:

   ```sh
   docker cp $(docker ps -qf label=com.docker.compose.service=server):/data/identity.key ./omapasswd-identity.key
   ```

   Sem ela, um servidor restaurado do backup tem outra identidade, e os apps recusam a conexão até que cada dispositivo confira a impressão digital nova. Se a sua versão do Dokploy oferecer backup de volumes, o `server-data` pode entrar nele também.

Como funciona:

- **Atestação do certificado:** o servidor lê o certificado que o Traefik apresenta para o `DOMAIN`, conectando no contêiner `dokploy-traefik` pela `dokploy-network`, e o assina com a chave de identidade dele. Só entra na atestação o certificado que vale para o `DOMAIN` (pelo SAN). Os apps só aceitam conexões com um certificado atestado. Depois de atestar, o servidor relê o certificado a cada 10 minutos; sem atestação, tenta de novo a cada 15 a 45 segundos. Depois de uma renovação do Let's Encrypt, a sincronização pode falhar por até 10 minutos, até a próxima atestação. Se o seu Traefik tiver outro nome, use `ATTEST_TLS_ADDR=SEU-DOMINIO:443`.
- **IP real do cliente:** o servidor não publica portas, então só o Traefik chega até ele. Por isso o padrão de `TRUSTED_PROXIES` aceita o `X-Forwarded-For` das redes privadas do Docker.
- **Banco:** se o servidor subir antes do banco, ele sai com erro e o Docker o reinicia (`restart: unless-stopped`) até o banco responder. Para restaurar, use o restore do backup no próprio serviço de banco do Dokploy e faça um novo **Deploy** do compose.
- **Atualizar:** um novo **Deploy** (ou o webhook do Git) recompila a imagem e aplica as migrações na subida.

`tests/e2e-dokploy.sh` testa esse compose com um Traefik chamado `dokploy-traefik`, as labels que o Dokploy injeta e um PostgreSQL avulso na `dokploy-network`, e roda dois clientes reais contra ele.

## Convites e contas

O cadastro só é possível com convite:

```sh
docker compose exec server omapasswd-server admin invite create --ttl 7d --note "eu"
docker compose exec server omapasswd-server admin invite revoke OPI-XXXXXX-…
docker compose exec server omapasswd-server admin account list
docker compose exec server omapasswd-server admin account disable eu@exemplo.com
docker compose exec server omapasswd-server admin account delete eu@exemplo.com --yes
```

O administrador vê e-mails, datas e espaço ocupado. Ele não consegue ler nenhum item.

## Backup

O serviço `backup` grava todo dia, em `BACKUP_DIR` (padrão `deploy/backups/`):

- `omapasswd-AAAAMMDDTHHMMSSZ.dump`: o banco inteiro (`pg_dump`, formato custom);
- `data-AAAAMMDDTHHMMSSZ.tar.gz`: a pasta de dados do servidor, que guarda a chave de identidade dele.

Arquivos com mais de `BACKUP_RETENTION_DAYS` dias (padrão 14) são apagados. Para um backup na hora:

```sh
docker compose exec backup sh /usr/local/bin/omapasswd-backup once
```

**Copie os backups para fora da máquina** (outro disco, outro lugar). Eles só têm dados cifrados, mas perder a máquina e os backups juntos significa depender só dos backups locais dos seus dispositivos.

### Restaurar

```sh
docker compose stop server
./restore.sh backups/omapasswd-20261107T183351Z.dump
docker compose start server
```

Para restaurar também a chave de identidade do servidor, que evita o alerta de "identidade alterada" nos clientes:

```sh
docker compose run --rm -v "$PWD/backups:/backups" --entrypoint sh server \
  -c 'tar -C /data -xzf /backups/data-AAAAMMDDTHHMMSSZ.tar.gz'
```

## Atualizar

```sh
git pull
docker compose build server
docker compose up -d
```

As migrações do banco rodam sozinhas na subida e só andam para frente. Faça um backup antes de atualizar. Se o servidor exigir uma versão de cliente mais nova, os apps continuam funcionando offline e avisam que precisam ser atualizados para sincronizar.

## Homelab

**Desafio DNS (sem abrir as portas 80/443):** use uma imagem do Caddy com o plugin do seu provedor de DNS e configure `tls { dns <provedor> … }` no `Caddyfile`. Assim o Let's Encrypt valida pelo DNS.

**Certificado autoassinado ou CA interna:** funciona. No primeiro acesso, o app mostra a impressão digital da chave de identidade do servidor. Confira com:

```sh
docker compose exec server omapasswd-server admin identity show
```

Depois de confirmada, a chave fica fixada no app, como no `known_hosts` do SSH. A conexão só é aceita se o servidor provar que tem essa chave na mesma sessão TLS, então um certificado autoassinado não abre espaço para interceptação.

**Acesso só pela VPN (Tailscale, WireGuard):** use o endereço da VPN em `DOMAIN` e um certificado da própria VPN ou autoassinado, como acima.

## Servidor mal configurado ou certificado não atestado

O servidor só atesta o certificado TLS que vale para o host do `PUBLIC_URL` (o `DOMAIN`), conferido pelo SAN do certificado. Quando isso falha:

- o log do servidor mostra o erro **certificado do proxy não atestado**, com o nome pedido, o sujeito e os SANs do certificado recebido;
- `curl https://SEU-DOMINIO/v1/identity` responde `503` com `attestation_name_mismatch` (nome divergente) ou `attestation_pending` (ainda não leu, ou não alcança o proxy);
- o app diz que o servidor está mal configurado, ou que ainda está preparando o certificado.

Diagnóstico, no contêiner `server` (terminal do Dokploy, ou `docker compose exec server …`):

```sh
omapasswd-server admin identity check
```

Ele mostra o `PUBLIC_URL`, o `ATTEST_TLS_ADDR` e o certificado que o proxy apresenta (sujeito, emissor, SANs, validade e SHA-256), e diz se ele vale para o domínio. Sai com `0` (vale), `1` (não vale) ou `2` (falta variável ou o proxy não respondeu).

Causas comuns:

- **`DOMAIN` diferente do domínio do proxy.** O `check` mostra `CN=TRAEFIK DEFAULT CERT` (ou outro nome) e "NÃO vale". Corrija o `DOMAIN` para o domínio cadastrado em Domains (ou no `Caddyfile`) e faça um novo deploy. Convites criados antes trazem o domínio errado no link de cadastro; o código continua valendo, mas gere-os de novo para o link sair certo.
- **Certificado ainda não emitido.** Logo depois do deploy, o proxy serve um certificado provisório. O servidor tenta de novo a cada 15 segundos e atesta assim que o Let's Encrypt emitir o certificado.
- **Certificado autoassinado sem SAN.** O nome só no CN não vale (como nos navegadores). Gere o certificado com o nome no SAN:

  ```sh
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 825 \
    -keyout key.pem -out cert.pem -subj "/CN=senhas.casa" -addext "subjectAltName=DNS:senhas.casa"
  ```

Para comparar com o que os apps recebem, de fora do servidor:

```sh
echo | openssl s_client -connect SEU-DOMINIO:443 -servername SEU-DOMINIO 2>/dev/null \
  | openssl x509 -noout -subject -ext subjectAltName -fingerprint -sha256
```

O SHA-256 precisa ser o mesmo que o `check` mostra (em `/v1/identity`, a lista `cert_sha256` traz os mesmos valores em base64url).

Nota de versão: o host do `PUBLIC_URL` passou a ser normalizado (minúsculas, sem porta nem ponto final), e certificados com o nome só no CN deixaram de ser atestados.

## Migrar para outro servidor

1. No servidor antigo, faça um backup (`omapasswd-backup once`).
2. No novo, suba o compose, restaure o `.dump` e o `data-*.tar.gz` e aponte o DNS.
3. Os apps continuam sincronizando: o endereço e a chave de identidade são os mesmos.

Se o servidor antigo foi perdido sem backup, crie as contas de novo e restaure em cada dispositivo o backup local automático, que só precisa da senha mestra e da Secret Key.

## Proxy reverso próprio

Para usar outro proxy no lugar do Caddy, remova o serviço `caddy` e exponha `server:8080` só para o proxy. Ajuste `TRUSTED_PROXIES` no serviço `server` para o IP ou a rede do proxy. Só esses endereços podem informar o IP real do cliente em `X-Forwarded-For`, que é usado no limite de tentativas.
