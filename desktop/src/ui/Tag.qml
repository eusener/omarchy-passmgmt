import QtQuick
import "."

// Etiqueta em pílula, no tom do destaque (`danger`: no tom de erro, para
// "Vencido").
Rectangle {
    property alias text: label.text
    property bool danger: false
    implicitWidth: label.implicitWidth + 20
    implicitHeight: label.implicitHeight + 6
    radius: height / 2
    color: danger ? Style.withAlpha(Style.danger, 0.16) : Style.accB
    border.width: 1
    border.color: danger ? Style.withAlpha(Style.danger, 0.45) : Style.accLine
    Accessible.role: Accessible.StaticText
    Accessible.name: label.text

    Text {
        id: label
        anchors.centerIn: parent
        font.pixelSize: Style.size.small
        color: parent.danger ? Style.danger : Style.text
    }
}
