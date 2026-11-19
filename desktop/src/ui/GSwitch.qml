import QtQuick
import QtQuick.Templates as T
import "."

// Interruptor: texto à esquerda, trilho de 34×20 à direita.
T.Switch {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + implicitIndicatorWidth + spacing + leftPadding + rightPadding)
    implicitHeight: Math.max(28, implicitContentHeight + topPadding + bottomPadding, implicitIndicatorHeight + topPadding + bottomPadding)
    padding: 4
    spacing: 12
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    Accessible.name: text

    indicator: Rectangle {
        x: control.mirrored ? control.leftPadding : control.width - width - control.rightPadding
        y: control.topPadding + (control.availableHeight - height) / 2
        implicitWidth: 34
        implicitHeight: 20
        radius: 10
        color: control.checked ? Style.accent : Style.veil(0.12)
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Style.text : control.checked ? Style.accent : Style.line
        Rectangle {
            x: control.checked !== control.mirrored ? parent.width - width - 2 : 2
            y: 2
            width: 16
            height: 16
            radius: 8
            color: control.checked ? Style.accentFg : Style.muted
            Behavior on x { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
        }
    }
    contentItem: Text {
        leftPadding: control.mirrored ? control.indicator.width + control.spacing : 0
        rightPadding: control.mirrored ? 0 : control.indicator.width + control.spacing
        text: control.text
        font.pixelSize: Style.size.body
        color: Style.text
        wrapMode: Text.Wrap
        verticalAlignment: Text.AlignVCenter
    }
}
