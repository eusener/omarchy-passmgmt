import QtQuick
import QtQuick.Templates as T
import "."

// Botão só com ícone (32 px). Precisa de `text` para o leitor de tela e a dica.
T.Button {
    id: control
    property string iconName
    property int iconSize: 16
    property color iconColor: hovered || checked ? Style.text : Style.muted
    property bool showTip: true

    implicitWidth: 32
    implicitHeight: 32
    padding: 0
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    display: T.AbstractButton.IconOnly
    Accessible.name: text

    contentItem: Item {
        Icon {
            anchors.centerIn: parent
            name: control.iconName
            size: control.iconSize
            color: control.iconColor
        }
    }
    background: Rectangle {
        radius: Style.radius.control
        color: control.hovered || control.checked ? Style.veil(0.08) : "transparent"
        border.width: control.visualFocus ? 2 : 0
        border.color: Style.accent
    }
    GToolTip {
        visible: control.showTip && control.hovered && control.text !== ""
        text: control.text
    }
}
