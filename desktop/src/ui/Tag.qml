import QtQuick
import "."

// Etiqueta em pílula, no tom do destaque.
Rectangle {
    property alias text: label.text
    implicitWidth: label.implicitWidth + 20
    implicitHeight: label.implicitHeight + 6
    radius: height / 2
    color: Style.accB
    border.width: 1
    border.color: Style.accLine
    Accessible.role: Accessible.StaticText
    Accessible.name: label.text

    Text {
        id: label
        anchors.centerIn: parent
        font.pixelSize: Style.size.small
        color: Style.text
    }
}
