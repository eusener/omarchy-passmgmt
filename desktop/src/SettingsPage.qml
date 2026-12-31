import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Configurações, dispositivos, Emergency Kit e o que falta no sistema.
Flickable {
    id: root
    SmoothWheel { flickable: root }
    contentHeight: column.implicitHeight + 64
    clip: true
    readonly property var s: backend.settings

    function set(key, value) {
        const next = Object.assign({}, backend.settings)
        next[key] = value
        backend.saveSettings(next)
    }

    Component.onCompleted: { backend.loadSettings(); backend.loadDevices(); backend.loadOwnFingerprint(); backend.loadSecurityKeys(); backend.refreshStatus() }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 720)
        spacing: 8

        Text { text: qsTr("Settings"); font.pixelSize: Style.size.page; font.weight: Font.DemiBold; color: Style.text; Layout.bottomMargin: 4 }

        SectionTitle { text: qsTr("Appearance") }
        SettingRow {
            title: qsTr("Transparency")
            detail: theme.hyprland && theme.blur
                ? qsTr("The window shows your wallpaper blurred behind it.")
                : qsTr("Needs Hyprland with blur turned on (decoration:blur). Until then, the window stays opaque.")
            control: GSwitch {
                objectName: "transparencySwitch"
                checked: Style.prefs.transparency
                onToggled: Style.prefs.transparency = checked
            }
        }

        SectionTitle { text: qsTr("Bar and session") }
        SettingRow {
            title: qsTr("Show icon in the tray")
            detail: qsTr("The icon in the Omarchy bar shows whether the vault is locked. With it on, closing the window keeps omapasswd running.")
            control: GSwitch { objectName: "traySwitch"; checked: root.s.tray !== false; onToggled: root.set("tray", checked) }
        }
        SettingRow {
            title: qsTr("Start with the session")
            detail: qsTr("omapasswd starts in the background, in the tray, when you log in to Omarchy.")
            control: GSwitch { objectName: "autostartSwitch"; checked: backend.autostart; onToggled: backend.autostart = checked }
        }

        SectionTitle { text: qsTr("Security") }
        SettingRow {
            title: qsTr("Lock after inactivity")
            detail: qsTr("%n minutes without use", "", root.s.auto_lock_minutes || 10)
            control: GSpinBox {
                from: 1; to: 240
                value: root.s.auto_lock_minutes || 10
                editable: true
                onValueModified: root.set("auto_lock_minutes", value)
            }
        }
        SettingRow {
            title: qsTr("Quick unlock")
            detail: qsTr("Unlock with your system sign-in for up to 12 hours after typing the master password.")
            control: GSwitch { checked: root.s.quick_unlock === true; onToggled: root.set("quick_unlock", checked) }
        }
        SettingRow {
            title: qsTr("Clear the clipboard")
            detail: qsTr("%n seconds after copying", "", root.s.clipboard_clear_secs || 90)
            control: GSpinBox {
                from: 5; to: 300; stepSize: 5
                value: root.s.clipboard_clear_secs || 90
                editable: true
                onValueModified: root.set("clipboard_clear_secs", value)
            }
        }
        SettingRow {
            title: qsTr("Check for breached passwords")
            detail: qsTr("Only the first 5 characters of each password's hash leave this device.")
            control: GSwitch { checked: root.s.breach_check !== false; onToggled: root.set("breach_check", checked) }
        }
        SettingRow {
            title: qsTr("Automatic backups")
            detail: qsTr("An encrypted copy of your vaults, kept on this device.")
            control: GSwitch { checked: root.s.backups !== false; onToggled: root.set("backups", checked) }
        }
        SettingRow {
            title: qsTr("Compare with my other devices on the local network")
            detail: qsTr("Detects a server showing different versions of a vault to different devices.")
            control: GSwitch { checked: root.s.lan_compare !== false; onToggled: root.set("lan_compare", checked) }
        }

        // Chaves FIDO2: destravam o cofre (hmac-secret) e podem ser exigidas
        // para registrar dispositivos novos.
        SectionTitle { text: qsTr("Security keys") }
        Label {
            visible: (backend.securityKeys.keys || []).length === 0
            text: qsTr("Unlock with a FIDO2 key (YubiKey, SoloKey, Nitrokey…) and its PIN instead of typing the master password. The master password keeps working, and is asked for again every 14 days.")
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            opacity: 0.6
            font.pixelSize: Style.size.small
        }
        Repeater {
            model: backend.securityKeys.keys || []
            SettingRow {
                objectName: "securityKey_" + modelData.name
                title: modelData.name
                detail: qsTr("Added %1").arg(new Date(modelData.created_at).toLocaleDateString(Qt.locale(), Locale.ShortFormat))
                control: GButton {
                    text: qsTr("Remove…")
                    flat: true
                    onClicked: removeKeyDialog.openFor(modelData)
                }
            }
        }
        SettingRow {
            visible: (backend.securityKeys.keys || []).length > 0
            title: qsTr("Require the key to sign in on new devices")
            detail: backend.securityKeys.require_second_factor === null || backend.securityKeys.require_second_factor === undefined
                ? qsTr("The server can't be reached right now.")
                : qsTr("Your password and Secret Key alone won't register a new device.")
            control: GSwitch {
                objectName: "requireSecondFactor"
                enabled: backend.securityKeys.require_second_factor === true || backend.securityKeys.require_second_factor === false
                checked: backend.securityKeys.require_second_factor === true
                onToggled: backend.setRequireSecondFactor(checked)
            }
        }
        GButton {
            objectName: "addSecurityKey"
            text: qsTr("Add security key…")
            enabled: backend.securityKey.library !== false
            onClicked: addKeyDialog.open()
        }
        Label {
            visible: backend.securityKey.library === false
            text: qsTr("libfido2 is missing, so security keys can't be used. Install the libfido2 package.")
            color: Style.warn
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            font.pixelSize: Style.size.small
        }

        SectionTitle { text: qsTr("Emergency Kit") }
        SettingRow {
            title: qsTr("Show Emergency Kit")
            detail: qsTr("Asks for your master password again.")
            control: GButton { text: qsTr("Show…"); onClicked: kitPassword.open() }
        }

        SectionTitle { text: qsTr("Sharing") }
        SettingRow {
            title: qsTr("Your fingerprint")
            detail: qsTr("Read it to whoever shares a vault with you, so they know the vault reaches you and not someone else.")
            control: Label {
                objectName: "ownFingerprint"
                text: backend.ownFingerprint
                font.family: Style.mono
                color: Style.accent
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
                control: GButton {
                    visible: !modelData.current
                    text: qsTr("Revoke…")
                    flat: true
                    onClicked: { revokeDialog.device = modelData; revokeDialog.open() }
                }
            }
        }
        GButton { objectName: "addDeviceButton"; text: qsTr("Add device…"); onClicked: addDevice.open() }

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
            objectName: "legacyExtensionRow"
            visible: backend.legacyExtension
            ok: false
            text: qsTr("An old copy of the browser extension, loaded by hand, is still connected. In chrome://extensions, remove the omapasswd with the ID jplaacjndnnlppcdgafkfepeccmhibof; the one installed with the package stays.")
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

    GDialog {
        id: kitPassword
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        Overlay.modal: Rectangle { color: Style.shade(0.6) }
        title: qsTr("Show Emergency Kit")
        standardButtons: Dialog.Ok | Dialog.Cancel
        onOpened: { pw.text = ""; pw.forceActiveFocus() }
        onAccepted: backend.loadKit(pw.text)
        GTextField { id: pw; placeholderText: qsTr("Master password"); echoMode: TextInput.Password; width: 320; onAccepted: kitPassword.accept() }
    }

    GDialog {
        id: revokeDialog
        property var device: ({})
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 460)
        modal: true
        Overlay.modal: Rectangle { color: Style.shade(0.6) }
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
            GCheckBox { id: lost; text: qsTr("It was lost or stolen") }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                GButton {
                    text: qsTr("Revoke")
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
        footer: GDialogButtonBox {
            background: null
            GButton { text: qsTr("Not now"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            GButton {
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
            spacing: 8
            Label {
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                opacity: 0.85
                text: qsTr("You get a new Secret Key and a new master password. The vaults you manage get new keys, so nothing added from now on can be read with what the lost device holds. Your other devices are signed out and sign in again with the new Emergency Kit.")
            }
            GTextField {
                id: current
                objectName: "compromisedCurrent"
                placeholderText: qsTr("Current master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            GTextField {
                id: next
                objectName: "compromisedNew"
                placeholderText: qsTr("New master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            GTextField {
                id: repeat
                objectName: "compromisedRepeat"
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
                font.pixelSize: Style.size.small
                color: Style.warn
            }
            Label {
                visible: compromisedDialog.failure !== ""
                text: compromisedDialog.failure
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                color: Style.danger
            }
        }
        footer: GDialogButtonBox {
            background: null
            GBusyIndicator { running: backend.busy; visible: running; implicitWidth: 32; implicitHeight: 32 }
            GButton {
                text: qsTr("Cancel")
                flat: true
                enabled: !backend.busy
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            GButton {
                id: changeButton
                objectName: "compromisedChange"
                text: backend.busy ? qsTr("Changing…") : qsTr("Change everything")
                highlighted: true
                enabled: !backend.busy && current.text !== "" && next.text.length >= 10 && next.text === repeat.text
                onClicked: { compromisedDialog.failure = ""; backend.startCompromisedFlow(current.text, next.text) }
            }
        }
    }

    ThemedDialog {
        id: addKeyDialog
        objectName: "addKeyDialog"
        property string failure: ""
        title: qsTr("Add security key")
        onOpened: { failure = ""; keyName.text = ""; keyPinField.text = ""; keyName.forceActiveFocus() }
        ColumnLayout {
            width: addKeyDialog.availableWidth
            Label {
                text: qsTr("Connect the key. You'll touch it twice: once to create its credential and once to protect your vault with it.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                opacity: 0.85
            }
            GTextField {
                id: keyName
                objectName: "keyName"
                placeholderText: qsTr("Name (e.g. blue YubiKey)")
                Layout.fillWidth: true
            }
            GTextField {
                id: keyPinField
                objectName: "keyPin"
                placeholderText: qsTr("Security key PIN (empty for fingerprint keys)")
                echoMode: TextInput.Password
                Layout.fillWidth: true
                onAccepted: if (addKeyButton.enabled) addKeyButton.clicked()
            }
            Label {
                visible: backend.busy
                text: qsTr("Touch the key when it blinks…")
                color: Style.accent
            }
            Label {
                objectName: "addKeyFailure"
                visible: addKeyDialog.failure !== ""
                text: addKeyDialog.failure
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                color: Style.danger
            }
        }
        footer: GDialogButtonBox {
            background: null
            GBusyIndicator { running: backend.busy; visible: running; implicitWidth: 32; implicitHeight: 32 }
            GButton { text: qsTr("Cancel"); flat: true; enabled: !backend.busy; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            GButton {
                id: addKeyButton
                objectName: "addKeyConfirm"
                text: qsTr("Add")
                highlighted: true
                enabled: !backend.busy && keyName.text.trim() !== ""
                onClicked: { addKeyDialog.failure = ""; backend.addSecurityKey(keyName.text.trim(), keyPinField.text) }
            }
        }
    }

    ThemedDialog {
        id: removeKeyDialog
        objectName: "removeKeyDialog"
        property var target: ({})
        property string failure: ""
        readonly property var others: (backend.securityKeys.keys || []).filter(k => k.method_id !== target.method_id)
        function openFor(key) { target = key; failure = ""; removePassword.text = ""; open() }
        title: qsTr("Remove %1?").arg(target.name || "")
        ColumnLayout {
            width: removeKeyDialog.availableWidth
            Label {
                text: qsTr("Your account key is replaced, so this key stops unlocking the vault on every device, even with old copies of your data. Type your master password to confirm.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                opacity: 0.85
            }
            GTextField {
                id: removePassword
                objectName: "removeKeyPassword"
                placeholderText: qsTr("Master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            Label {
                visible: removeKeyDialog.others.length > 0
                text: qsTr("Your other keys get the new account key too: type each PIN and touch each key when it blinks. Uncheck a key to remove it as well.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                font.pixelSize: Style.size.small
                opacity: 0.8
            }
            Repeater {
                id: otherKeys
                model: removeKeyDialog.others
                RowLayout {
                    property alias keep: keepBox.checked
                    property alias pin: otherPin.text
                    property string methodId: modelData.method_id
                    Layout.fillWidth: true
                    GCheckBox { id: keepBox; checked: true; text: modelData.name }
                    GTextField {
                        id: otherPin
                        enabled: keepBox.checked
                        placeholderText: qsTr("PIN")
                        echoMode: TextInput.Password
                        Layout.fillWidth: true
                    }
                }
            }
            Label {
                visible: removeKeyDialog.failure !== ""
                text: removeKeyDialog.failure
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                color: Style.danger
            }
        }
        footer: GDialogButtonBox {
            background: null
            GBusyIndicator { running: backend.busy; visible: running; implicitWidth: 32; implicitHeight: 32 }
            GButton { text: qsTr("Cancel"); flat: true; enabled: !backend.busy; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            GButton {
                objectName: "removeKeyConfirm"
                text: qsTr("Remove")
                highlighted: true
                enabled: !backend.busy && removePassword.text !== ""
                onClicked: {
                    const keep = []
                    for (let i = 0; i < otherKeys.count; i++) {
                        const row = otherKeys.itemAt(i)
                        if (row.keep) keep.push({ method_id: row.methodId, pin: row.pin })
                    }
                    removeKeyDialog.failure = ""
                    backend.removeSecurityKey(removeKeyDialog.target.method_id, removePassword.text, keep)
                }
            }
        }
    }

    Connections {
        target: backend
        function onSecurityKeyAdded(name) { addKeyDialog.close(); toast.show(qsTr("%1 now unlocks your vault.").arg(name)) }
        function onSecurityKeyRemoved() { removeKeyDialog.close(); removePassword.text = ""; toast.show(qsTr("Security key removed.")) }
        function onSecurityKeyFailed(message) {
            if (addKeyDialog.opened) addKeyDialog.failure = message
            else if (removeKeyDialog.opened) removeKeyDialog.failure = message
            else toast.show(message, true)
        }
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

    component SectionTitle: Text {
        Layout.topMargin: 24
        Layout.bottomMargin: 2
        font.pixelSize: Style.size.caption
        font.weight: Font.Medium
        font.letterSpacing: Style.captionSpacing
        font.capitalization: Font.AllUppercase
        color: Style.faint
    }

    // Uma configuração: título, explicação e o controle, num painel.
    component SettingRow: Rectangle {
        id: settingRow
        property string title
        property string detail
        property alias control: holder.data
        Layout.fillWidth: true
        implicitHeight: settingLine.implicitHeight + 24
        radius: Style.radius.row
        color: Style.glass ? Style.veil(0.04) : Style.raised
        border.width: 1
        border.color: Style.line
        RowLayout {
            id: settingLine
            anchors.fill: parent
            anchors.leftMargin: 16
            anchors.rightMargin: 16
            anchors.topMargin: 12
            anchors.bottomMargin: 12
            spacing: 16
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                Text { text: settingRow.title; font.pixelSize: Style.size.row; font.weight: Font.Medium; color: Style.text; wrapMode: Text.Wrap; Layout.fillWidth: true }
                Text { text: settingRow.detail; visible: settingRow.detail !== ""; font.pixelSize: Style.size.small; color: Style.muted; wrapMode: Text.Wrap; Layout.fillWidth: true }
            }
            Item { id: holder; implicitWidth: childrenRect.width; implicitHeight: childrenRect.height }
        }
    }

    component StatusRow: RowLayout {
        property bool ok
        property string text
        Layout.fillWidth: true
        spacing: 8
        StatusDot { color: parent.ok ? Style.ok : Style.warn; Layout.alignment: Qt.AlignVCenter }
        Text { text: parent.text; font.pixelSize: Style.size.body; color: parent.ok ? Style.muted : Style.text; wrapMode: Text.Wrap; Layout.fillWidth: true }
    }
}
