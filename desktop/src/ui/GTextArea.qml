import QtQuick
import QtQuick.Templates as T
import "."

// Área de texto no estilo dos campos (notas, códigos de recuperação).
T.TextArea {
    id: control
    property bool mono: false

    implicitWidth: 200
    implicitHeight: Math.max(88, contentHeight + topPadding + bottomPadding)
    padding: 12
    font.family: mono ? Style.mono : Style.sans
    font.pixelSize: Style.size.strong
    color: Style.text
    selectionColor: Style.accent
    selectedTextColor: Style.accentFg
    placeholderTextColor: Style.faint
    wrapMode: TextEdit.Wrap
    cursorDelegate: Rectangle {
        width: 2
        color: Style.accent
        visible: control.activeFocus && control.cursorVisible
    }
    Accessible.role: Accessible.EditableText
    Accessible.name: placeholderText

    background: Item {
        Rectangle {
            anchors.fill: parent
            anchors.margins: -4
            radius: Style.radius.row + 4
            color: "transparent"
            border.width: 4
            border.color: Style.accB
            visible: control.activeFocus
        }
        Rectangle {
            anchors.fill: parent
            radius: Style.radius.row
            color: Style.veil(0.06)
            border.width: 1
            border.color: control.activeFocus ? Style.withAlpha(Style.accent, 0.55) : Style.line
        }
        Text {
            x: control.leftPadding
            y: control.topPadding
            width: parent.width - control.leftPadding - control.rightPadding
            visible: control.length === 0 && control.preeditText === ""
            text: control.placeholderText
            font: control.font
            color: control.placeholderTextColor
            wrapMode: Text.Wrap
        }
    }
}
