#!/bin/bash
# pkgbuild/extension-files against a fake release served locally: the files
# are only used when the release's SHA256SUMS is signed by the release key and
# the hash matches. Throwaway GPG keys stand in for the release key.
#
# Usage: tests/extension-files.sh
set -euo pipefail

ROOT="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
work="$(mktemp -d)"
server=""
cleanup() {
    [ -n "$server" ] && kill "$server" 2>/dev/null
    gpgconf --homedir "$work/gnupg" --kill all 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-gen-key "omapasswd test release" ed25519 sign never
gpg --batch --quiet --passphrase '' --quick-gen-key "someone else" ed25519 sign never
fpr() { gpg --batch --with-colons --list-keys "$1" | awk -F: '$1 == "fpr" { print $10; exit }'; }
release_key="$(fpr "omapasswd test release")"
other_key="$(fpr "someone else")"

v=9.9.9
srv="$work/srv"
rel="$srv/download/v$v"
mkdir -p "$srv/latest/download" "$rel"
cat > "$srv/latest/download/updates.json" <<EOF
{"addons": {"extension@omapasswd.dev": {"updates": [
  {"version": "9.8.10", "update_link": "x"}, {"version": "$v", "update_link": "x"}, {"version": "9.9.2", "update_link": "x"}]}}}
EOF
echo "crx de teste" > "$rel/omapasswd-$v.crx"
echo "xpi de teste" > "$rel/omapasswd-$v.xpi"
gpg --batch --armor --export "$release_key" > "$rel/omapasswd-keyring.asc"

# A release as the workflow publishes it, signed by <key>.
publish() {
    (cd "$rel" && rm -f SHA256SUMS SHA256SUMS.sig && sha256sum -- * > SHA256SUMS &&
        gpg --batch --yes --local-user "$1" --detach-sign -o SHA256SUMS.sig SHA256SUMS)
}

port="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
python3 -m http.server --bind 127.0.0.1 --directory "$srv" "$port" >/dev/null 2>&1 &
server=$!
for _ in $(seq 50); do curl -fs "http://127.0.0.1:$port/latest/download/updates.json" >/dev/null && break; sleep 0.1; done

fails=0
# run <case> <expect crx: yes|no> <expect xpi: yes|no> [url]
run() {
    local name="$1" want_crx="$2" want_xpi="$3" url="${4:-http://127.0.0.1:$port}" out="$work/out-$1"
    env -u OMAPASSWD_CRX_KEY -u OMAPASSWD_SIGNED_XPI OMAPASSWD_RELEASES_URL="$url" \
        OMAPASSWD_TEST_RELEASE_KEY="$release_key" "$ROOT/pkgbuild/extension-files" "$out" 0.1.0 2>"$work/log-$name"
    local got_crx=no got_xpi=no
    [ -f "$out/omapasswd.crx" ] && got_crx=yes
    [ -f "$out/omapasswd.xpi" ] && got_xpi=yes
    if [ "$got_crx $got_xpi" = "$want_crx $want_xpi" ]; then
        echo "ok   $name: crx=$got_crx xpi=$got_xpi"
    else
        echo "FAIL $name: crx=$got_crx xpi=$got_xpi, esperava crx=$want_crx xpi=$want_xpi"
        sed 's/^/     /' "$work/log-$name"
        fails=$((fails + 1))
    fi
    if [ "$want_crx $want_xpi" != "yes yes" ] && ! grep -q "AVISO" "$work/log-$name"; then
        echo "FAIL $name: sem aviso"
        fails=$((fails + 1))
    fi
}

# (a) Tudo válido: a maior versão do updates.json, conferida.
publish "$release_key"
run a-valida yes yes
if [ "$(cat "$work/out-a-valida/crx-version")" != "$v" ] || ! cmp -s "$work/out-a-valida/omapasswd.xpi" "$rel/omapasswd-$v.xpi"; then
    echo "FAIL a-valida: versão ou conteúdo"
    fails=$((fails + 1))
fi
# (b) A lista assinada por outra chave.
publish "$other_key"
run b-outra-chave no no
# (b2) ... e com a chave pública da release trocada pela dela: só a impressão
# digital fixada segura.
gpg --batch --armor --export "$other_key" > "$rel/omapasswd-keyring.asc"
run b2-chaveiro-trocado no no
gpg --batch --armor --export "$release_key" > "$rel/omapasswd-keyring.asc"
# (c) Um arquivo trocado depois da assinatura.
publish "$release_key"
echo "adulterado" > "$rel/omapasswd-$v.crx"
run c-hash-divergente no yes
echo "crx de teste" > "$rel/omapasswd-$v.crx"
# (d) Servidor fora do ar.
run d-fora-do-ar no no "http://127.0.0.1:1"
# (e) Uma release sem SHA256SUMS.sig, como as anteriores a esta mudança.
rm -f "$rel/SHA256SUMS.sig"
run e-sem-assinatura no no

# No CI: o .xpi assinado vem pronto, e o .crx é assinado aqui com a chave real.
publish "$release_key"
echo "xpi do AMO" > "$work/amo.xpi"
key="${OMAPASSWD_CRX_KEY:-$HOME/.config/omapasswd-release/chromium-extension.pem}"
if [ -f "$key" ] && [ -d "$ROOT/extension/dist/chromium" ]; then
    out="$work/out-ci"
    OMAPASSWD_CRX_KEY="$key" OMAPASSWD_SIGNED_XPI="$work/amo.xpi" OMAPASSWD_RELEASES_URL="http://127.0.0.1:1" \
        "$ROOT/pkgbuild/extension-files" "$out" 0.1.0 2>"$work/log-ci"
    if [ "$(head -c 4 "$out/omapasswd.crx")" = "Cr24" ] && [ "$(cat "$out/crx-version")" = 0.1.0 ] &&
        cmp -s "$out/omapasswd.xpi" "$work/amo.xpi"; then
        echo "ok   ci: .crx assinado aqui e .xpi do AMO"
    else
        echo "FAIL ci"
        cat "$work/log-ci"
        fails=$((fails + 1))
    fi
else
    echo "skip ci: sem a chave do .crx ou sem extension/dist (npm run build)"
fi

[ "$fails" -eq 0 ] && echo "tudo certo" || { echo "$fails falha(s)"; exit 1; }
