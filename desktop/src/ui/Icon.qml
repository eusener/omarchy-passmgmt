import QtQuick
import QtQuick.Controls.impl
import "."

// Ícone de traço do Lucide (src/icons), tingido com `color`.
Item {
    id: root
    property string name
    property int size: 16
    property color color: Style.muted
    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    IconImage {
        anchors.fill: parent
        source: root.name ? Qt.resolvedUrl("../icons/" + root.name + ".svg") : ""
        sourceSize: Qt.size(root.size, root.size)
        color: root.color
    }
}
