import QtQuick
import QtQuick.Templates as T
import "."

// Abas em pílula, como o Segmented, para StackLayouts.
T.TabBar {
    id: control
    implicitWidth: Math.max(implicitBackgroundWidth, contentWidth + leftPadding + rightPadding)
    implicitHeight: 36
    padding: 3
    spacing: 2
    contentItem: ListView {
        model: control.contentModel
        currentIndex: control.currentIndex
        spacing: control.spacing
        orientation: ListView.Horizontal
        boundsBehavior: Flickable.StopAtBounds
        flickableDirection: Flickable.AutoFlickIfNeeded
        snapMode: ListView.SnapToItem
        highlightMoveDuration: 0
    }
    background: Rectangle {
        radius: Style.radius.control
        color: Style.veil(0.06)
        border.width: 1
        border.color: Style.line
    }
}
