import QtQuick
import QtQuick.Templates as T
import "."

// Diálogo modal: cartão de raio 22 sobre a janela escurecida, título 18/600
// e botões (standardButtons ou os do `footer`) em GDialogButtonBox.
T.Dialog {
    id: control
    parent: T.Overlay.overlay
    anchors.centerIn: parent
    modal: true
    width: Math.min(parent ? parent.width - 48 : 480, 480)
    implicitHeight: (header && header.visible ? header.implicitHeight : 0)
                    + (contentItem ? contentItem.implicitHeight : 0) + topPadding + bottomPadding
                    + (footer && footer.visible ? footer.implicitHeight : 0)
    padding: 24
    topPadding: 8
    bottomPadding: 8
    focus: true

    T.Overlay.modal: Rectangle { color: Style.shade(0.45) }
    T.Overlay.modeless: Rectangle { color: Style.shade(0.25) }

    header: Text {
        visible: control.title !== ""
        text: control.title
        topPadding: 24
        leftPadding: 24
        rightPadding: 24
        bottomPadding: 8
        font.pixelSize: 18
        font.weight: Font.DemiBold
        color: Style.text
        elide: Text.ElideRight
    }
    footer: GDialogButtonBox {
        visible: count > 0
    }
    background: Item {
        Rectangle {
            anchors.fill: parent
            radius: Style.radius.dialog
            color: Style.withAlpha(Style.glass ? Style.tint : Style.detail, Style.glass ? 0.97 : 1)
            border.width: 1
            border.color: Style.veil(0.12)
            Rectangle {
                x: Style.radius.dialog * 0.6
                y: 1
                width: parent.width - 2 * x
                height: 1
                color: Qt.rgba(1, 1, 1, 0.18)
            }
        }
    }
}
