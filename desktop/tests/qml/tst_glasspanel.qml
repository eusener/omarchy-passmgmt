import QtQuick
import QtTest
import "../../src/ui"

// O cartão do desbloqueio (artboard GlassUnlock): 380 px, raio 22, degradê
// branco 10% -> 4%, contorno branco 12%, luz no topo branca 22%, sobre a
// tinta da janela. O CSS do mockup dá as cores esperadas em cada ponto.
Item {
    id: scene
    width: 440
    height: 560

    Rectangle {
        anchors.fill: parent
        color: "#1c071e"
    }

    GlassPanel {
        id: card
        x: 30
        y: 30
        width: 380
        height: 500
        radius: 22
        opaque: false
    }

    GlassPanel {
        id: solid
        x: 0
        y: 0
        width: 20
        height: 20
        radius: 0
        opaque: true
        opaqueColor: "#29122a"
        visible: false
    }

    TestCase {
        name: "GlassPanel"
        when: windowShown

        // Mistura do CSS: branco com alfa `a` sobre o fundo.
        function over(a) {
            const bg = [0x1c, 0x07, 0x1e]
            return bg.map(v => Math.round(v + (255 - v) * a))
        }

        function near(pixel, expected, label) {
            const got = [Math.round(pixel.r * 255), Math.round(pixel.g * 255), Math.round(pixel.b * 255)]
            for (let i = 0; i < 3; ++i)
                verify(Math.abs(got[i] - expected[i]) <= 3, label + ": got " + got + ", expected " + expected)
        }

        function test_matchesTheUnlockCard() {
            const image = grabImage(scene)
            // Meio do cartão: degradê a 50% da altura, 7% de branco.
            near(image.pixel(30 + 190, 30 + 250), over(0.07), "middle")
            // Perto do topo (abaixo da linha de luz): ~10%.
            near(image.pixel(30 + 190, 30 + 6), over(0.10 - 0.06 * 6 / 500), "top")
            // Perto da base: ~4%.
            near(image.pixel(30 + 190, 30 + 494), over(0.04 + 0.06 * 6 / 500), "bottom")
            // Contorno (pixel externo, no meio do lado esquerdo): 12% sobre o degradê.
            const mid = 0.07
            near(image.pixel(30, 30 + 250), over(mid + (1 - mid) * 0.12), "border")
            // Linha de luz (segunda linha a partir do topo, no centro): 22% sobre a tinta.
            const top = 0.10
            near(image.pixel(30 + 190, 31), over(top + (1 - top) * 0.22), "highlight")
            // Fora do cartão, no canto arredondado: só o fundo.
            near(image.pixel(31, 31), over(0), "corner")
        }

        function test_opaqueModeIsSolid() {
            solid.visible = true
            wait(50)
            const image = grabImage(scene)
            near(image.pixel(10, 10), [0x29, 0x12, 0x2a], "opaque middle")
            solid.visible = false
        }
    }
}
