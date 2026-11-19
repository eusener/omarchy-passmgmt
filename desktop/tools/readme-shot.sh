#!/bin/sh
# Gera docs/images/omapasswd.png: a janela (captura translúcida do teste de
# GUI readmeScreenshot, com dados fictícios) sobre o papel de parede do mockup,
# desfocado atrás dela como faz o Hyprland, com cantos de 14 px.
set -eu
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
SRC="$ROOT/../docs/mockups/liquid-glass/source"
OUT="${1:-$ROOT/../docs/images/omapasswd.png}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

"$ROOT/bin/build" >/dev/null
mkdir -p "$ROOT/build/gui-tests"
(cd "$ROOT/build/gui-tests" && qmake6 "$ROOT/tests/gui/gui_tests.pro" >/dev/null && make -j"$(nproc)" >/dev/null)
(cd "$ROOT/build/gui-tests" && OMAPASSWD_TEST_LANGUAGE=pt-BR OMAPASSWD_README_SHOT="$tmp/window.png" \
    QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=rhi ./gui_tests readmeScreenshot >/dev/null)

# O papel de parede do artboard GlassMain, sem a janela.
node "$SRC/flatten.js" "$SRC/GlassMain.dc.html" "$tmp/wall.html"
sed -i 's#</head>#<style>body > div > div:not([aria-hidden]) { visibility: hidden !important; }</style></head>#' "$tmp/wall.html"
chromium --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 --virtual-time-budget=4000 \
    --window-size=1280,800 --screenshot="$tmp/wall.png" "file://$tmp/wall.html" >/dev/null 2>&1

# Desfoque atrás da janela, a janela por cima, cantos arredondados e borda.
magick "$tmp/wall.png" -crop 1168x720+56+40 +repage -blur 0x18 "$tmp/behind.png"
magick "$tmp/behind.png" "$tmp/window.png" -composite "$tmp/glass.png"
magick -size 1168x720 xc:none -fill white -draw "roundrectangle 0,0 1167,719 14,14" "$tmp/mask.png"
magick "$tmp/glass.png" "$tmp/mask.png" -alpha off -compose CopyOpacity -composite "$tmp/rounded.png"
magick "$tmp/rounded.png" -fill none -stroke "rgba(164,167,255,0.55)" -strokewidth 2 \
    -draw "roundrectangle 1,1 1166,718 14,14" "$tmp/framed.png"
magick "$tmp/wall.png" "$tmp/framed.png" -geometry +56+40 -composite "$OUT"
echo "Gerado: $OUT"
