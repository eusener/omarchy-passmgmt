# Mockups: vidro líquido

Referência visual da mudança `openspec/changes/liquid-glass-ui`. O original editável está no canvas "omapasswd — visual C": https://claude.ai/artifact/YSXmSCQyBcg9Q54DKmVVsN

As imagens estão a 1×, no tema roxo e com os valores padrão dos ajustes (opacidade 0,6 no vidro e 0,7 no acesso rápido).

| Imagem | Tela | Tamanho |
|---|---|---|
| `GlassMain.png` | Janela principal, vidro | 1280×800 |
| `GlassUnlock.png` | Desbloqueio, vidro | 1280×800 |
| `GlassWatchtower.png` | Watchtower, vidro | 1280×800 |
| `GlassQuick.png` | Acesso rápido, vidro | 960×600 |
| `Main.png` | Janela principal, recuo opaco | 1280×760 |
| `Unlock.png` | Desbloqueio, recuo opaco | 1280×760 |
| `Watchtower.png` | Watchtower, recuo opaco | 1280×760 |
| `Quick.png` | Acesso rápido, recuo opaco | 720×480 |

Nas telas de vidro, a janela fica a 56 px da esquerda e a 40 px do topo, com 1168×720 (o acesso rápido: 140×90, com 680 de largura). O resto da imagem simula o papel de parede e as janelas que o Hyprland desfoca.

## Gerar de novo

`source/` guarda os artboards do canvas. `flatten.js` avalia cada um com os valores padrão e gera HTML estático, que o Chromium fotografa:

```bash
cd docs/mockups/liquid-glass
node source/flatten.js source/GlassMain.dc.html /tmp/GlassMain.html
chromium --headless=new --hide-scrollbars --force-device-scale-factor=1 \
  --virtual-time-budget=4000 --window-size=1280,800 \
  --screenshot=GlassMain.png file:///tmp/GlassMain.html
```

As fontes vêm do Google Fonts, então o comando precisa de rede.
