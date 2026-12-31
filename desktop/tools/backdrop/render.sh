#!/bin/sh
# Regrava a imagem da porta de cofre usada como fundo dos apps, a partir de
# vault.html: `render.sh`, `render.sh desktop` ou `render.sh android`. Precisa do
# chromium e do ImageMagick.
set -eu
HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
ROOT="$HERE/../../.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# shot largura altura abertura destino
shot() {
    chromium --headless=new --hide-scrollbars --force-device-scale-factor=1 --enable-unsafe-swiftshader \
        --user-data-dir="$tmp/profile" --virtual-time-budget=1000 --timeout=240000 \
        --window-size="$1,$2" --screenshot="$tmp/vault.png" "file://$HERE/vault.html?w=$1&h=$2&fov=$3" >/dev/null 2>&1
    magick "$tmp/vault.png" -colorspace Gray -strip -sampling-factor 4:4:4 -quality 84 "$ROOT/$4"
    echo "Gerado: $4"
}
case "${1:-todas}" in todas | desktop) shot 1920 1200 0.70 desktop/src/images/vault.jpg ;; esac
# A porta inteira, com a parede em volta: a tela do celular mostra só um pedaço dela.
case "${1:-todas}" in todas | android) shot 1600 1600 1.156 mobile/android/app/src/main/res/drawable-nodpi/vault.jpg ;; esac
