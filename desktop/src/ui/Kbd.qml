import QtQuick
import "."

// Atalho de teclado, como "Ctrl C": mono 11, contorno fino.
Rectangle {
    property alias text: label.text
    implicitWidth: label.implicitWidth + 14
    implicitHeight: label.implicitHeight + 4
    radius: Style.radius.kbd
    color: Style.veil(0.04)
    border.width: 1
    border.color: Style.line
    Accessible.role: Accessible.StaticText
    Accessible.name: label.text

    Text {
        id: label
        anchors.centerIn: parent
        font.family: Style.mono
        font.pixelSize: Style.size.caption
        color: Style.muted
    }
}
