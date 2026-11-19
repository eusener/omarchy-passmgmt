import QtQuick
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
    // Mantida por compatibilidade; o avatar não brilha mais.
    property bool glow: false
    // Item ainda sem título (um novo): avatar neutro, sem cor sorteada.
    readonly property bool blank: title.trim() === ""
    property color color: blank ? Style.surface : Style.avatarColor(itemId !== "" ? itemId : title)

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

        // Luz de 1 px no topo (inset 0 1px 0, branco 35%).
        border.width: root.blank ? 1 : 0
        border.color: Style.line

        Rectangle {
            visible: !root.blank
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
            color: root.blank ? Style.muted : Style.avatarFg
        }
    }
}
