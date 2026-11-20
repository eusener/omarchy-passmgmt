#!/bin/sh
# Gera os prints do README em docs/images/: as janelas das cenas de GUI no vidro
# (dados fictícios, pt-BR) sobre o papel de parede do mockup, desfocado atrás
# delas como faz o Hyprland, com cantos de 14 px e borda no tom do destaque.
#   omapasswd.png     janela principal (teste readmeScreenshot)
#   cartao.png        detalhe de um cartão, com a prévia
#   identidade.png    detalhe de uma identidade, com documentos e endereço
#   watchtower.png    Watchtower
#   acesso-rapido.png acesso rápido
#   desbloqueio.png   tela de desbloqueio
set -eu
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
SRC="$ROOT/../docs/mockups/liquid-glass/source"
OUT="${1:-$ROOT/../docs/images}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$OUT" "$tmp/shots"

"$ROOT/bin/build" >/dev/null
mkdir -p "$ROOT/build/gui-tests"
(cd "$ROOT/build/gui-tests" && qmake6 "$ROOT/tests/gui/gui_tests.pro" >/dev/null && make -j"$(nproc)" >/dev/null)
(cd "$ROOT/build/gui-tests" && OMAPASSWD_TEST_LANGUAGE=pt-BR OMAPASSWD_README_SHOT="$tmp/shots/main.png" \
    OMAPASSWD_SHOTS="$tmp/shots" QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=rhi \
    ./gui_tests readmeScreenshot cardAndIdentityScenes:glass mockupWatchtowerScene:glass mockupQuickScene:glass \
    unlockScreenShowsTheAccountAndErrors >/dev/null)

# O papel de parede do artboard GlassMain, sem a janela.
node "$SRC/flatten.js" "$SRC/GlassMain.dc.html" "$tmp/wall.html"
sed -i 's#</head>#<style>body > div > div:not([aria-hidden]) { visibility: hidden !important; }</style></head>#' "$tmp/wall.html"
chromium --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 --virtual-time-budget=4000 \
    --window-size=1280,800 --screenshot="$tmp/wall.png" "file://$tmp/wall.html" >/dev/null 2>&1

# Uma janela translúcida sobre o papel de parede: desfoque atrás, cantos e borda.
# Com "panel", a janela é recortada ao conteúdo (o acesso rápido é um painel
# com borda própria) e fica sem moldura.
compose() {
    window="$1"; out="$2"; kind="${3:-window}"
    if [ "$kind" = panel ]; then
        magick "$window" -trim +repage "$tmp/trimmed.png"
        window="$tmp/trimmed.png"
    fi
    w=$(magick identify -format %w "$window"); h=$(magick identify -format %h "$window")
    x=$(( (1280 - w) / 2 )); y=$(( (800 - h) / 2 ))
    magick "$tmp/wall.png" -crop "${w}x${h}+${x}+${y}" +repage -blur 0x18 "$tmp/behind.png"
    magick "$tmp/behind.png" "$window" -composite "$tmp/glass.png"
    magick -size "${w}x${h}" xc:none -fill white -draw "roundrectangle 0,0 $((w - 1)),$((h - 1)) 14,14" "$tmp/mask.png"
    magick "$tmp/glass.png" "$tmp/mask.png" -alpha off -compose CopyOpacity -composite "$tmp/rounded.png"
    if [ "$kind" = panel ]; then
        cp "$tmp/rounded.png" "$tmp/framed.png"
    else
        magick "$tmp/rounded.png" -fill none -stroke "rgba(164,167,255,0.55)" -strokewidth 2 \
            -draw "roundrectangle 1,1 $((w - 2)),$((h - 2)) 14,14" "$tmp/framed.png"
    fi
    magick "$tmp/wall.png" "$tmp/framed.png" -geometry "+${x}+${y}" -composite "$out"
    echo "Gerado: $out"
}

compose "$tmp/shots/main.png" "$OUT/omapasswd.png"
compose "$tmp/shots/glass-card-read.png" "$OUT/cartao.png"
compose "$tmp/shots/glass-identity-read.png" "$OUT/identidade.png"
compose "$tmp/shots/glass-watchtower.png" "$OUT/watchtower.png"
compose "$tmp/shots/glass-quick.png" "$OUT/acesso-rapido.png" panel
compose "$tmp/shots/glass-unlock.png" "$OUT/desbloqueio.png"
