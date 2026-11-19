import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// QR code de uma rede, no formato que a câmera do celular entende para
// conectar sem digitar a senha. O daemon gera o SVG; a senha não passa aqui.
ThemedDialog {
    id: dialog
    objectName: "wifiQrDialog"
    property string ssid: ""
    property string svg: ""
    title: qsTr("Connect to %1").arg(ssid)
    standardButtons: Dialog.Close

    function show(vaultId, itemId) {
        svg = ""
        ssid = ""
        backend.loadWifiQr(vaultId, itemId)
        open()
    }

    Connections {
        target: backend
        function onWifiQrReady(ssid, svg) { dialog.ssid = ssid; dialog.svg = svg }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 12
        Label {
            text: qsTr("Point a phone camera at the code to join the network.")
            wrapMode: Text.Wrap
            opacity: 0.8
            Layout.fillWidth: true
        }
        Rectangle {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 264
            Layout.preferredHeight: 264
            // O QR precisa de fundo branco para ser lido, em qualquer tema.
            color: "white"
            radius: Style.radius.row
            Image {
                objectName: "wifiQrImage"
                anchors.fill: parent
                anchors.margins: 4
                source: dialog.svg ? "data:image/svg+xml;utf8," + encodeURIComponent(dialog.svg) : ""
                sourceSize: Qt.size(256, 256)
                fillMode: Image.PreserveAspectFit
            }
            GBusyIndicator { anchors.centerIn: parent; running: dialog.svg === "" }
        }
    }
}
