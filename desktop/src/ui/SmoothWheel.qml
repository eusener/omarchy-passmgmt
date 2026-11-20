import QtQuick
import "."

// Rolagem direta para um Flickable (ou ListView). O padrão do Qt Quick
// transforma cada passo da roda num arremesso com desaceleração, o que deixa
// a rolagem pesada e atrasada. Aqui o touchpad segue o gesto (pixelDelta vezes
// `touchpadGain`) e, ao soltar os dedos, continua com a velocidade do gesto;
// a roda do mouse anda `step` px por clique, com uma animação curta que
// acumula os cliques seguidos.
WheelHandler {
    id: root
    required property Flickable flickable
    property real step: 96
    // Ganho do touchpad: o Omarchy costuma reduzir o gesto
    // (input:touchpad:scroll_factor 0,4); navegadores compensam com inércia.
    property real touchpadGain: 2.5
    // Amostras recentes do gesto (ms, px) para a inércia ao soltar os dedos.
    property var samples: []

    target: null
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
    orientation: Qt.Vertical

    readonly property real minY: flickable.originY - flickable.topMargin
    readonly property real maxY: Math.max(minY, flickable.originY + flickable.contentHeight + flickable.bottomMargin - flickable.height)
    function clamp(y) { return Math.max(minY, Math.min(maxY, y)) }

    onWheel: event => {
        if (flickable.contentHeight <= flickable.height) {
            event.accepted = false
            return
        }
        const now = Date.now()
        if (event.phase === Qt.ScrollEnd) {
            // Dedos soltos: continua deslizando com a velocidade dos últimos
            // ~100 ms, como no navegador.
            const recent = samples.filter(s => now - s[0] <= 100)
            samples = []
            if (recent.length >= 2) {
                const span = Math.max(16, now - recent[0][0])
                const moved = recent.reduce((sum, s) => sum + s[1], 0)
                const velocity = moved / span * 1000
                if (Math.abs(velocity) > 150)
                    flickable.flick(0, Math.max(-6000, Math.min(6000, velocity)))
            }
            event.accepted = true
            return
        }
        flickable.cancelFlick()
        if (event.pixelDelta.y !== 0) {
            // Touchpad: segue o dedo (com o ganho), sem animação.
            anim.stop()
            const dy = event.pixelDelta.y * touchpadGain
            if (event.phase === Qt.ScrollBegin) samples = []
            samples = samples.filter(s => now - s[0] <= 150).concat([[now, dy]])
            flickable.contentY = clamp(flickable.contentY - dy)
        } else {
            const from = anim.running ? anim.to : flickable.contentY
            const to = clamp(from - event.angleDelta.y / 120 * step)
            anim.stop()
            anim.from = flickable.contentY
            anim.to = to
            anim.start()
        }
        event.accepted = true
    }

    property NumberAnimation anim: NumberAnimation {
        target: root.flickable
        property: "contentY"
        duration: 140
        easing.type: Easing.OutCubic
    }
}
