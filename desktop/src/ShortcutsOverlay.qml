import QtQuick
import QtQuick.Layouts
import "ui"

// Todos os atalhos, abertos com ? e fechados com Esc ou um clique.
Rectangle {
    id: overlay
    signal closed()
    color: Style.shade(0.6)
    MouseArea { anchors.fill: parent; onClicked: overlay.closed() }

    readonly property var shortcuts: [
        ["Ctrl F", qsTr("Search")],
        ["Ctrl N", qsTr("New item")],
        ["Ctrl E", qsTr("Edit item")],
        ["Ctrl S", qsTr("Save")],
        ["Ctrl C", qsTr("Copy password")],
        ["Ctrl ⇧ C", qsTr("Copy username")],
        ["Ctrl Alt C", qsTr("Copy 2FA code")],
        ["Ctrl Z / Ctrl ⇧ Z", qsTr("Undo / redo while editing")],
        ["Ctrl R", qsTr("Sync now")],
        ["Ctrl L", qsTr("Lock")],
        ["Ctrl ,", qsTr("Settings")],
        ["?", qsTr("Show shortcuts")],
        ["Q", qsTr("Quit")]
    ]

    Item {
        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 460)
        height: column.implicitHeight + 48
        PopupBackground { anchors.fill: parent }
        ColumnLayout {
            id: column
            anchors.fill: parent
            anchors.margins: 24
            spacing: 16
            Text {
                text: qsTr("Keyboard shortcuts")
                font.pixelSize: Style.size.heading
                font.weight: Font.DemiBold
                color: Style.text
            }
            GridLayout {
                columns: 2
                columnSpacing: 20
                rowSpacing: 8
                Layout.fillWidth: true
                Repeater {
                    model: overlay.shortcuts
                    delegate: Kbd {
                        required property var modelData
                        required property int index
                        text: modelData[0]
                        Layout.row: index
                        Layout.column: 0
                    }
                }
                Repeater {
                    model: overlay.shortcuts
                    delegate: Text {
                        required property var modelData
                        required property int index
                        text: modelData[1]
                        font.pixelSize: Style.size.body
                        color: Style.text
                        Layout.row: index
                        Layout.column: 1
                        Layout.fillWidth: true
                    }
                }
            }
        }
    }
}
