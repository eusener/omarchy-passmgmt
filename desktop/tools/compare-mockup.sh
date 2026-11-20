#!/bin/sh
# Compara uma captura do app com o artboard do mockup (docs/mockups/liquid-glass).
#
#   compare-mockup.sh <Artboard> <captura.png> <pasta-de-saída> [x y w h]
#
# O artboard é renderizado com o papel de parede trocado por um cinza liso
# (#2b2b2b, que o saturate() do CSS não altera) e recortado na janela; a
# captura do app, que tem alfa, é composta sobre o mesmo cinza. Saem
# mockup.png, app.png, lado-a-lado.png, diff.png e a contagem de pixels que
# diferem mais de 8%. O recorte padrão é o da janela nas telas de vidro.
set -eu

[ $# -ge 3 ] || { echo "uso: $0 <Artboard> <captura.png> <saída> [x y w h]" >&2; exit 2; }
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
SRC="$ROOT/../docs/mockups/liquid-glass/source"
board="$1"; shot="$2"; out="$3"
x="${4:-56}"; y="${5:-40}"; w="${6:-1168}"; h="${7:-720}"
mkdir -p "$out"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

size=$(python3 -c "import json,sys; b=json.load(open('$SRC/canvas.json'))['boards']['$board.dc.html']; print(f\"{b['w']},{b['h']}\")")
node "$SRC/flatten.js" "$SRC/$board.dc.html" "$tmp/board.html"
# Papel de parede liso e sem as janelas de fundo.
sed -i 's#</head>#<style>body > div { background: \#2b2b2b !important; } [aria-hidden="true"][style*="position: absolute"] { display: none !important; }</style></head>#' "$tmp/board.html"
chromium --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --virtual-time-budget=4000 --window-size="$size" --screenshot="$tmp/board.png" "file://$tmp/board.html" >/dev/null 2>&1

magick "$tmp/board.png" -crop "${w}x${h}+${x}+${y}" +repage "$out/mockup.png"
magick "$shot" -background '#2b2b2b' -flatten -crop "${w}x${h}+0+0" +repage "$out/app.png"
magick "$out/mockup.png" "$out/app.png" +append "$out/lado-a-lado.png"
diff=$(magick compare -metric AE -fuzz 8% "$out/mockup.png" "$out/app.png" "$out/diff.png" 2>&1 >/dev/null || true)
total=$((w * h))
echo "$board: $diff de $total pixels diferem mais de 8%"
