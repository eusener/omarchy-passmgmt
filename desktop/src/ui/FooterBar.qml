import QtQuick
import QtQuick.Layouts
import "."

// Rodapé com a divisória no topo e véu escuro: atalhos e informações.
Rectangle {
    default property alias content: row.data
    property int horizontalPadding: 20
    implicitHeight: row.implicitHeight + 20
    color: Style.glass ? Style.shade(0.14) : Style.withAlpha(Style.side, 0.6)

    Rectangle {
        anchors.top: parent.top
        width: parent.width
        height: 1
        color: Style.line
    }
    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: parent.horizontalPadding
        anchors.rightMargin: parent.horizontalPadding
        anchors.topMargin: 10
        anchors.bottomMargin: 10
        spacing: 16
    }
}
