import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Mostra o QR de uso único para um dispositivo novo entrar na conta.
Popup {
    id: root
    modal: true
    Overlay.modal: Rectangle { color: Style.shade(0.6) }
    width: Math.min(parent.width - 48, 460)
    padding: 24
    anchors.centerIn: parent
    readonly property var p: backend.pairing
    property int remaining: 0

    onOpened: backend.startPairing()
    onClosed: backend.cancelPairing()

    background: Rectangle {
        radius: Style.radius.dialog
        color: Style.withAlpha(Style.glass ? Style.tint : Style.detail, Style.glass ? 0.97 : 1)
        border.width: 1
        border.color: Style.veil(0.12)
    }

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
        Text { text: qsTr("Add a device"); font.pixelSize: Style.size.heading; font.weight: Font.DemiBold; color: Style.text }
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
            // O QR precisa de fundo branco para ser lido, em qualquer tema.
            color: "white"
            radius: Style.radius.row
            visible: root.p.state === "waiting"
            Image {
                anchors.fill: parent
                anchors.margins: 8
                source: root.p.qr_svg ? "data:image/svg+xml;utf8," + encodeURIComponent(root.p.qr_svg) : ""
                sourceSize: Qt.size(480, 480)
                smooth: false
            }
        }
        GBusyIndicator { running: root.p.state === "starting"; visible: running; Layout.alignment: Qt.AlignHCenter }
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
            color: Style.accent
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        Label {
            visible: root.p.state === "failed"
            text: root.p.error || qsTr("Pairing failed.")
            color: Style.danger
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        RowLayout {
            Layout.fillWidth: true
            GButton {
                visible: root.p.state === "failed" || (root.p.state === "waiting" && root.remaining === 0)
                text: qsTr("New code")
                flat: true
                onClicked: backend.startPairing()
            }
            Item { Layout.fillWidth: true }
            GButton { text: root.p.state === "paired" ? qsTr("Done") : qsTr("Cancel"); onClicked: root.close() }
        }
    }
}
