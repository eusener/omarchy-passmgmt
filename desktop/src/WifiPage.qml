import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Wi-Fi: as redes salvas neste computador e as guardadas no cofre, lado a
// lado. Daqui o usuário faz o backup das redes do sistema e as restaura numa
// máquina nova, em lote. O sistema pede a autorização dele quando precisa.
Flickable {
    id: root
    SmoothWheel { flickable: root }
    objectName: "wifiPage"
    contentHeight: column.implicitHeight + 64
    clip: true

    readonly property var w: backend.wifi
    readonly property var system: w.system || []
    readonly property var vault: w.vault || []
    property var pickedSystem: ({})
    property var pickedVault: ({})
    property string message: ""
    property bool messageIsError: false

    Component.onCompleted: backend.loadWifi()

    function count(map) { return Object.keys(map).filter(k => map[k]).length }
    function toggle(which, key, on) {
        const copy = Object.assign({}, root[which])
        copy[key] = on
        root[which] = copy
    }
    function reasonText(reason) {
        if (reason === "agent") return qsTr("Password not available for backup: it is kept in your desktop keyring, not by the system.")
        if (reason === "unsupported") return qsTr("Not supported: enterprise (802.1X) and WEP networks are not backed up.")
        if (reason === "ssid") return qsTr("Not supported: the network name is not valid text.")
        return ""
    }
    function securityText(s) {
        return s === "open" ? qsTr("Open") : s === "sae" ? "WPA3" : s === "wpa_psk" ? "WPA2" : qsTr("Other")
    }
    function backupSelected() {
        backend.backupWifi(Object.keys(pickedSystem).filter(k => pickedSystem[k]))
    }
    function restoreSelected() {
        const items = root.vault.filter(v => pickedVault[v.vault_id + "/" + v.id]).map(v => ({ vault_id: v.vault_id, id: v.id }))
        backend.restoreWifi(items, [])
    }

    Connections {
        target: backend
        function onWifiDone(action, r) {
            root.messageIsError = false
            if (action === "backup") {
                root.pickedSystem = ({})
                const parts = []
                if ((r.created || []).length) parts.push(qsTr("%n new", "", r.created.length))
                if ((r.updated || []).length) parts.push(qsTr("%n updated", "", r.updated.length))
                if ((r.unchanged || []).length) parts.push(qsTr("%n already up to date", "", r.unchanged.length))
                let text = parts.length ? qsTr("Backup done: %1.").arg(parts.join(", ")) : qsTr("Nothing was backed up.")
                const skipped = (r.unavailable || []).map(u => u.ssid)
                if (skipped.length)
                    text += " " + qsTr("Skipped, password not available: %1.").arg(skipped.join(", "))
                root.message = text
            } else {
                const conflicts = r.conflicts || []
                const parts = []
                if ((r.written || []).length) parts.push(qsTr("%n configured", "", r.written.length))
                if ((r.unchanged || []).length) parts.push(qsTr("%n already configured", "", r.unchanged.length))
                let text = parts.length ? qsTr("Restore done: %1.").arg(parts.join(", ")) : ""
                const rejected = (r.rejected || []).map(x => x.ssid)
                if (rejected.length) {
                    text += " " + qsTr("Refused, invalid data: %1.").arg(rejected.join(", "))
                    root.messageIsError = true
                }
                root.message = text.trim()
                if (conflicts.length) {
                    replaceDialog.ssids = conflicts
                    replaceDialog.items = (r.items || []).filter(i => {
                        const v = root.vault.find(x => x.vault_id === i.vault_id && x.id === i.id)
                        return v && conflicts.indexOf(v.ssid) >= 0
                    })
                    replaceDialog.open()
                } else {
                    root.pickedVault = ({})
                }
            }
        }
        function onWifiFailed(message, denied) {
            root.messageIsError = true
            root.message = denied ? qsTr("The system authorization was denied or cancelled, so no network was changed.") : message
        }
    }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 760)
        spacing: 8

        Text { text: qsTr("Wi-Fi"); font.pixelSize: Style.size.page; font.weight: Font.DemiBold; color: Style.text }
        Label {
            text: qsTr("Keep the passwords of your Wi-Fi networks in the vault and put them back on a new or reinstalled computer. The system may ask for your password to read or change saved networks.")
            wrapMode: Text.Wrap
            opacity: 0.8
            Layout.fillWidth: true
        }

        Label {
            objectName: "wifiNoBackend"
            visible: root.w.loaded === true && !root.w.backend && !root.w.error
            text: qsTr("No supported network manager was found. omapasswd works with NetworkManager and iwd; start one of them to back up or restore networks.")
            wrapMode: Text.Wrap
            color: Style.warn
            Layout.fillWidth: true
        }
        Label {
            visible: !!root.w.error
            text: root.w.error || ""
            wrapMode: Text.Wrap
            color: Style.danger
            Layout.fillWidth: true
        }
        Rectangle {
            objectName: "wifiMessage"
            visible: root.message !== ""
            Layout.fillWidth: true
            implicitHeight: messageLabel.implicitHeight + 16
            radius: Style.radius.row
            color: root.messageIsError ? Style.withAlpha(Style.danger, 0.14) : Style.withAlpha(Style.ok, 0.14)
            border.color: root.messageIsError ? Style.danger : Style.ok
            Label {
                id: messageLabel
                anchors.fill: parent
                anchors.margins: 8
                text: root.message
                wrapMode: Text.Wrap
            }
        }

        // Redes deste computador.
        RowLayout {
            visible: !!root.w.backend
            Layout.fillWidth: true
            Layout.topMargin: 12
            Label {
                text: qsTr("On this computer") + (root.w.backend === "iwd" ? " · iwd" : " · NetworkManager")
                font.bold: true
                Layout.fillWidth: true
            }
            GButton {
                objectName: "wifiSelectAllSystem"
                flat: true
                text: qsTr("Select all")
                onClicked: {
                    const all = {}
                    for (const n of root.system) if (n.available) all[n.ssid] = true
                    root.pickedSystem = all
                }
            }
            GButton {
                objectName: "wifiBackup"
                highlighted: true
                enabled: root.count(root.pickedSystem) > 0 && !backend.busy
                text: root.count(root.pickedSystem) === 0 ? qsTr("Back up") : qsTr("Back up %n network(s)", "", root.count(root.pickedSystem))
                onClicked: root.backupSelected()
            }
        }
        Label {
            visible: !!root.w.backend && root.system.length === 0
            text: qsTr("No Wi-Fi networks are saved on this computer.")
            opacity: 0.6
        }
        Repeater {
            model: root.w.backend ? root.system : []
            delegate: Rectangle {
                id: sysRow
                required property var modelData
                required property int index
                Layout.fillWidth: true
                implicitHeight: sysCol.implicitHeight + 16
                radius: Style.radius.row
                color: Style.surface
                ColumnLayout {
                    id: sysCol
                    anchors.fill: parent
                    anchors.margins: 8
                    spacing: 0
                    RowLayout {
                        Layout.fillWidth: true
                        GCheckBox {
                            objectName: "wifiSystem_" + sysRow.index
                            enabled: sysRow.modelData.available
                            checked: root.pickedSystem[sysRow.modelData.ssid] === true
                            onToggled: root.toggle("pickedSystem", sysRow.modelData.ssid, checked)
                        }
                        Label { text: sysRow.modelData.ssid; Layout.fillWidth: true; elide: Text.ElideRight; opacity: sysRow.modelData.available ? 1 : 0.6 }
                        Label { text: root.securityText(sysRow.modelData.security); opacity: 0.6 }
                        Label { visible: sysRow.modelData.hidden; text: qsTr("Hidden"); opacity: 0.6 }
                        Label { visible: sysRow.modelData.in_vault; text: qsTr("In vault"); color: Style.accent }
                    }
                    Label {
                        objectName: "wifiReason_" + sysRow.index
                        visible: !sysRow.modelData.available
                        text: root.reasonText(sysRow.modelData.unavailable_reason)
                        wrapMode: Text.Wrap
                        color: Style.warn
                        font.pixelSize: Style.size.small
                        Layout.fillWidth: true
                        Layout.leftMargin: 48
                    }
                }
            }
        }

        // Redes do cofre.
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 16
            Label { text: qsTr("In your vault"); font.bold: true; Layout.fillWidth: true }
            GButton {
                flat: true
                visible: !!root.w.backend
                text: qsTr("Select all")
                onClicked: {
                    const all = {}
                    for (const v of root.vault) all[v.vault_id + "/" + v.id] = true
                    root.pickedVault = all
                }
            }
            GButton {
                objectName: "wifiRestore"
                visible: !!root.w.backend
                highlighted: true
                enabled: root.count(root.pickedVault) > 0 && !backend.busy
                text: root.count(root.pickedVault) === 0 ? qsTr("Restore") : qsTr("Restore %n network(s)", "", root.count(root.pickedVault))
                onClicked: root.restoreSelected()
            }
        }
        Label {
            visible: root.vault.length === 0
            text: qsTr("No Wi-Fi networks in the vault yet.")
            opacity: 0.6
        }
        Repeater {
            model: root.vault
            delegate: Rectangle {
                id: vaultRow
                required property var modelData
                required property int index
                readonly property string key: modelData.vault_id + "/" + modelData.id
                Layout.fillWidth: true
                implicitHeight: vaultLine.implicitHeight + 16
                radius: Style.radius.row
                color: Style.surface
                RowLayout {
                    id: vaultLine
                    anchors.fill: parent
                    anchors.margins: 8
                    GCheckBox {
                        objectName: "wifiVault_" + vaultRow.index
                        visible: !!root.w.backend
                        checked: root.pickedVault[vaultRow.key] === true
                        onToggled: root.toggle("pickedVault", vaultRow.key, checked)
                    }
                    Label { text: vaultRow.modelData.ssid; Layout.fillWidth: true; elide: Text.ElideRight; Layout.leftMargin: root.w.backend ? 0 : 8 }
                    Label { text: root.securityText(vaultRow.modelData.security); opacity: 0.6 }
                    Label { visible: vaultRow.modelData.on_system; text: qsTr("On this computer"); opacity: 0.6 }
                    GButton {
                        objectName: "wifiQr_" + vaultRow.index
                        flat: true
                        text: qsTr("QR code")
                        onClicked: qrDialog.show(vaultRow.modelData.vault_id, vaultRow.modelData.id)
                    }
                }
            }
        }
    }

    WifiQrDialog { id: qrDialog; objectName: "wifiPageQr" }

    ThemedDialog {
        id: replaceDialog
        objectName: "wifiReplaceDialog"
        property var ssids: []
        property var items: []
        title: qsTr("Replace %n network(s)?", "", ssids.length)
        Label {
            anchors.fill: parent
            text: qsTr("Already configured on this computer with a different password or security: %1. Replace with the vault's version? Other settings of the network(s) stay as they are.", "", replaceDialog.ssids.length).arg(replaceDialog.ssids.join(", "))
            wrapMode: Text.Wrap
        }
        footer: GDialogButtonBox {
            background: null
            GButton { text: qsTr("Keep current"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            GButton {
                objectName: "wifiReplaceConfirm"
                text: qsTr("Replace")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: backend.restoreWifi(items, ssids)
        onRejected: root.pickedVault = ({})
    }
}
