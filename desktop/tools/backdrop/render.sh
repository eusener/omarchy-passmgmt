#!/bin/sh
# Regrava a imagem da porta de cofre usada como fundo dos apps, a partir de
# vault.html. Precisa do chromium e do ImageMagick.
set -eu
HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
ROOT="$HERE/../../.."
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
chromium --headless=new --hide-scrollbars --force-device-scale-factor=1 --enable-unsafe-swiftshader \
    --user-data-dir="$tmp/profile" --virtual-time-budget=1000 --timeout=240000 \
    --window-size=1920,1200 --screenshot="$tmp/vault.png" "file://$HERE/vault.html" >/dev/null 2>&1
magick "$tmp/vault.png" -colorspace Gray -strip -sampling-factor 4:4:4 -quality 84 "$ROOT/desktop/src/images/vault.jpg"
cp "$ROOT/desktop/src/images/vault.jpg" "$ROOT/mobile/android/app/src/main/res/drawable-nodpi/vault.jpg"
echo "Gerado: desktop/src/images/vault.jpg e a cópia do app Android"
