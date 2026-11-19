import QtQuick
import QtQuick.Effects
import "."

// Ponto de status com brilho da própria cor.
Item {
    id: root
    property color color: Style.ok
    property bool glow: true
    property int size: 8
    property real radius: size / 2
    implicitWidth: size
    implicitHeight: size

    Rectangle {
        id: dot
        anchors.fill: parent
        radius: root.radius
        color: root.color
        layer.enabled: root.glow
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: dot.color
            shadowBlur: 0.35
            blurMax: 24
            shadowHorizontalOffset: 0
            shadowVerticalOffset: 0
        }
    }
}
