import QtQuick
import "."

// Rolagem de touchpad e roda do mouse para um Flickable, ListView ou GridView.
// Coloque dentro da view e aponte `flickable`.
//
// O tratamento padrão do Qt Quick deixa o touchpad lento e aos degraus aqui:
// o Hyprland reduz o gesto por input:touchpad:scroll_factor (no Omarchy, 0,4,
// pensado para navegadores, que somam aceleração própria), o pixelDelta chega
// arredondado para pixels inteiros e Flickable.flick() não anda quando chamado
// a partir de um gesto de roda. Por isso:
//   - `touchpadGain` desfaz o scroll_factor (2,5 para o 0,4 do Omarchy);
//   - o passo vem de angleDelta / 12, que traz o mesmo movimento com cerca de
//     12 vezes a resolução do pixelDelta;
//   - ao soltar os dedos, continua deslizando com desaceleração constante
//     (uma animação própria);
//   - um clique da roda do mouse anda `step` px com uma animação curta que
//     acumula os cliques seguidos.
WheelHandler {
    id: root
    required property Flickable flickable
    property real step: 96
    property real deceleration: 5000
    property real touchpadGain: 2.5
    property bool animationsEnabled: true

    property real _velocity: 0
    property real _lastAt: 0

    target: null
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
    orientation: Qt.Vertical

    readonly property real minY: flickable.originY - flickable.topMargin
    readonly property real maxY: Math.max(minY, flickable.originY + flickable.contentHeight + flickable.bottomMargin - flickable.height)
    function clamp(y) { return Math.max(minY, Math.min(maxY, y)) }

    function stop() { anim.stop() }

    function coast(velocity) {
        const speed = Math.min(Math.abs(velocity), 6000)
        const distance = speed * speed / (2 * deceleration)
        const to = clamp(flickable.contentY + (velocity < 0 ? distance : -distance))
        const duration = animationsEnabled ? Math.round(speed / deceleration * 1000) : 0
        if (duration <= 0 || Math.abs(to - flickable.contentY) < 1)
            return
        anim.easing.type = Easing.OutQuad
        anim.duration = duration
        anim.from = flickable.contentY
        anim.to = to
        anim.restart()
    }

    onWheel: event => {
        if (flickable.contentHeight + flickable.topMargin + flickable.bottomMargin <= flickable.height) {
            event.accepted = false
            return
        }
        const now = Date.now()
        const touchpad = (event.device && event.device.type === PointerDevice.TouchPad)
            || event.phase !== Qt.NoScrollPhase || event.pixelDelta.y !== 0
        if (!touchpad) {
            // Roda do mouse: passos animados que somam cliques seguidos.
            const from = anim.running ? anim.to : flickable.contentY
            const to = clamp(from - event.angleDelta.y / 120 * step)
            anim.stop()
            anim.easing.type = Easing.OutCubic
            anim.duration = animationsEnabled ? 140 : 0
            if (anim.duration <= 0) {
                flickable.contentY = to
                return
            }
            anim.from = flickable.contentY
            anim.to = to
            anim.start()
            return
        }
        if (event.phase === Qt.ScrollEnd) {
            // O gesto termina com um evento vazio: mantém o movimento.
            if (now - _lastAt < 80 && Math.abs(_velocity) > 200)
                coast(_velocity)
            _velocity = 0
            return
        }
        if (event.phase === Qt.ScrollBegin) {
            // Gesto novo: não herda a velocidade do anterior.
            _velocity = 0
            _lastAt = 0
        }
        const d = (event.angleDelta.y !== 0 ? event.angleDelta.y / 12 : event.pixelDelta.y) * touchpadGain
        anim.stop()
        if (flickable.flicking)
            flickable.cancelFlick()
        flickable.contentY = clamp(flickable.contentY - d)
        const dt = now - _lastAt
        const v = (dt > 0 && dt < 80) ? d * 1000 / dt : 0
        _velocity = dt >= 80 ? v : _velocity * 0.7 + v * 0.3
        _lastAt = now
    }

    property NumberAnimation anim: NumberAnimation {
        target: root.flickable
        property: "contentY"
    }

    property Connections dragStop: Connections {
        target: root.flickable
        function onDraggingChanged() {
            if (root.flickable.dragging)
                root.anim.stop()
        }
    }
}
