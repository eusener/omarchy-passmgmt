import QtQuick
import QtQuick.Templates as T
import "."

// Caixa de seleção de 18 px, marcada no destaque.
T.CheckBox {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + implicitIndicatorWidth + spacing + leftPadding + rightPadding)
    implicitHeight: Math.max(28, implicitContentHeight + topPadding + bottomPadding, implicitIndicatorHeight + topPadding + bottomPadding)
    padding: 4
    spacing: 10
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    Accessible.name: text

    indicator: Rectangle {
        x: control.text ? (control.mirrored ? control.width - width - control.rightPadding : control.leftPadding) : control.leftPadding + (control.availableWidth - width) / 2
        y: control.topPadding + (control.availableHeight - height) / 2
        implicitWidth: 18
        implicitHeight: 18
        radius: 5
        color: control.checked ? Style.accent : Style.veil(0.06)
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Style.text : control.checked ? Style.accent : Style.line
        Icon {
            anchors.centerIn: parent
            visible: control.checked
            name: "check"
            size: 14
            color: Style.accentFg
        }
    }
    contentItem: Text {
        leftPadding: control.indicator && !control.mirrored ? control.indicator.width + control.spacing : 0
        rightPadding: control.indicator && control.mirrored ? control.indicator.width + control.spacing : 0
        text: control.text
        font.pixelSize: Style.size.body
        color: Style.text
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.Wrap
    }
}
