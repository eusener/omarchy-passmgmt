import QtQuick
import "."

// Rolagem direta para um Flickable (ou ListView). O padrão do Qt Quick
// transforma cada passo da roda num arremesso com desaceleração, o que deixa
// a rolagem pesada e atrasada. Aqui o touchpad move o conteúdo pixel a pixel
// (pixelDelta) e a roda do mouse anda `step` px por clique, com uma animação
// curta que acumula os cliques seguidos.
WheelHandler {
    id: root
    required property Flickable flickable
    property real step: 96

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
        flickable.cancelFlick()
        if (event.pixelDelta.y !== 0) {
            // Touchpad: segue o dedo, sem animação.
            anim.stop()
            flickable.contentY = clamp(flickable.contentY - event.pixelDelta.y)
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
