import QtQuick
import QtQuick.Templates as T
import "."

// Número com − e + nas pontas, no estilo dos campos.
T.SpinBox {
    id: control
    implicitWidth: 132
    implicitHeight: 36
    leftPadding: 36
    rightPadding: 36
    editable: false
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    font.pixelSize: Style.size.strong
    Accessible.name: value

    validator: IntValidator { bottom: Math.min(control.from, control.to); top: Math.max(control.from, control.to) }

    contentItem: TextInput {
        text: control.displayText
        font: control.font
        color: Style.text
        selectionColor: Style.accent
        selectedTextColor: Style.accentFg
        horizontalAlignment: Qt.AlignHCenter
        verticalAlignment: Qt.AlignVCenter
        readOnly: !control.editable
        validator: control.validator
        inputMethodHints: Qt.ImhFormattedNumbersOnly
    }
    down.indicator: Rectangle {
        x: control.mirrored ? control.width - width : 0
        height: control.height
        implicitWidth: 34
        color: control.down.pressed ? Style.veil(0.12) : control.down.hovered ? Style.veil(0.07) : "transparent"
        radius: Style.radius.control
        Icon { anchors.centerIn: parent; name: "chevron-left"; size: 14; color: Style.muted }
    }
    up.indicator: Rectangle {
        x: control.mirrored ? 0 : control.width - width
        height: control.height
        implicitWidth: 34
        color: control.up.pressed ? Style.veil(0.12) : control.up.hovered ? Style.veil(0.07) : "transparent"
        radius: Style.radius.control
        Icon { anchors.centerIn: parent; name: "chevron-right"; size: 14; color: Style.muted }
    }
    background: Rectangle {
        radius: Style.radius.control
        color: Style.veil(0.06)
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Style.accent : Style.line
    }
}
