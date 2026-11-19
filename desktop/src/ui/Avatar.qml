import QtQuick
import QtQuick.Effects
import "."

// Avatar do item: a inicial do título sobre uma cor da paleta, sempre a mesma
// para o mesmo item (FNV-1a do id).
Item {
    id: root
    property string itemId
    property string title
    property int size: 34
    property real radius: 10
    property int fontSize: 14
    property bool glow: false
    property color color: Style.avatarColor(itemId !== "" ? itemId : title)

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    Rectangle {
        id: tile
        anchors.fill: parent
        radius: root.radius
        gradient: Gradient {
            GradientStop { position: 0; color: Style.withAlpha(root.color, 0.93) }
            GradientStop { position: 1; color: root.color }
        }
        layer.enabled: root.glow
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: Style.accGlow
            shadowBlur: 0.6
            blurMax: 24
            shadowVerticalOffset: 4
            shadowHorizontalOffset: 0
        }

        // Luz de 1 px no topo (inset 0 1px 0, branco 35%).
        Rectangle {
            x: root.radius * 0.6
            y: 0
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, 0.35)
        }

        Text {
            anchors.centerIn: parent
            text: Style.initial(root.title)
            font.pixelSize: root.fontSize
            font.weight: Font.Bold
            color: Style.avatarFg
        }
    }
}
