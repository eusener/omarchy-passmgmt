import QtQuick
import "."

// Ponto de status, na cor do estado.
Item {
    id: root
    property color color: Style.ok
    // Mantida por compatibilidade; o ponto não brilha mais.
    property bool glow: false
    property int size: 8
    property real radius: size / 2
    implicitWidth: size
    implicitHeight: size

    Rectangle {
        id: dot
        anchors.fill: parent
        radius: root.radius
        color: root.color
    }
}
