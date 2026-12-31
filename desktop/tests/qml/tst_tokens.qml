import QtQuick
import QtTest
import "../../src/ui"
import "../../src/ui/Tokens.js" as Tokens

TestCase {
    name: "Tokens"

    function test_purpleThemeMatchesTheMockups() {
        const t = Tokens.compute(null, true, -1)
        compare(t.tint, "#1c071e")
        compare(t.text, "#eee8f8")
        compare(t.muted, "#b9b1c4")
        compare(t.faint, "#978da4")
        compare(t.accent, "#a4a7ff")
        compare(t.accentHi, "#c4c6ff")
        compare(t.accentFg, "#130114")
        compare(t.danger, "#f9abf3")
        compare(t.ok, "#decd62")
        compare(t.side, "#130114")
        compare(t.raised, "#391f3b")
        compare(t.accA, "#3da4a7ff")
        compare(t.avatars.length, 5)
    }

    // Tema claro com dark_foreground claro demais (Catppuccin Latte, White):
    // o texto secundário e os rótulos de seção ficam legíveis em todas as camadas.
    function test_lightThemeSecondaryTextIsReadable() {
        const latte = { accent: "#1e66f5", selection: "#ccd0da", muted: "#acb0be", background: "#eff1f5",
                        dark_background: "#e3e4e8", darker_background: "#d7d8dc", lighter_background: "#dce0e8",
                        foreground: "#4c4f69", dark_foreground: "#9ca0b0", light_foreground: "#5c5f77",
                        bright_foreground: "#4c4f69" }
        const white = { background: "#ffffff", dark_background: "#f0f0f0", darker_background: "#e5e5e5",
                        lighter_background: "#fafafa", foreground: "#1a1a1a", dark_foreground: "#c0c0c0",
                        bright_foreground: "#000000", accent: "#000000" }
        for (const pal of [latte, white]) {
            const t = Tokens.compute(pal, false, -1)
            for (const bg of [pal.background, pal.dark_background, pal.darker_background, pal.lighter_background]) {
                verify(Tokens.contrast(t.muted, bg) >= 4.5, "muted " + t.muted + " sobre " + bg)
                verify(Tokens.contrast(t.faint, bg) >= 3.0, "faint " + t.faint + " sobre " + bg)
            }
        }
    }

    function test_lightThemeUsesTheNormalColors() {
        const p = { foreground: "#1b1b22", dark_foreground: "#5c5c69", red: "#c22f4b", accent: "#3d4fd1",
                    darker_background: "#ececf0" }
        const t = Tokens.compute(p, false, -1)
        compare(t.text, "#1b1b22")
        compare(t.danger, "#c22f4b")
        compare(t.ink, "#000000")
        compare(t.accentFg, "#ffffff")
    }

    function test_glassKeepsTheMockupOpacityOnADarkWallpaper() {
        const t = Tokens.compute(null, true, 0.05)
        compare(t.glassAlpha, 0.6)
    }

    function test_glassGetsOpaqueEnoughOnABrightWallpaper() {
        for (const lum of [1, 0.6, -1]) {
            const t = Tokens.compute(null, true, lum)
            verify(t.glassAlpha > 0.6, "alpha " + t.glassAlpha + " for luminance " + lum)
            const behind = lum >= 0 ? Tokens.grayOf(lum) : "#ffffff"
            verify(Tokens.contrast(t.muted, Tokens.mix(behind, t.tint, t.glassAlpha)) >= 4.5)
        }
    }

    function test_lightThemeGlassIsReadableOverBlack() {
        const p = { foreground: "#1b1b22", dark_foreground: "#5c5c69", dark_background: "#f5f5f7" }
        const t = Tokens.compute(p, false, 0.9)
        verify(Tokens.contrast(t.muted, Tokens.mix("#000000", t.tint, t.glassAlpha)) >= 4.5)
    }

    // O fundo de ponta a ponta vai de backdropLow a backdropHigh: nas duas
    // pontas, com ou sem cartão por cima, o texto secundário continua legível.
    function test_backdropKeepsTheTextReadable() {
        const themes = [
            [null, true],
            [{ accent: "#ffd60a", background: "#0e0e10", dark_background: "#0a0a0c", darker_background: "#000000",
               lighter_background: "#18181c", foreground: "#d0d0d0", dark_foreground: "#8a8a92", bright_foreground: "#ffffff" }, true],
            [{ accent: "#1e66f5", background: "#eff1f5", dark_background: "#e3e4e8", darker_background: "#d7d8dc",
               lighter_background: "#dce0e8", foreground: "#4c4f69", dark_foreground: "#9ca0b0", bright_foreground: "#4c4f69" }, false],
            [{ accent: "#000000", background: "#ffffff", dark_background: "#f0f0f0", darker_background: "#e5e5e5",
               lighter_background: "#fafafa", foreground: "#1a1a1a", dark_foreground: "#c0c0c0", bright_foreground: "#000000" }, false]]
        for (const [palette, dark] of themes) {
            const t = Tokens.compute(palette, dark, -1)
            for (const bg of [t.backdropLow, t.backdropHigh]) {
                verify(Tokens.contrast(t.muted, bg) >= 4.5, "muted " + t.muted + " sobre " + bg)
                verify(Tokens.contrast(t.faint, bg) >= 3.0, "faint " + t.faint + " sobre " + bg)
            }
        }
    }

    function test_contrastHelpers() {
        fuzzyCompare(Tokens.contrast("#ffffff", "#000000"), 21, 0.01)
        fuzzyCompare(Tokens.luminance(Tokens.grayOf(0.5)), 0.5, 0.01)
        compare(Tokens.alpha("#a4a7ff", 0.5), "#80a4a7ff")
        compare(Tokens.mix("#000000", "#ffffff", 0.5), "#808080")
    }

    function test_avatarColorIsStable() {
        compare(Tokens.fnv1a("a"), 0xe40c292c)
        const first = Tokens.avatarIndex("0b5c3f9e-item")
        compare(Tokens.avatarIndex("0b5c3f9e-item"), first)
        verify(first >= 0 && first < 5)
        compare(Style.avatarColor("0b5c3f9e-item"), Style.avatarColor("0b5c3f9e-item"))
    }

    function test_initial() {
        compare(Tokens.initial("  github"), "G")
        compare(Tokens.initial("élan"), "É")
        compare(Tokens.initial(""), "?")
        compare(Tokens.initial(undefined), "?")
    }

    function test_styleWithoutThemeUsesTheDefaults() {
        compare(String(Style.accent), "#a4a7ff")
        verify(!Style.glass)
        compare(Style.size.body, 14)
        compare(Style.radius.card, 16)
        compare(Style.sans, "Outfit")
    }
}
