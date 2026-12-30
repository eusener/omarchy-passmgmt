import QtQuick
import QtQuick.Templates as T
import "."

// Campo de busca: ícone à esquerda, atalho à direita. `large` é a busca do
// acesso rápido (64 px, texto 24 fino, sem caixa).
T.TextField {
    id: control
    property string shortcut: ""
    property bool large: false

    implicitWidth: 240
    implicitHeight: large ? 64 : 40
    leftPadding: large ? 24 + 24 + 16 : 12 + 16 + 8
    rightPadding: (large ? 24 : 12) + (hint.visible ? hint.width + 8 : 0)
    verticalAlignment: TextInput.AlignVCenter
    font.family: Style.sans
    font.pixelSize: large ? Style.size.large : Style.size.row
    font.weight: Font.Light
    color: Style.text
    selectionColor: Style.accent
    selectedTextColor: Style.accentFg
    placeholderTextColor: Style.faint
    cursorDelegate: Rectangle {
        width: 2
        color: Style.accent
        visible: control.activeFocus && control.cursorVisible
    }
    Accessible.role: Accessible.EditableText
    Accessible.name: placeholderText

    background: Rectangle {
        radius: Style.radius.row
        color: control.large ? "transparent" : Style.veil(0.06)
        border.width: control.large ? 0 : control.activeFocus ? 1 : 1
        border.color: control.activeFocus ? Style.accLine : Style.line

        Rectangle {
            visible: !control.large
            x: Style.radius.row * 0.6
            y: 1
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, 0.08)
        }
        Icon {
            name: "search"
            size: control.large ? 24 : 16
            color: Style.muted
            anchors.verticalCenter: parent.verticalCenter
            x: control.mirrored ? parent.width - width - (control.large ? 24 : 12) : (control.large ? 24 : 12)
        }
        Text {
            x: control.leftPadding
            width: parent.width - control.leftPadding - control.rightPadding
            anchors.verticalCenter: parent.verticalCenter
            visible: control.length === 0 && control.preeditText === ""
            text: control.placeholderText
            font: control.font
            color: control.placeholderTextColor
            elide: Text.ElideRight
            horizontalAlignment: control.mirrored ? Text.AlignRight : Text.AlignLeft
        }
        Kbd {
            id: hint
            visible: control.shortcut !== ""
            text: control.shortcut
            anchors.verticalCenter: parent.verticalCenter
            x: control.mirrored ? (control.large ? 24 : 12) : parent.width - width - (control.large ? 24 : 12)
        }
    }
}
