import QtQuick
import QtQuick.Templates as T
import "."

// Controle deslizante: trilho fino, parte cheia no destaque, alça clara.
T.Slider {
    id: control
    implicitWidth: 200
    implicitHeight: 24
    padding: 6
    hoverEnabled: true
    Accessible.name: value

    background: Rectangle {
        x: control.leftPadding
        y: control.topPadding + control.availableHeight / 2 - height / 2
        width: control.availableWidth
        height: 4
        radius: 2
        color: Style.veil(0.12)
        Rectangle {
            width: control.visualPosition * parent.width
            height: parent.height
            radius: 2
            color: Style.accent
        }
    }
    handle: Rectangle {
        x: control.leftPadding + control.visualPosition * (control.availableWidth - width)
        y: control.topPadding + control.availableHeight / 2 - height / 2
        width: 16
        height: 16
        radius: 8
        color: Style.accentHi
        border.width: control.visualFocus ? 2 : 0
        border.color: Style.text
    }
}
