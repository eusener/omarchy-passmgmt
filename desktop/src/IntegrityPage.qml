import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Integridade: o código de cada cofre, para comparar com outro dispositivo, e
// o estado da comparação automática na rede local. Um servidor que mostra
// versões diferentes do mesmo cofre a dispositivos diferentes aparece aqui.
Flickable {
    id: root
    SmoothWheel { flickable: root }
    contentHeight: column.implicitHeight + 64
    clip: true

    Component.onCompleted: backend.loadIntegrity()
    Timer { interval: 10000; repeat: true; running: root.visible; onTriggered: backend.loadIntegrity() }

    function vaultName(id) {
        for (const v of backend.vaults) if (v.vault_id === id) return v.name
        return id
    }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 720)
        spacing: 8

        Text { text: qsTr("Integrity"); font.pixelSize: Style.size.page; font.weight: Font.DemiBold; color: Style.text }
        Label {
            text: qsTr("Each vault has a short code that changes with every edit. Two of your devices showing the same code see exactly the same vault. Devices on the same network compare these codes on their own.")
            wrapMode: Text.Wrap
            opacity: 0.8
            Layout.fillWidth: true
        }

        Repeater {
            model: backend.integrity
            ColumnLayout {
                id: account
                readonly property var a: modelData
                Layout.fillWidth: true
                spacing: 8

                Label {
                    visible: account.a.single_device === true
                    text: qsTr("This is your only device, so there is nothing to compare with yet. Add another device to detect a misbehaving server.")
                    wrapMode: Text.Wrap
                    color: Style.warn
                    Layout.fillWidth: true
                }
                Label {
                    text: !account.a.lan.enabled ? qsTr("Local network comparison is off.")
                        : account.a.lan.blocked ? qsTr("Other devices can't reach this one. %1").arg(account.a.lan.firewall_hint || "")
                        : account.a.lan.listening ? qsTr("Listening on the local network · %n device(s) seen", "", account.a.lan.peers_seen || 0)
                        : qsTr("Not listening on the local network: %1").arg(account.a.lan.last_error || qsTr("starting"))
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    opacity: 0.8
                }

                Repeater {
                    model: account.a.vaults
                    Rectangle {
                        id: vaultCard
                        readonly property var v: modelData
                        property bool showProof: false
                        Layout.fillWidth: true
                        implicitHeight: vaultColumn.implicitHeight + 24
                        radius: Style.radius.card
                        color: v.fork ? Style.withAlpha(Style.danger, 0.14) : Style.glass ? Style.veil(Style.cardAlpha + 0.02) : Style.raised
                        border.width: 1
                        border.color: v.fork ? Style.danger : Style.line
                        ColumnLayout {
                            id: vaultColumn
                            anchors.fill: parent
                            anchors.margins: 12
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: root.vaultName(v.vault_id); font.bold: true; Layout.fillWidth: true }
                                Label { text: v.code; font.family: Style.mono; font.pixelSize: Style.size.heading; color: Style.accent }
                            }
                            Label {
                                visible: !!v.fork
                                text: qsTr("Alert: the server showed this device and another one different versions of this vault (%1 and %2). Syncing for it is paused. Contact whoever runs your server.").arg(v.fork ? v.fork.mine_seq : 0).arg(v.fork ? v.fork.theirs_seq : 0)
                                color: Style.danger
                                wrapMode: Text.Wrap
                                Layout.fillWidth: true
                            }
                            // As duas cabeças assinadas pelo servidor que não se
                            // estendem uma à outra: a prova, para quem administra o servidor.
                            GButton {
                                objectName: "forkProofToggle"
                                visible: !!(v.fork && v.fork.proof)
                                flat: true
                                text: vaultCard.showProof ? qsTr("Hide proof") : qsTr("Show proof")
                                onClicked: vaultCard.showProof = !vaultCard.showProof
                            }
                            Label {
                                visible: vaultCard.showProof
                                text: qsTr("The two versions signed by the server, which don't extend each other. Select and copy them to send to whoever runs your server.")
                                wrapMode: Text.Wrap
                                opacity: 0.8
                                font.pixelSize: Style.size.small
                                Layout.fillWidth: true
                            }
                            GTextArea {
                                objectName: "forkProof"
                                visible: vaultCard.showProof
                                text: v.fork && v.fork.proof ? JSON.stringify(v.fork.proof, null, 2) : ""
                                readOnly: true
                                selectByMouse: true
                                wrapMode: TextEdit.WrapAnywhere
                                font.family: Style.mono
                                font.pixelSize: Style.size.small
                                Layout.fillWidth: true
                            }
                            Label {
                                visible: v.frozen === true && !v.fork
                                text: qsTr("Syncing for this vault is paused.")
                                color: Style.warn
                            }
                            Label {
                                text: v.last_compared ? qsTr("Last compared %1").arg(new Date(v.last_compared).toLocaleString(Qt.locale(), Locale.ShortFormat))
                                                      : qsTr("Never compared with another device")
                                opacity: 0.6
                                font.pixelSize: Style.size.small
                            }
                            Label {
                                visible: v.needs_comparison === true
                                text: qsTr("Compare this code with one of your other devices.")
                                color: Style.warn
                                font.pixelSize: Style.size.small
                            }
                        }
                    }
                }
            }
        }
    }
}
