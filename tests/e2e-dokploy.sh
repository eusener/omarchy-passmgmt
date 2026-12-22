#!/bin/sh
# Teste de ponta a ponta do deploy/compose.dokploy.yaml, imitando o Dokploy:
# a rede externa dokploy-network, um Traefik v3 chamado dokploy-traefik com o
# provedor Docker e as labels de roteamento que o Dokploy injeta ao ligar um
# domínio ao serviço `server`, e um PostgreSQL avulso na dokploy-network, no
# lugar do serviço de banco do Dokploy. Roda os mesmos clientes do tests/e2e.sh
# (crates/omapasswd/tests/e2e.rs) pelo Traefik, que termina o TLS. Depois sobe
# o servidor com o DOMAIN errado (o Traefik responde com o certificado padrão
# dele) e confere que o servidor recusa atestá-lo e explica o motivo, e que
# volta a atestar com o DOMAIN certo. Antes, confere os limites do contêiner,
# a memória sob carga e que um deploy sem imagem não para o servidor. Derruba tudo no fim. Porta: 19443 (mude
# com E2E_HTTPS_PORT).
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
PROJECT=omapasswd-dokploy-e2e
PORT="${E2E_HTTPS_PORT:-19443}"
URL="https://localhost:$PORT"
export DOMAIN=localhost
DB=omapasswd-dokploy-e2e-db
DB_PASSWORD="e2e-$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')"
export DATABASE_URL="postgresql://omapasswd:$DB_PASSWORD@$DB:5432/omapasswd"
# Sem o grupo docker, o compose fala com o podman.
if [ -z "${DOCKER_HOST:-}" ] && [ -S "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/podman/podman.sock" ]; then
    export DOCKER_HOST="unix://${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/podman/podman.sock"
fi
SOCK="${DOCKER_HOST:-}"
SOCK="${SOCK#unix://}"
[ -z "$SOCK" ] || [ "$SOCK" = "${DOCKER_HOST:-}" ] && SOCK=/var/run/docker.sock
# Contêineres avulsos (Traefik e rede): pelo podman quando é ele que responde
# (o CLI do Docker sobre o podman não roda a imagem do Traefik).
case "${DOCKER_HOST:-}" in
    *podman*) ctr() { podman "$@"; } ;;
    *) ctr() { docker "$@"; } ;;
esac

# Certificado do domínio, como o do Let's Encrypt no Dokploy: escolhido pelo SNI
# (tls.certificates), não como padrão. Para qualquer outro nome o Traefik usa o
# certificado padrão dele, como no Dokploy de verdade.
TLS="$(mktemp -d)"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 -subj /CN=localhost \
    -addext subjectAltName=DNS:localhost -keyout "$TLS/key.pem" -out "$TLS/cert.pem" 2>/dev/null
cat > "$TLS/tls.yaml" <<'EOF'
tls:
  certificates:
    - certFile: /tls/cert.pem
      keyFile: /tls/key.pem
EOF
chmod -R a+rX "$TLS"

# As labels que o Dokploy põe no serviço ao cadastrar o domínio, e o build do
# código atual: o compose de produção só baixa a imagem publicada.
IMAGE=localhost/omapasswd-dokploy-e2e-server:atual
LABELS="$(mktemp)"
BUILD="$(mktemp)"
cat > "$BUILD" <<EOF
services:
  server:
    image: $IMAGE
    build:
      context: $ROOT
      dockerfile: deploy/Dockerfile
EOF
cat > "$LABELS" <<'EOF'
services:
  server:
    labels:
      traefik.enable: "true"
      traefik.docker.network: dokploy-network
      traefik.http.routers.omapasswd-e2e.rule: Host(`localhost`)
      traefik.http.routers.omapasswd-e2e.entrypoints: websecure
      traefik.http.routers.omapasswd-e2e.tls: "true"
      traefik.http.services.omapasswd-e2e.loadbalancer.server.port: "8080"
EOF

compose() { docker compose -p "$PROJECT" -f "$ROOT/deploy/compose.dokploy.yaml" -f "$LABELS" -f "$BUILD" "$@"; }
# Como o Dokploy de verdade: sem o arquivo de build.
production() { docker compose -p "$PROJECT" -f "$ROOT/deploy/compose.dokploy.yaml" -f "$LABELS" "$@"; }
CREATED_NET=0
cleanup() {
    status=$?
    if [ "$status" -ne 0 ]; then
        echo "--- logs do servidor e do Traefik ---"
        compose logs --no-color --tail 80 server || true
        ctr logs --tail 40 dokploy-traefik 2>&1 || true
    fi
    # O Traefik sai antes: ligado à rede interna, ele impediria o compose de removê-la.
    ctr rm -f dokploy-traefik >/dev/null 2>&1 || true
    compose down -v --remove-orphans >/dev/null 2>&1 || true
    ctr rm -f -v "$DB" >/dev/null 2>&1 || true
    [ "$CREATED_NET" = 1 ] && ctr network rm dokploy-network >/dev/null 2>&1 || true
    rm -rf "$LABELS" "$BUILD" "$TLS"
    exit "$status"
}
trap cleanup EXIT INT TERM

if ! ctr network inspect dokploy-network >/dev/null 2>&1; then
    ctr network create dokploy-network >/dev/null
    CREATED_NET=1
fi

echo "== Traefik (dokploy-traefik)"
# O Dokploy escuta a 443; o podman sem root não deixa o contêiner abrir portas
# baixas, então o teste usa a 8443 e aponta a atestação para ela.
export ATTEST_TLS_ADDR=dokploy-traefik:8443
ctr run -d --name dokploy-traefik --network dokploy-network -p "127.0.0.1:$PORT:8443" \
    -v "$SOCK:/var/run/docker.sock:ro" -v "$TLS:/tls:ro" docker.io/library/traefik:v3.5 \
    --providers.file.filename=/tls/tls.yaml --providers.docker=true --providers.docker.exposedbydefault=false \
    --providers.docker.network=dokploy-network --entrypoints.websecure.address=:8443 >/dev/null

echo "== PostgreSQL ($DB), como o serviço de banco do Dokploy"
ctr run -d --name "$DB" --network dokploy-network -e POSTGRES_USER=omapasswd \
    -e POSTGRES_PASSWORD="$DB_PASSWORD" -e POSTGRES_DB=omapasswd docker.io/library/postgres:17 >/dev/null
i=0
until ctr exec "$DB" pg_isready -U omapasswd -h 127.0.0.1 >/dev/null 2>&1; do
    i=$((i + 1))
    if [ "$i" -gt 60 ]; then
        echo "o PostgreSQL não subiu em 60 s" >&2
        exit 1
    fi
    sleep 1
done

echo "== subindo o compose do Dokploy ($PROJECT)"
compose up -d --build --wait --wait-timeout 600 server

echo "== limites do contêiner"
SERVER="$(compose ps -q server)"
limits="$(ctr inspect "$SERVER" --format '{{.HostConfig.Memory}} {{.HostConfig.NanoCpus}}')"
[ "$limits" = "1073741824 1000000000" ] || {
    echo "limites inesperados (memória e CPU): $limits" >&2
    exit 1
}

# Espera `/v1/identity` responder com "$1" (código HTTP ou trecho do corpo).
wait_identity() {
    i=0
    until curl -sk -w ' %{http_code}' "$URL/v1/identity" | grep -q -- "$1"; do
        i=$((i + 1))
        if [ "$i" -gt "$2" ]; then
            echo "/v1/identity não respondeu $1 em $2 s:" >&2
            curl -sk -w ' %{http_code}\n' "$URL/v1/identity" >&2 || true
            exit 1
        fi
        sleep 1
    done
}

check() { compose exec -T server omapasswd-server admin identity check; }

echo "== esperando a atestação do certificado do Traefik"
wait_identity ' 200$' 90
check

invite() {
    compose exec -T server omapasswd-server admin invite create --ttl 1h --note e2e | sed -n 's/^Convite: //p'
}
INVITES="$(invite),$(invite)"
LOAD_INVITE="$(invite)"

echo "== clientes"
export PATH="$HOME/.cargo/bin:$PATH"
cd "$ROOT"
OMAPASSWD_E2E_URL="$URL" OMAPASSWD_E2E_INVITES="$INVITES" \
    cargo test -p omapasswd --test e2e two_clients -- --ignored --nocapture

echo "== carga: anexos de 50 MiB e logins juntos"
OMAPASSWD_E2E_URL="$URL" OMAPASSWD_E2E_LOAD_INVITE="$LOAD_INVITE" \
    cargo test -p omapasswd --test e2e large_attachments -- --ignored --nocapture
peak="$(ctr exec "$SERVER" cat /sys/fs/cgroup/memory.peak)"
state="$(ctr inspect "$SERVER" --format '{{.RestartCount}} {{.State.OOMKilled}}')"
echo "pico de memória: $((peak / 1048576)) MiB de 1024"
[ "$state" = "0 false" ] || {
    echo "o contêiner reiniciou ou ficou sem memória (reinícios, OOMKilled): $state" >&2
    exit 1
}
[ "$peak" -lt $((1073741824 * 8 / 10)) ] || {
    echo "o pico passou de 80% do limite de memória" >&2
    exit 1
}

echo "== Deploy de uma versão sem imagem: falha, e o servidor continua no ar"
DOWN="$(mktemp)"
(while [ -e "$DOWN" ]; do
    [ "$(curl -sk -m 5 "$URL/healthz")" = ok ] || echo fora >> "$DOWN"
    sleep 0.2
done) &
WATCH=$!
for pull in "" "--pull always"; do
    # shellcheck disable=SC2086
    if OMAPASSWD_VERSION=0.0.0 production up -d --build --remove-orphans $pull; then
        echo "o deploy sem imagem devia falhar ($pull)" >&2
        rm -f "$DOWN"
        exit 1
    fi
done
sleep 2
[ -s "$DOWN" ] && fora=1 || fora=0
rm -f "$DOWN"
wait "$WATCH"
[ "$fora" = 0 ] && [ "$(compose ps -q server)" = "$SERVER" ] || {
    echo "o servidor saiu do ar ou foi trocado durante o deploy que falhou" >&2
    exit 1
}

echo "== DOMAIN errado: o Traefik responde com o certificado padrão"
DOMAIN=errado.localhost compose up -d --wait --wait-timeout 120 --force-recreate server
wait_identity '"attestation_name_mismatch"' 60
if check; then
    echo "admin identity check devia sair com 1 para o DOMAIN errado" >&2
    exit 1
else
    code=$?
    [ "$code" = 1 ] || { echo "admin identity check saiu com $code, esperava 1" >&2; exit 1; }
fi
compose logs --no-color server | grep -q "certificado do proxy não atestado" \
    || { echo "o log do servidor não explica o erro" >&2; exit 1; }

echo "== DOMAIN certo de novo"
compose up -d --wait --wait-timeout 120 --force-recreate server
wait_identity ' 200$' 60
check
echo "== e2e dokploy: ok"
