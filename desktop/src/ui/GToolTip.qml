import QtQuick
import QtQuick.Templates as T
import "."

// Dica flutuante: pílula escura com texto 12.
T.ToolTip {
    id: control
    x: parent ? (parent.width - implicitWidth) / 2 : 0
    y: -implicitHeight - 6
    delay: 400
    margins: 6
    padding: 6
    leftPadding: 10
    rightPadding: 10
    implicitWidth: Math.min(320, contentItem.implicitWidth + leftPadding + rightPadding)
    implicitHeight: contentItem.implicitHeight + topPadding + bottomPadding
    closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutsideParent | T.Popup.CloseOnReleaseOutsideParent

    contentItem: Text {
        text: control.text
        font.pixelSize: Style.size.small
        color: Style.text
        wrapMode: Text.Wrap
    }
    background: Rectangle {
        radius: 8
        color: Style.withAlpha(Style.side, 0.96)
        border.width: 1
        border.color: Style.line
    }
}
