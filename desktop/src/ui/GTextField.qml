import QtQuick
import QtQuick.Templates as T
import "."

// Campo de texto. `deep` é o campo do desbloqueio (48 px, fundo escuro,
// contorno no destaque). Com foco, ganha anel de 4 px no tom do destaque.
T.TextField {
    id: control
    property bool deep: false
    property bool mono: false
    property bool invalid: false

    implicitWidth: 200
    implicitHeight: deep ? 48 : 40
    leftPadding: deep ? 16 : 12
    rightPadding: deep ? 16 : 12
    verticalAlignment: TextInput.AlignVCenter
    font.family: mono ? Style.mono : Style.sans
    font.pixelSize: deep ? Style.size.strong : Style.size.body
    font.letterSpacing: echoMode === TextInput.Password ? 1.6 : 0
    color: Style.text
    selectionColor: Style.accent
    selectedTextColor: Style.accentFg
    placeholderTextColor: Style.faint
    passwordCharacter: "•"
    cursorDelegate: Rectangle {
        width: 2
        color: Style.accent
        visible: control.activeFocus && control.cursorVisible
    }
    Accessible.role: Accessible.EditableText
    Accessible.name: placeholderText

    background: Item {
        // Anel de foco por fora do campo.
        Rectangle {
            anchors.fill: parent
            anchors.margins: -4
            radius: field.radius + 4
            color: "transparent"
            border.width: 4
            border.color: control.invalid ? Style.withAlpha(Style.danger, 0.18) : Style.accB
            visible: control.activeFocus || control.deep
        }
        Rectangle {
            id: field
            anchors.fill: parent
            radius: control.deep ? Style.radius.card : Style.radius.row
            color: control.deep ? Style.shade(0.22) : Style.veil(0.06)
            border.width: 1
            border.color: control.invalid ? Style.danger
                        : control.deep || control.activeFocus ? Style.withAlpha(Style.accent, 0.55) : Style.line
        }
        Text {
            x: control.leftPadding
            width: parent.width - control.leftPadding - control.rightPadding
            anchors.verticalCenter: parent.verticalCenter
            visible: control.length === 0 && control.preeditText === ""
            text: control.placeholderText
            font.family: Style.sans
            font.pixelSize: control.font.pixelSize
            color: control.placeholderTextColor
            elide: Text.ElideRight
            horizontalAlignment: control.mirrored ? Text.AlignRight : Text.AlignLeft
        }
    }
}
