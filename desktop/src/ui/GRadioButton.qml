import QtQuick
import QtQuick.Templates as T
import "."

// Botão de opção: círculo de 18 px, marcado no destaque.
T.RadioButton {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + implicitIndicatorWidth + spacing + leftPadding + rightPadding)
    implicitHeight: Math.max(28, implicitContentHeight + topPadding + bottomPadding, implicitIndicatorHeight + topPadding + bottomPadding)
    padding: 4
    spacing: 10
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    Accessible.name: text

    indicator: Rectangle {
        x: control.mirrored ? control.width - width - control.rightPadding : control.leftPadding
        y: control.topPadding + (control.availableHeight - height) / 2
        implicitWidth: 18
        implicitHeight: 18
        radius: 9
        color: Style.veil(0.06)
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Style.text : control.checked ? Style.accent : Style.line
        Rectangle {
            anchors.centerIn: parent
            width: 8
            height: 8
            radius: 4
            color: Style.accent
            visible: control.checked
        }
    }
    contentItem: Text {
        leftPadding: !control.mirrored ? control.indicator.width + control.spacing : 0
        rightPadding: control.mirrored ? control.indicator.width + control.spacing : 0
        text: control.text
        font.pixelSize: Style.size.body
        color: Style.text
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.Wrap
    }
}
