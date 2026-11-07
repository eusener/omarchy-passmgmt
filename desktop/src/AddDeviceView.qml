import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Mostra o QR de uso único para um dispositivo novo entrar na conta.
Popup {
    id: root
    modal: true
    Overlay.modal: Rectangle { color: "#99000000" }
    width: Math.min(parent.width - 48, 460)
    padding: 24
    anchors.centerIn: parent
    readonly property var p: backend.pairing
    property int remaining: 0

    onOpened: backend.startPairing()
    onClosed: backend.cancelPairing()

    background: Rectangle { color: "#1d1d22"; radius: Math.min(12, theme.radius * 2); border.color: "#2c2c33" }

    Timer {
        interval: 1000
        repeat: true
        running: root.opened && root.p.state === "waiting"
        triggeredOnStart: true
        onTriggered: root.remaining = Math.max(0, Math.round((root.p.expires_at - Date.now()) / 1000))
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 12
        Label { text: qsTr("Add a device"); font.pixelSize: 20 }
        Label {
            text: qsTr("On the new device, choose “Use another device” and scan this code. It works once, for 5 minutes, and only carries your Secret Key and server: the new device still needs your master password.")
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            opacity: 0.8
        }
        Rectangle {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 240
            Layout.preferredHeight: 240
            color: "white"
            radius: Math.min(4, theme.radius)
            visible: root.p.state === "waiting"
            Image {
                anchors.fill: parent
                anchors.margins: 8
                source: root.p.qr_svg ? "data:image/svg+xml;utf8," + encodeURIComponent(root.p.qr_svg) : ""
                sourceSize: Qt.size(480, 480)
                smooth: false
            }
        }
        BusyIndicator { running: root.p.state === "starting"; visible: running; Layout.alignment: Qt.AlignHCenter }
        Label {
            Layout.alignment: Qt.AlignHCenter
            visible: root.p.state === "waiting"
            text: root.remaining > 0 ? qsTr("Expires in %1:%2").arg(Math.floor(root.remaining / 60)).arg(String(root.remaining % 60).padStart(2, "0"))
                                     : qsTr("This code expired.")
            opacity: 0.7
        }
        Label {
            visible: root.p.state === "paired"
            text: qsTr("Done. The new device can now sign in with your master password.")
            color: theme.accent
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        Label {
            visible: root.p.state === "failed"
            text: root.p.error || qsTr("Pairing failed.")
            color: "#e05555"
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        RowLayout {
            Layout.fillWidth: true
            Button {
                visible: root.p.state === "failed" || (root.p.state === "waiting" && root.remaining === 0)
                text: qsTr("New code")
                flat: true
                onClicked: backend.startPairing()
            }
            Item { Layout.fillWidth: true }
            Button { text: root.p.state === "paired" ? qsTr("Done") : qsTr("Cancel"); onClicked: root.close() }
        }
    }
}
