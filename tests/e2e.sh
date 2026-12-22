#!/bin/sh
# Teste de ponta a ponta: sobe o deploy/compose.yaml (Caddy com TLS, servidor
# e PostgreSQL) num projeto à parte, cria dois convites e roda dois clientes
# reais e uma segunda conta contra ele (crates/omapasswd/tests/e2e.rs).
# Derruba tudo no fim, inclusive os volumes. Portas: 18080 e 18443 (mude com
# E2E_HTTP_PORT e E2E_HTTPS_PORT).
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
PROJECT=omapasswd-e2e
export DOMAIN=localhost
export POSTGRES_PASSWORD="e2e-$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')"
export HTTP_PORT="${E2E_HTTP_PORT:-18080}"
export HTTPS_PORT="${E2E_HTTPS_PORT:-18443}"
BACKUPS="$(mktemp -d)"
export BACKUP_DIR="$BACKUPS"
URL="https://localhost:$HTTPS_PORT"

compose() { docker compose -p "$PROJECT" -f "$ROOT/deploy/compose.yaml" "$@"; }
cleanup() {
    status=$?
    if [ "$status" -ne 0 ]; then
        echo "--- logs do servidor e do Caddy ---"
        compose logs --no-color --tail 80 server caddy || true
    fi
    compose down -v --remove-orphans >/dev/null 2>&1 || true
    rm -rf "$BACKUPS"
    exit "$status"
}
trap cleanup EXIT INT TERM

echo "== subindo o compose ($PROJECT)"
compose up -d --build --wait --wait-timeout 600 server postgres caddy

echo "== esperando a atestação do certificado do Caddy"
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
    cargo test -p omapasswd --test e2e two_clients -- --ignored --nocapture
echo "== e2e: ok"
