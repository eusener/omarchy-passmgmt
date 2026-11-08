import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Configurações, dispositivos, Emergency Kit e o que falta no sistema.
Flickable {
    id: root
    contentHeight: column.implicitHeight + 64
    clip: true
    readonly property var s: backend.settings

    function set(key, value) {
        const next = Object.assign({}, backend.settings)
        next[key] = value
        backend.saveSettings(next)
    }

    Component.onCompleted: { backend.loadSettings(); backend.loadDevices(); backend.loadOwnFingerprint(); backend.refreshStatus() }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 720)
        spacing: 8

        Label { text: qsTr("Settings"); font.pixelSize: 24; Layout.bottomMargin: 8 }

        SectionTitle { text: qsTr("Security") }
        SettingRow {
            title: qsTr("Lock after inactivity")
            detail: qsTr("%n minutes without use", "", root.s.auto_lock_minutes || 10)
            control: SpinBox {
                from: 1; to: 240
                value: root.s.auto_lock_minutes || 10
                editable: true
                onValueModified: root.set("auto_lock_minutes", value)
            }
        }
        SettingRow {
            title: qsTr("Quick unlock")
            detail: qsTr("Unlock with your system sign-in for up to 12 hours after typing the master password.")
            control: Switch { checked: root.s.quick_unlock === true; onToggled: root.set("quick_unlock", checked) }
        }
        SettingRow {
            title: qsTr("Clear the clipboard")
            detail: qsTr("%n seconds after copying", "", root.s.clipboard_clear_secs || 90)
            control: SpinBox {
                from: 5; to: 300; stepSize: 5
                value: root.s.clipboard_clear_secs || 90
                editable: true
                onValueModified: root.set("clipboard_clear_secs", value)
            }
        }
        SettingRow {
            title: qsTr("Check for breached passwords")
            detail: qsTr("Only the first 5 characters of each password's hash leave this device.")
            control: Switch { checked: root.s.breach_check !== false; onToggled: root.set("breach_check", checked) }
        }
        SettingRow {
            title: qsTr("Automatic backups")
            detail: qsTr("An encrypted copy of your vaults, kept on this device.")
            control: Switch { checked: root.s.backups !== false; onToggled: root.set("backups", checked) }
        }
        SettingRow {
            title: qsTr("Compare with my other devices on the local network")
            detail: qsTr("Detects a server showing different versions of a vault to different devices.")
            control: Switch { checked: root.s.lan_compare !== false; onToggled: root.set("lan_compare", checked) }
        }

        SectionTitle { text: qsTr("Emergency Kit") }
        SettingRow {
            title: qsTr("Show Emergency Kit")
            detail: qsTr("Asks for your master password again.")
            control: Button { text: qsTr("Show…"); onClicked: kitPassword.open() }
        }

        SectionTitle { text: qsTr("Sharing") }
        SettingRow {
            title: qsTr("Your fingerprint")
            detail: qsTr("Read it to whoever shares a vault with you, so they know the vault reaches you and not someone else.")
            control: Label {
                objectName: "ownFingerprint"
                text: backend.ownFingerprint
                font.family: "monospace"
                color: theme.accent
                wrapMode: Text.WrapAnywhere
                width: 220
            }
        }

        SectionTitle { text: qsTr("Devices") }
        Repeater {
            model: backend.devices
            SettingRow {
                title: modelData.name + (modelData.current ? "  · " + qsTr("this device") : "")
                detail: qsTr("Last seen %1").arg(new Date(modelData.last_seen_at).toLocaleString(Qt.locale(), Locale.ShortFormat))
                control: Button {
                    visible: !modelData.current
                    text: qsTr("Revoke…")
                    flat: true
                    Material.foreground: "#e05555"
                    onClicked: { revokeDialog.device = modelData; revokeDialog.open() }
                }
            }
        }
        Button { objectName: "addDeviceButton"; text: qsTr("Add device…"); onClicked: addDevice.open() }

        SectionTitle { text: qsTr("System") }
        StatusRow {
            ok: backend.screenLockIntegration
            text: ok ? qsTr("The vault locks with the Omarchy screen lock.")
                     : qsTr("Screen lock integration is off: the vault only locks after inactivity. Check that hyprctl is available.")
        }
        StatusRow {
            ok: backend.extensionConnected
            text: ok ? qsTr("Browser extension connected.")
                     : qsTr("Browser extension not connected. Install it in Chromium or Firefox and keep omapasswd running.")
        }
        StatusRow {
            ok: backend.wayland
            text: ok ? qsTr("Wayland session detected.") : qsTr("WAYLAND_DISPLAY is not set: copying to the clipboard won't work from the service.")
        }
        Repeater {
            model: backend.missingTools
            StatusRow {
                ok: false
                text: {
                    const what = {
                        "wl-copy": qsTr("copying passwords"),
                        "hyprctl": qsTr("locking with the screen"),
                        "avahi-publish": qsTr("comparing with devices on the local network"),
                        "systemd-run": qsTr("approval windows"),
                        "pkcheck": qsTr("quick unlock")
                    }[modelData] || modelData
                    return qsTr("%1 is missing, needed for %2.").arg(modelData).arg(what)
                }
            }
        }
    }

    AddDeviceView { id: addDevice; parent: Overlay.overlay }

    Dialog {
        id: kitPassword
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        Overlay.modal: Rectangle { color: "#99000000" }
        title: qsTr("Show Emergency Kit")
        standardButtons: Dialog.Ok | Dialog.Cancel
        onOpened: { pw.text = ""; pw.forceActiveFocus() }
        onAccepted: backend.loadKit(pw.text)
        TextField { id: pw; placeholderText: qsTr("Master password"); echoMode: TextInput.Password; width: 320; onAccepted: kitPassword.accept() }
    }

    Dialog {
        id: revokeDialog
        property var device: ({})
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 460)
        modal: true
        Overlay.modal: Rectangle { color: "#99000000" }
        title: qsTr("Revoke “%1”?").arg(device.name || "")
        standardButtons: Dialog.Cancel
        onOpened: lost.checked = false
        ColumnLayout {
            width: revokeDialog.availableWidth
            Label {
                text: qsTr("The device stops syncing right away and has to sign in again from scratch to come back.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
            CheckBox { id: lost; text: qsTr("It was lost or stolen") }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: qsTr("Revoke")
                    Material.background: "#e05555"
                    onClicked: { backend.revokeDevice(revokeDialog.device.device_id, lost.checked); revokeDialog.close() }
                }
            }
        }
    }

    ThemedDialog {
        id: stolenDialog
        objectName: "stolenDialog"
        width: Math.min(parent ? parent.width - 48 : 500, 500)
        title: qsTr("Device revoked")
        ColumnLayout {
            width: stolenDialog.availableWidth
            Label {
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                text: qsTr("That device keeps your Secret Key and an encrypted copy of your vaults. Revoking it stops syncing, but whoever has it can still try to guess your master password offline. If you think that's possible, run the compromised account flow: it creates a new Secret Key and new keys, and gives you a new Emergency Kit.")
            }
        }
        footer: DialogButtonBox {
            background: null
            Button { text: qsTr("Not now"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            Button {
                objectName: "startCompromised"
                text: qsTr("Change my keys…")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: compromisedDialog.open()
    }

    // Fluxo de conta comprometida: senha atual, senha nova, e tudo é trocado.
    ThemedDialog {
        id: compromisedDialog
        objectName: "compromisedDialog"
        property string failure: ""
        width: Math.min(parent ? parent.width - 48 : 540, 540)
        title: qsTr("Change everything that protects your account")
        closePolicy: backend.busy ? Popup.NoAutoClose : Popup.CloseOnEscape
        onOpened: { failure = ""; current.text = ""; next.text = ""; repeat.text = ""; current.forceActiveFocus() }
        ColumnLayout {
            width: compromisedDialog.availableWidth
            spacing: 10
            Label {
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                opacity: 0.85
                text: qsTr("You get a new Secret Key and a new master password. The vaults you manage get new keys, so nothing added from now on can be read with what the lost device holds. Your other devices are signed out and sign in again with the new Emergency Kit.")
            }
            TextField {
                id: current
                objectName: "compromisedCurrent"
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Current master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            TextField {
                id: next
                objectName: "compromisedNew"
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("New master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            TextField {
                id: repeat
                objectName: "compromisedRepeat"
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Repeat the new master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
                onAccepted: if (changeButton.enabled) changeButton.clicked()
            }
            Label {
                visible: next.text.length > 0 && next.text.length < 10
                text: qsTr("Use at least 10 characters. A passphrase of four or more words is easier to remember.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                font.pixelSize: 12
                color: "#d9a441"
            }
            Label {
                visible: compromisedDialog.failure !== ""
                text: compromisedDialog.failure
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                color: "#e05555"
            }
        }
        footer: DialogButtonBox {
            background: null
            BusyIndicator { running: backend.busy; visible: running; implicitWidth: 32; implicitHeight: 32 }
            Button {
                text: qsTr("Cancel")
                flat: true
                enabled: !backend.busy
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                id: changeButton
                objectName: "compromisedChange"
                text: backend.busy ? qsTr("Changing…") : qsTr("Change everything")
                highlighted: true
                enabled: !backend.busy && current.text !== "" && next.text.length >= 10 && next.text === repeat.text
                onClicked: { compromisedDialog.failure = ""; backend.startCompromisedFlow(current.text, next.text) }
            }
        }
    }

    Connections {
        target: backend
        function onDeviceRevoked(offer) {
            if (offer) stolenDialog.open()
            else toast.show(qsTr("Device revoked."), false)
        }
        function onCompromisedFailed(message) { compromisedDialog.failure = message }
        function onKitChanged() {
            if (backend.kit.compromised === true) {
                compromisedDialog.close()
                // Os campos de senha não ficam na memória da janela.
                current.text = ""; next.text = ""; repeat.text = ""
            }
        }
    }

    component SectionTitle: Label {
        Layout.topMargin: 20
        font.pixelSize: 13
        font.bold: true
        color: theme.accent
    }

    component SettingRow: RowLayout {
        property string title
        property string detail
        property alias control: holder.data
        Layout.fillWidth: true
        spacing: 16
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Label { text: title; wrapMode: Text.Wrap; Layout.fillWidth: true }
            Label { text: detail; visible: detail !== ""; opacity: 0.6; font.pixelSize: 12; wrapMode: Text.Wrap; Layout.fillWidth: true }
        }
        Item { id: holder; implicitWidth: childrenRect.width; implicitHeight: childrenRect.height }
    }

    component StatusRow: RowLayout {
        property bool ok
        property string text
        Layout.fillWidth: true
        Label { text: ok ? "●" : "▲"; color: ok ? "#5cb85c" : "#d9a441" }
        Label { text: parent.text; wrapMode: Text.Wrap; Layout.fillWidth: true; opacity: ok ? 0.7 : 1 }
    }
}
