.pragma library
// Tokens de design do omapasswd: transforma a paleta do Omarchy (lida pelo
// Theme em C++) nas cores semânticas, opacidades e medidas que os componentes
// usam. É o único lugar que conhece os nomes de cor do colors.toml. As
// medidas vêm de openspec/changes/liquid-glass-ui/design.md.

// Paleta padrão: o tema roxo dos mockups. Igual a Theme::defaultPalette().
var DEFAULT_PALETTE = {
    accent: "#a4a7ff", selection: "#393a62", muted: "#523f69",
    background: "#29122a", dark_background: "#1c071e", darker_background: "#130114",
    lighter_background: "#391f3b", foreground: "#dad4e4", dark_foreground: "#978da4",
    light_foreground: "#e4deee", bright_foreground: "#eee8f8",
    red: "#de92d8", yellow: "#f7917f", orange: "#f28dad", green: "#c4b347",
    cyan: "#52cb9d", blue: "#32c3ea", magenta: "#85b1ff", brown: "#794757",
    bright_red: "#f9abf3", bright_yellow: "#ffb5a8", bright_green: "#decd62",
    bright_cyan: "#6fe5b6", bright_blue: "#69dcff", bright_magenta: "#aeccff"
};

// Opacidade da tinta do vidro nos mockups.
var MOCKUP_GLASS_ALPHA = 0.60;

// ---- cor ----------------------------------------------------------------

function parse(hex) {
    var h = String(hex).replace("#", "");
    if (h.length === 8)
        h = h.substring(2); // #AARRGGBB: ignora o alfa
    return [parseInt(h.substring(0, 2), 16), parseInt(h.substring(2, 4), 16), parseInt(h.substring(4, 6), 16)];
}

function hex2(n) {
    var s = Math.max(0, Math.min(255, Math.round(n))).toString(16);
    return s.length < 2 ? "0" + s : s;
}

function toHex(rgb) { return "#" + hex2(rgb[0]) + hex2(rgb[1]) + hex2(rgb[2]); }

// Cor com alfa no formato que o QML entende: #AARRGGBB.
function alpha(hex, a) {
    var rgb = parse(hex);
    return "#" + hex2(a * 255) + hex2(rgb[0]) + hex2(rgb[1]) + hex2(rgb[2]);
}

// Mistura a com b; t = 0 dá a, t = 1 dá b.
function mix(a, b, t) {
    var x = parse(a), y = parse(b);
    return toHex([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t]);
}

function channel(v) {
    v /= 255;
    return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
}

// Luminância relativa (WCAG).
function luminance(hex) {
    var c = parse(hex);
    return 0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2]);
}

function contrast(a, b) {
    var la = luminance(a), lb = luminance(b);
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

// `color` levado em direção a `toward` até ter contraste `min` com todos os
// `backgrounds` (temas claros costumam ter dark_foreground claro demais).
function readable(color, toward, backgrounds, min) {
    for (var t = 0; t <= 1.0001; t += 0.05) {
        var c = mix(color, toward, t);
        var ok = true;
        for (var i = 0; i < backgrounds.length; i++)
            if (contrast(c, backgrounds[i]) < min) { ok = false; break }
        if (ok) return c;
    }
    return toward;
}

// Cinza com a luminância relativa dada.
function grayOf(lum) {
    var v = lum <= 0.0031308 ? lum * 12.92 : 1.055 * Math.pow(lum, 1 / 2.4) - 0.055;
    return toHex([v * 255, v * 255, v * 255]);
}

// ---- vidro ----------------------------------------------------------------

// Menor opacidade da tinta (a partir da do mockup) que deixa `text` com
// contraste de 4,5:1 sobre a tinta misturada ao pior fundo possível atrás da
// janela: o trecho claro do papel de parede (percentil 95) num tema escuro, ou
// preto num tema claro. Sem papel de parede legível, o pior caso é branco.
function glassAlpha(tint, text, dark, wallpaperLuminance) {
    var behind = dark ? (wallpaperLuminance >= 0 ? grayOf(wallpaperLuminance) : "#ffffff") : "#000000";
    for (var a = MOCKUP_GLASS_ALPHA; a < 1; a += 0.01) {
        if (contrast(text, mix(behind, tint, a)) >= 4.5)
            return Math.round(a * 100) / 100;
    }
    return 1;
}

// ---- luz ambiente ----------------------------------------------------------

// As duas cores do fundo de ponta a ponta. Uma ponta é uma camada do tema; a
// outra vai até onde o texto secundário mantém 4,5:1 e os rótulos 3:1, mesmo
// com um cartão (véu de 6%) por cima. No escuro quem cede é a luz; no claro,
// a sombra. As duas levam um toque do destaque, a cor da luz ambiente.
function ambient(p, dark, ink, muted, faint) {
    var still = dark ? p.darker_background : mix(p.lighter_background, "#ffffff", 0.5);
    var far = dark ? mix(p.lighter_background, p.accent, 0.30) : mix(p.darker_background, p.accent, 0.20);
    var moving = still;
    for (var s = 1; s > 0; s -= 0.05) {
        var c = mix(still, far, s);
        var ok = [c, mix(c, ink, 0.06)].every(function (bg) {
            return contrast(muted, bg) >= 4.5 && contrast(faint, bg) >= 3.0;
        });
        if (ok) {
            moving = c;
            break;
        }
    }
    return dark ? { low: still, high: moving } : { low: moving, high: still };
}

// ---- avatares ---------------------------------------------------------------

// FNV-1a de 32 bits sobre as unidades UTF-16 do id: estável entre telas e aberturas.
function fnv1a(text) {
    var h = 0x811c9dc5;
    var s = String(text);
    for (var i = 0; i < s.length; ++i) {
        h ^= s.charCodeAt(i);
        h = Math.imul(h, 0x01000193) >>> 0;
    }
    return h >>> 0;
}

function avatarIndex(id, count) { return fnv1a(id) % (count || 5); }

// Primeiro caractere visível do título, em maiúscula, ou "?".
function initial(title) {
    var chars = Array.from(String(title || "").trim());
    return chars.length ? chars[0].toLocaleUpperCase() : "?";
}

// ---- tokens -----------------------------------------------------------------

function compute(palette, dark, wallpaperLuminance) {
    var p = {};
    var key;
    for (key in DEFAULT_PALETTE)
        p[key] = DEFAULT_PALETTE[key];
    if (palette)
        for (key in palette)
            if (palette[key])
                p[key] = String(palette[key]);
    if (dark === undefined)
        dark = true;
    if (wallpaperLuminance === undefined)
        wallpaperLuminance = -1;

    // No tema claro, as cores "bright" são as que ficam escuras demais; usa as normais.
    var sem = dark ? { danger: p.bright_red, warn: p.bright_yellow, ok: p.bright_green, info: p.bright_blue,
                       av: [p.accent, p.bright_cyan, p.bright_red, p.bright_blue, p.bright_yellow] }
                   : { danger: p.red, warn: p.yellow, ok: p.green, info: p.blue,
                       av: [p.accent, p.cyan, p.red, p.blue, p.yellow] };
    var text = dark ? p.bright_foreground : p.foreground;
    var ink = dark ? "#ffffff" : "#000000"; // véus claros no escuro, escuros no claro
    var accentFg = contrast(p.darker_background, p.accent) >= contrast("#ffffff", p.accent) ? p.darker_background : "#ffffff";
    var tint = p.dark_background;
    // Texto secundário legível em todas as camadas: 4,5:1 para o comum, 3:1
    // para os rótulos de seção.
    var layers = [p.darker_background, p.dark_background, p.background, p.lighter_background];
    var muted = readable(mix(p.foreground, p.dark_foreground, 0.5), text, layers, 4.5);
    var faint = readable(p.dark_foreground, text, layers, 3.0);

    var backdrop = ambient(p, dark, ink, muted, faint);

    return {
        dark: dark,
        tint: tint,
        text: text,
        muted: muted,
        faint: faint,
        line: alpha(text, 0.10),
        ink: ink,
        accent: p.accent,
        accentHi: mix(p.accent, "#ffffff", 0.35),
        accentFg: accentFg,
        accA: alpha(p.accent, 0.24),
        accB: alpha(p.accent, 0.12),
        accLine: alpha(p.accent, 0.30),
        accGlow: alpha(p.accent, 0.35),
        selection: p.selection,
        danger: sem.danger,
        warn: sem.warn,
        ok: sem.ok,
        info: sem.info,
        avatars: sem.av,
        avatarFg: accentFg,
        // Camadas do recuo opaco.
        side: p.darker_background,
        list: p.dark_background,
        detail: p.background,
        raised: p.lighter_background,
        // O fundo de ponta a ponta, da sombra à luz.
        backdropLow: backdrop.low,
        backdropHigh: backdrop.high,
        glassAlpha: glassAlpha(tint, muted, dark, wallpaperLuminance)
    };
}
