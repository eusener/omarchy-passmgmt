#!/bin/sh
# Teste de ponta a ponta do deploy/compose.dokploy.yaml, imitando o Dokploy:
# a rede externa dokploy-network, um Traefik v3 chamado dokploy-traefik com o
# provedor Docker e as labels de roteamento que o Dokploy injeta ao ligar um
# domínio ao serviço `server`. Roda os mesmos clientes do tests/e2e.sh
# (crates/omapasswd/tests/e2e.rs) pelo Traefik, que termina o TLS, e derruba
# tudo no fim. Porta: 19443 (mude com E2E_HTTPS_PORT).
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
PROJECT=omapasswd-dokploy-e2e
PORT="${E2E_HTTPS_PORT:-19443}"
URL="https://localhost:$PORT"
export DOMAIN=localhost
export POSTGRES_PASSWORD="e2e-$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')"
BACKUPS="$(mktemp -d)"
export BACKUP_DIR="$BACKUPS"
# Sem o grupo docker, o compose fala com o podman.
if [ -z "${DOCKER_HOST:-}" ] && [ -S "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/podman/podman.sock" ]; then
    export DOCKER_HOST="unix://${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/podman/podman.sock"
fi
SOCK="${DOCKER_HOST#unix://}"
[ "$SOCK" = "${DOCKER_HOST:-}" ] && SOCK=/var/run/docker.sock
# Contêineres avulsos (Traefik e rede): pelo podman quando é ele que responde
# (o CLI do Docker sobre o podman não roda a imagem do Traefik).
case "${DOCKER_HOST:-}" in
    *podman*) ctr() { podman "$@"; } ;;
    *) ctr() { docker "$@"; } ;;
esac

# Certificado fixo para o Traefik, como o do Let's Encrypt no Dokploy (o
# certificado padrão do Traefik é regenerado a cada mudança de configuração, o
# que deixaria a atestação, refeita a cada 10 min, desatualizada).
TLS="$(mktemp -d)"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 1 -subj /CN=localhost \
    -addext subjectAltName=DNS:localhost -keyout "$TLS/key.pem" -out "$TLS/cert.pem" 2>/dev/null
cat > "$TLS/tls.yaml" <<'EOF'
tls:
  stores:
    default:
      defaultCertificate:
        certFile: /tls/cert.pem
        keyFile: /tls/key.pem
EOF
chmod -R a+rX "$TLS"

# As labels que o Dokploy põe no serviço ao cadastrar o domínio.
LABELS="$(mktemp)"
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

compose() { docker compose -p "$PROJECT" -f "$ROOT/deploy/compose.dokploy.yaml" -f "$LABELS" "$@"; }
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
    [ "$CREATED_NET" = 1 ] && ctr network rm dokploy-network >/dev/null 2>&1 || true
    rm -rf "$BACKUPS" "$LABELS" "$TLS"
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

echo "== subindo o compose do Dokploy ($PROJECT)"
compose up -d --build --wait --wait-timeout 600 server postgres

# No podman, um contêiner em duas redes só resolve nomes pelo DNS da primeira
# (a interna: o outro servidor DNS não é consultado depois de um NXDOMAIN); o
# DNS embutido do Docker, usado pelo Dokploy, resolve em todas. Aqui o Traefik
# entra também na rede interna, só para o teste local.
case "${DOCKER_HOST:-}" in
    *podman*) ctr network connect "${PROJECT}_internal" dokploy-traefik ;;
esac

echo "== esperando a atestação do certificado do Traefik"
i=0
until [ "$(curl -sk -o /dev/null -w '%{http_code}' "$URL/v1/identity")" = 200 ]; do
    i=$((i + 1))
    if [ "$i" -gt 90 ]; then
        echo "o servidor não publicou a atestação em 90 s" >&2
        exit 1
    fi
    sleep 1
done

invite() {
    compose exec -T server omapasswd-server admin invite create --ttl 1h --note e2e | sed -n 's/^Convite: //p'
}
INVITES="$(invite),$(invite)"

echo "== clientes"
export PATH="$HOME/.cargo/bin:$PATH"
cd "$ROOT"
OMAPASSWD_E2E_URL="$URL" OMAPASSWD_E2E_INVITES="$INVITES" \
    cargo test -p omapasswd --test e2e -- --ignored --nocapture
echo "== e2e dokploy: ok"
