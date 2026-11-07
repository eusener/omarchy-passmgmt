import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// O Emergency Kit na tela. Logo depois do cadastro ele só sai com a
// confirmação de que foi guardado; sem ele (e sem outro dispositivo) a conta
// não volta.
Rectangle {
    id: root
    color: "#0e0e10"
    readonly property var kit: backend.kit
    readonly property bool fresh: kit.fresh === true

    MouseArea { anchors.fill: parent }

    Flickable {
        anchors.fill: parent
        contentHeight: column.implicitHeight + 96
        clip: true
        ColumnLayout {
            id: column
            anchors.horizontalCenter: parent.horizontalCenter
            y: 40
            width: Math.min(root.width - 64, 640)
            spacing: 14

            Label { text: qsTr("Your Emergency Kit"); font.pixelSize: 24 }
            Label {
                text: qsTr("Save it as a PDF and print it, or store it somewhere only you can reach. With it and your master password you can sign in on any device. Nobody, not even your server, can recover your Secret Key.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                opacity: 0.8
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 24
                GridLayout {
                    columns: 1
                    rowSpacing: 4
                    Layout.fillWidth: true
                    Repeater {
                        model: [
                            [qsTr("Email"), root.kit.email, false],
                            [qsTr("Server"), root.kit.server_url, false],
                            [qsTr("Secret Key"), root.kit.secret_key, true],
                            [qsTr("Server fingerprint"), root.kit.server_fingerprint, true]
                        ]
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.bottomMargin: 8
                            spacing: 2
                            Label { text: modelData[0]; opacity: 0.6; font.pixelSize: 12 }
                            Label {
                                text: modelData[1] || ""
                                font.family: modelData[2] ? "monospace" : Qt.application.font.family
                                font.pixelSize: modelData[2] ? 15 : 14
                                wrapMode: Text.WrapAnywhere
                                Layout.fillWidth: true
                            }
                        }
                    }
                }
                Rectangle {
                    Layout.preferredWidth: 180
                    Layout.preferredHeight: 180
                    color: "white"
                    radius: Math.min(4, theme.radius)
                    Image {
                        anchors.fill: parent
                        anchors.margins: 6
                        source: root.kit.qr_svg ? "data:image/svg+xml;utf8," + encodeURIComponent(root.kit.qr_svg) : ""
                        sourceSize: Qt.size(400, 400)
                        smooth: false
                    }
                }
            }

            Button {
                text: qsTr("Save as PDF…")
                highlighted: !root.fresh || !saved.checked
                onClicked: backend.saveKitPdf()
            }
            CheckBox {
                id: saved
                visible: root.fresh
                text: qsTr("I saved my Emergency Kit somewhere safe")
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: root.fresh ? qsTr("Continue") : qsTr("Close")
                    highlighted: root.fresh
                    enabled: !root.fresh || saved.checked
                    onClicked: backend.clearKit()
                }
            }
        }
    }

    Connections {
        target: backend
        function onKitSaved(path) { toast.show(qsTr("Emergency Kit saved to %1").arg(path), false); saved.checked = true }
    }
}
