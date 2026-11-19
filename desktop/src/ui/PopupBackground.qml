import QtQuick
import QtQuick.Effects
import "."

// Fundo de menus e listas suspensas: quase opaco (popups não ganham o blur
// do compositor), contorno, luz no topo e sombra.
Item {
    Rectangle {
        id: panel
        anchors.fill: parent
        radius: Style.radius.card
        color: Style.withAlpha(Style.glass ? Style.tint : Style.raised, Style.glass ? 0.97 : 1)
        border.width: 1
        border.color: Style.line
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: Qt.rgba(0, 0, 0, 0.45)
            shadowBlur: 0.8
            blurMax: 32
            shadowVerticalOffset: 12
            shadowHorizontalOffset: 0
        }
        Rectangle {
            x: panel.radius * 0.6
            y: 1
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, 0.12)
        }
    }
}
