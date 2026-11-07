import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

Rectangle {
    id: overlay
    signal closed()
    color: "#cc000000"
    MouseArea { anchors.fill: parent; onClicked: overlay.closed() }

    readonly property var shortcuts: [
        ["Ctrl+F", qsTr("Search")],
        ["Ctrl+N", qsTr("New item")],
        ["Ctrl+E", qsTr("Edit item")],
        ["Ctrl+S", qsTr("Save")],
        ["Ctrl+C", qsTr("Copy password")],
        ["Ctrl+Shift+C", qsTr("Copy username")],
        ["Ctrl+Alt+C", qsTr("Copy 2FA code")],
        ["Ctrl+Z / Ctrl+Shift+Z", qsTr("Undo / redo while editing")],
        ["Ctrl+R", qsTr("Sync now")],
        ["Ctrl+L", qsTr("Lock")],
        ["Ctrl+,", qsTr("Settings")],
        ["?", qsTr("Show shortcuts")],
        ["Q", qsTr("Quit")]
    ]

    Rectangle {
        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 460)
        height: grid.implicitHeight + 48
        radius: Math.min(12, theme.radius * 2)
        color: "#1d1d22"
        GridLayout {
            id: grid
            anchors.fill: parent
            anchors.margins: 24
            columns: 2
            columnSpacing: 24
            rowSpacing: 8
            Repeater {
                model: overlay.shortcuts.length * 2
                Label {
                    readonly property var pair: overlay.shortcuts[Math.floor(index / 2)]
                    text: index % 2 === 0 ? pair[0] : pair[1]
                    color: index % 2 === 0 ? theme.accent : "white"
                    font.family: index % 2 === 0 ? "monospace" : Qt.application.font.family
                }
            }
        }
    }
}
