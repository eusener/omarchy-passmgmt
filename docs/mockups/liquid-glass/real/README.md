# Capturas no Omarchy real

Verificação da tarefa 7.2 da mudança `liquid-glass-ui`, feita em 2026-11-19
com o pacote 0.6.1 instalado (e o binário com a correção de contraste nas
08–09), Hyprland 0.56.2, tela 1920×1200 com escala 1,25. Os títulos dos itens
estão desfocados porque são do cofre real.

| Captura | Situação | Resultado |
|---|---|---|
| 01-matte-black | Tema Matte Black, blur ligado | Vidro sobre o papel de parede |
| 02-blur-off | `decoration:blur:enabled` desligado com o app aberto | Em ~6 s, fundo opaco (#121212), sem reiniciar |
| 03-blur-on-again | Blur religado | Volta ao vidro |
| 04-catppuccin | Troca de tema ao vivo (escuro, roxo) | Destaque, fundos e texto mudam sem reiniciar |
| 05-tokyo-night | Outro tema escuro | Idem |
| 06-white | Tema claro | Fundo claro e texto escuro; rótulos de seção com ~1,4:1 (falha) |
| 07-catppuccin-latte | Outro tema claro | Idem, rótulos apagados |
| 08-latte-fixed | Latte com a correção dos tokens | Rótulos e texto secundário legíveis |
| 09-white-fixed | White com a correção | Rótulos ~4,3–4,8:1 medidos na captura |
| 10-dark-theme-light-wallpaper | Matte Black sobre papel de parede quase branco | O vidro fica mais denso e o texto continua legível |

A correção: no tema claro, `dark_foreground` costuma ser claro demais para
texto. Os tokens agora levam o texto secundário (`muted`) a pelo menos 4,5:1 e
os rótulos de seção (`faint`) a pelo menos 3:1 sobre todas as camadas do tema
(`tst_tokens.qml`). As medições nas capturas leem texto pequeno com
antisserrilhamento e por isso dão valores um pouco abaixo das cores reais.
