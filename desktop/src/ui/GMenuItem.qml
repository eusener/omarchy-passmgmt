import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import "."

// Item de menu: ícone opcional, texto e atalho à direita.
T.MenuItem {
    id: control
    property string iconName
    property string shortcut: ""

    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: 32
    leftPadding: 10
    rightPadding: 10
    spacing: 10
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    Accessible.name: text

    contentItem: RowLayout {
        spacing: control.spacing
        Icon {
            visible: control.iconName !== "" || control.checkable
            name: control.checkable ? (control.checked ? "check" : "") : control.iconName
            color: control.highlighted ? Style.text : Style.muted
        }
        Text {
            text: control.text
            font.pixelSize: Style.size.body
            color: Style.text
            elide: Text.ElideRight
            Layout.fillWidth: true
        }
        Text {
            visible: control.shortcut !== ""
            text: control.shortcut
            font.family: Style.mono
            font.pixelSize: Style.size.caption
            color: Style.faint
        }
    }
    background: Rectangle {
        radius: 8
        color: control.highlighted || control.hovered ? Style.veil(0.08) : "transparent"
        border.width: control.visualFocus ? 1 : 0
        border.color: Style.accLine
    }
}
