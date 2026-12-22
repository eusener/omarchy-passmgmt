#!/bin/sh
# Confere a imagem do servidor (deploy/Dockerfile), no CI antes de publicar e
# localmente: só o sistema base e o binário, sem root, com os comandos de
# administração funcionando, e o servidor de pé com um PostgreSQL temporário.
# Remove tudo o que cria.
#
# Uso: tests/server-image.sh IMAGEM
# CONTAINER_ENGINE escolhe docker ou podman (padrão: podman, se existir).
set -eu

IMAGE="${1:?uso: tests/server-image.sh IMAGEM}"
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
if [ -z "${CONTAINER_ENGINE:-}" ]; then
    if command -v podman >/dev/null 2>&1; then CONTAINER_ENGINE=podman; else CONTAINER_ENGINE=docker; fi
fi
ctr() { "$CONTAINER_ENGINE" "$@"; }

ID="omapasswd-image-test-$$"
TMP="$(mktemp -d)"
cleanup() {
    status=$?
    trap - EXIT INT TERM
    if [ "$status" -ne 0 ] && ctr inspect "$ID" >/dev/null 2>&1; then
        ctr logs --tail 40 "$ID" 2>&1 || true
    fi
    ctr rm -f -v "$ID" "$ID-db" "$ID-copy" >/dev/null 2>&1 || true
    ctr network rm "$ID" >/dev/null 2>&1 || true
    rm -rf "$TMP"
    exit "$status"
}
trap cleanup EXIT INT TERM

fail() {
    echo "server-image: $*" >&2
    exit 1
}
run() { ctr run --rm --entrypoint sh "$IMAGE" -c "$1"; }

echo "== versão do Rust"
# O rust-toolchain.toml não entra no build, então as duas versões andam juntas.
docker_rust="$(sed -n 's/^FROM rust:\([0-9.]*\)-.*/\1/p' "$ROOT/deploy/Dockerfile")"
toolchain="$(sed -n 's/^channel = "\(.*\)"/\1/p' "$ROOT/rust-toolchain.toml")"
[ -n "$docker_rust" ] && [ "$docker_rust" = "$toolchain" ] \
    || fail "o Dockerfile usa o Rust '$docker_rust', e o rust-toolchain.toml, '$toolchain'"

echo "== conteúdo"
[ "$(run 'id -u')" = 10001 ] || fail "a imagem não roda com o usuário 10001"
base="$(sed -n 's/^FROM \(debian:[^ ]*\)$/\1/p' "$ROOT/deploy/Dockerfile")"
[ -n "$base" ] || fail "não achei a imagem base no Dockerfile"
ctr run --rm "docker.io/library/$base" dpkg-query -W -f '${Package}\n' > "$TMP/base"
run 'dpkg-query -W -f "\${Package}\n"' > "$TMP/image"
diff "$TMP/base" "$TMP/image" >&2 || fail "a imagem tem pacotes diferentes da base $base"
run '[ ! -e /src ] && ! command -v cargo && ! command -v rustc' >/dev/null \
    || fail "sobraram fontes ou ferramentas de compilação na imagem"
ctr create --name "$ID-copy" "$IMAGE" >/dev/null
ctr cp "$ID-copy:/usr/local/bin/omapasswd-server" "$TMP/omapasswd-server"
readelf -SW "$TMP/omapasswd-server" > "$TMP/sections"
if grep -q '\.symtab' "$TMP/sections"; then fail "o binário tem símbolos"; fi

echo "== servidor com PostgreSQL"
ctr network create "$ID" >/dev/null
ctr run -d --name "$ID-db" --network "$ID" -e POSTGRES_USER=omapasswd -e POSTGRES_PASSWORD=teste \
    -e POSTGRES_DB=omapasswd docker.io/library/postgres:17 >/dev/null
i=0
until ctr exec "$ID-db" pg_isready -q -U omapasswd -h 127.0.0.1; do
    i=$((i + 1))
    [ "$i" -le 60 ] || fail "o PostgreSQL não subiu em 60 s"
    sleep 1
done
ctr run -d --name "$ID" --network "$ID" -p 127.0.0.1::8080 -v /data \
    -e DATABASE_URL="postgres://omapasswd:teste@$ID-db/omapasswd" -e IDENTITY_PATH=/data/identity.key \
    "$IMAGE" >/dev/null
url="http://$(ctr port "$ID" 8080/tcp | head -1)"
i=0
until [ "$(curl -s "$url/healthz")" = ok ]; do
    i=$((i + 1))
    [ "$i" -le 30 ] || fail "/healthz não respondeu ok em 30 s"
    sleep 1
done
version="$(cat "$ROOT/VERSION")"
curl -s "$url/v1/info" | grep -q "\"server_version\":\"$version\"" \
    || fail "/v1/info não traz a versão $version: $(curl -s "$url/v1/info")"

echo "== administração pelo terminal do contêiner"
[ -n "$(ctr exec "$ID" sh -c 'omapasswd-server admin identity show')" ] || fail "admin identity show não mostrou nada"
# Sem proxy não há certificado para conferir: aqui basta o comando rodar e
# explicar o que falta (2), em vez de não existir (126 ou 127).
code=0
ctr exec "$ID" sh -c 'omapasswd-server admin identity check' > "$TMP/check" 2>&1 || code=$?
[ "$code" -le 2 ] && [ -s "$TMP/check" ] || fail "admin identity check saiu com $code: $(cat "$TMP/check")"

echo "== imagem: ok"
