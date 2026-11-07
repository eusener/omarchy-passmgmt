import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// O daemon não respondeu: o app tenta iniciá-lo uma vez e, se não der, diz
// o motivo e como resolver, em vez de abrir vazio.
Item {
    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width - 64, 520)
        spacing: 12
        Label {
            text: qsTr("The omapasswd service is not running")
            font.pixelSize: 22
            Layout.fillWidth: true
            wrapMode: Text.Wrap
        }
        Label {
            text: qsTr("The app keeps no keys itself; the local service does. Start it with:")
            opacity: 0.8
            Layout.fillWidth: true
            wrapMode: Text.Wrap
        }
        TextArea {
            text: "systemctl --user enable --now omapasswd.socket"
            readOnly: true
            selectByMouse: true
            font.family: "monospace"
            Layout.fillWidth: true
        }
        Label {
            visible: backend.daemonStartError !== ""
            text: qsTr("Starting it automatically failed: %1").arg(backend.daemonStartError)
            color: "#e05555"
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        Label {
            text: qsTr("Trying to connect again every second…")
            opacity: 0.6
        }
    }
}
