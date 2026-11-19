import QtQuick
import QtQuick.Templates as T
import "."

// Botões de diálogo, alinhados à direita, com GButton.
T.DialogButtonBox {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: count > 0 ? implicitContentHeight + topPadding + bottomPadding : 0
    spacing: 8
    padding: 24
    topPadding: 8
    alignment: Qt.AlignRight
    delegate: GButton {
        variant: T.DialogButtonBox.buttonRole === T.DialogButtonBox.AcceptRole || T.DialogButtonBox.buttonRole === T.DialogButtonBox.YesRole ? "primary"
               : T.DialogButtonBox.buttonRole === T.DialogButtonBox.DestructiveRole ? "danger" : "ghost"
    }
    contentItem: ListView {
        implicitWidth: contentWidth
        implicitHeight: 34
        model: control.contentModel
        spacing: control.spacing
        orientation: ListView.Horizontal
        boundsBehavior: Flickable.StopAtBounds
        snapMode: ListView.SnapToItem
    }
    background: null
}
