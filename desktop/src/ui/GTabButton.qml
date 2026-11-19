import QtQuick
import QtQuick.Templates as T
import "."

T.TabButton {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: 30
    padding: 6
    leftPadding: 14
    rightPadding: 14
    hoverEnabled: true
    Accessible.name: text
    contentItem: Text {
        text: control.text
        font.pixelSize: Style.size.body
        font.weight: control.checked ? Font.Medium : Font.Normal
        color: control.checked ? Style.text : Style.muted
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    background: Rectangle {
        radius: Style.radius.control - 2
        color: control.checked ? Style.accA : control.hovered ? Style.veil(0.06) : "transparent"
        border.width: control.visualFocus ? 2 : control.checked ? 1 : 0
        border.color: control.visualFocus ? Style.accent : Style.accLine
    }
}
