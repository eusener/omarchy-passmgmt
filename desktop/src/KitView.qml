import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// O Emergency Kit na tela. Logo depois do cadastro ele só sai com a
// confirmação de que foi guardado; sem ele (e sem outro dispositivo) a conta
// não volta.
Rectangle {
    id: root
    // Cobre tudo: quase opaco também no vidro.
    color: Style.glass ? Style.withAlpha(Style.tint, 0.98) : Style.detail
    readonly property var kit: backend.kit
    readonly property bool fresh: kit.fresh === true

    MouseArea { anchors.fill: parent }

    Flickable {
        id: pageFlick
        anchors.fill: parent
        contentHeight: column.implicitHeight + 96
        clip: true
        SmoothWheel { flickable: pageFlick }
        ColumnLayout {
            id: column
            anchors.horizontalCenter: parent.horizontalCenter
            y: 40
            width: Math.min(root.width - 64, 640)
            spacing: 16

            Text { text: root.kit.compromised === true ? qsTr("Your new Emergency Kit") : qsTr("Your Emergency Kit"); font.pixelSize: Style.size.page; font.weight: Font.DemiBold; color: Style.text }
            // Depois do fluxo de conta comprometida: o que mudou e o que falta.
            Rectangle {
                objectName: "compromisedNotes"
                visible: root.kit.compromised === true
                Layout.fillWidth: true
                implicitHeight: notes.implicitHeight + 24
                radius: Style.radius.row
                color: Style.withAlpha(Style.warn, 0.14)
                ColumnLayout {
                    id: notes
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 8
                    Label {
                        text: qsTr("Your keys were changed. The old Emergency Kit no longer signs in; keep it only while you still need automatic backups made before today, which open with it.")
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        color: Style.warn
                    }
                    Label {
                        visible: (root.kit.waiting_for_manager || []).length > 0
                        text: qsTr("Shared vaults managed by someone else get new keys when their manager next syncs: %1.").arg((root.kit.waiting_for_manager || []).join(", "))
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        color: Style.warn
                    }
                    Label {
                        visible: (root.kit.failed || []).length > 0
                        text: qsTr("These vaults could not be updated: %1. Ask whoever manages them to remove you and share them with you again.").arg((root.kit.failed || []).map(f => f.vault).join(", "))
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        color: Style.danger
                    }
                }
            }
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
                            Label { text: modelData[0]; opacity: 0.6; font.pixelSize: Style.size.small }
                            Label {
                                text: modelData[1] || ""
                                font.family: modelData[2] ? "monospace" : Qt.application.font.family
                                font.pixelSize: modelData[2] ? Style.size.strong : Style.size.body
                                wrapMode: Text.WrapAnywhere
                                Layout.fillWidth: true
                            }
                        }
                    }
                }
                Rectangle {
                    Layout.preferredWidth: 180
                    Layout.preferredHeight: 180
                    // O QR precisa de fundo branco para ser lido, em qualquer tema.
                    color: "white"
                    radius: Style.radius.row
                    Image {
                        anchors.fill: parent
                        anchors.margins: 8
                        source: root.kit.qr_svg ? "data:image/svg+xml;utf8," + encodeURIComponent(root.kit.qr_svg) : ""
                        sourceSize: Qt.size(400, 400)
                        smooth: false
                    }
                }
            }

            GButton {
                text: qsTr("Save as PDF…")
                highlighted: !root.fresh || !saved.checked
                onClicked: backend.saveKitPdf()
            }
            GCheckBox {
                id: saved
                visible: root.fresh
                text: qsTr("I saved my Emergency Kit somewhere safe")
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                GButton {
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
