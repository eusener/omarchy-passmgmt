-- omapasswd: o acesso rápido e os pedidos descem da barra como uma superfície
-- layer-shell com o namespace "omapasswd". Esta regra dá o blur do vidro a ela
-- e desliga a animação do Hyprland (o painel anima sozinho, descendo da barra).
-- Copie a linha para ~/.config/hypr/looknfeel.lua.
hl.layer_rule({ match = { namespace = "^omapasswd$" }, blur = true, ignore_alpha = 0.3, no_anim = true, animation = "none" })
