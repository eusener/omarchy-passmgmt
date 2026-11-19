import QtQuick
import QtQuick.Templates as T
import "."

// Barra de rolagem fina, que aparece ao rolar ou passar o mouse.
T.ScrollBar {
    id: control
    implicitWidth: 10
    implicitHeight: 10
    padding: 2
    minimumSize: 0.1
    visible: policy !== T.ScrollBar.AlwaysOff && size < 1
    contentItem: Rectangle {
        implicitWidth: 6
        implicitHeight: 6
        radius: 3
        color: control.pressed ? Style.veil(0.4) : Style.veil(0.22)
        opacity: control.active || control.hovered ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 200 } }
    }
}
