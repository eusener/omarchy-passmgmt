import QtQuick
import QtQuick.Controls
import QtQuick.Templates as T
import "."

// Lista de escolha no estilo dos campos.
T.ComboBox {
    id: control
    implicitWidth: Math.max(160, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: 40
    leftPadding: 12
    rightPadding: 12 + 16 + 8
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    font.pixelSize: Style.size.strong
    Accessible.name: displayText

    delegate: GMenuItem {
        required property var modelData
        required property int index
        width: ListView.view.width
        text: control.textRole ? (modelData[control.textRole] ?? "") : modelData
        highlighted: control.highlightedIndex === index
        checked: control.currentIndex === index
    }
    indicator: Icon {
        x: control.mirrored ? 12 : control.width - width - 12
        y: (control.height - height) / 2
        name: "chevron-down"
        color: Style.muted
    }
    contentItem: Text {
        text: control.displayText
        font: control.font
        color: Style.text
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    background: Rectangle {
        radius: Style.radius.row
        color: Style.veil(control.hovered ? 0.09 : 0.06)
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Style.accent : Style.line
    }
    popup: T.Popup {
        y: control.height + 4
        width: control.width
        implicitHeight: Math.min(contentItem.implicitHeight + 12, 320)
        padding: 6
        contentItem: ListView {
            id: popupList
            clip: true
            implicitHeight: contentHeight
            model: control.delegateModel
            currentIndex: control.highlightedIndex
            ScrollIndicator.vertical: ScrollIndicator {}
            SmoothWheel { flickable: popupList }
        }
        background: PopupBackground {}
    }
}
