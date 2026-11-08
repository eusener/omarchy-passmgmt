import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Importar de outros gerenciadores, exportar e cuidar dos backups. Os
// arquivos são escolhidos pelo seletor do sistema (portal). Nada é gravado
// antes da confirmação na prévia, e o arquivo importado nunca é alterado.
Flickable {
    id: root
    objectName: "dataPage"
    contentHeight: column.implicitHeight + 64
    clip: true
    Material.roundedScale: theme.radius

    readonly property var b: backend.backups
    readonly property var writableVaults: backend.vaults.filter(v => v.permission !== "read")
    property string message: ""
    property bool messageIsError: false

    Component.onCompleted: { backend.loadBackups(); backend.loadSettings() }

    function kindText(kind) {
        return ({ login: qsTr("Logins"), secure_note: qsTr("Secure notes"), card: qsTr("Cards"), identity: qsTr("Identities"),
                  document: qsTr("Documents"), ssh_key: qsTr("SSH keys"), wifi_network: qsTr("Wi-Fi networks"),
                  passkey: qsTr("Passkeys") })[kind] || kind
    }
    function when(ms) { return ms ? new Date(ms).toLocaleString(Qt.locale(), Locale.ShortFormat) : qsTr("never") }
    function show(text, error) { root.message = text; root.messageIsError = error === true }

    Connections {
        target: backend
        function onImportPreviewed(path, preview) { importDialog.load(path, preview) }
        function onImportFailed(message) {
            if (importDialog.opened) importDialog.error = message
            else root.show(message, true)
        }
        function onImportDone(result) { importDialog.finish(result) }
        function onExportDone(format, result) {
            exportDialog.close()
            root.show(format === "json"
                ? qsTr("Exported %n item(s) as plain JSON to %1. Delete it when you are done.", "", result.items).arg(result.path)
                : qsTr("Exported %n item(s) to the encrypted backup %1.", "", result.items).arg(result.path), false)
        }
        function onExportFailed(message) { exportDialog.error = message }
        function onBackupsVerified(results) {
            const bad = results.filter(r => !r.ok)
            root.show(bad.length ? qsTr("The backup could not be verified: %1").arg(bad.map(r => r.error).join("; "))
                                 : qsTr("The latest backup is intact: %n item(s) decrypted and checked.", "", results.reduce((n, r) => n + (r.items || 0), 0)),
                      bad.length > 0)
        }
        function onRestoreInspected(path, kind) { restoreDialog.ask(path, kind.kind === "kit") }
        function onRestoreFailed(message) {
            if (restoreDialog.opened) restoreDialog.error = message
            else root.show(message, true)
        }
        function onRestoreDone(result) {
            restoreDialog.close()
            root.show(qsTr("Restored %n item(s) with their history and attachments.", "", result.items), false)
        }
    }

    component Card: Rectangle {
        default property alias content: inner.data
        Layout.fillWidth: true
        implicitHeight: inner.implicitHeight + 32
        radius: Math.min(8, theme.radius)
        color: "#18181c"
        ColumnLayout {
            id: inner
            anchors.fill: parent
            anchors.margins: 16
            spacing: 8
        }
    }

    ColumnLayout {
        id: column
        x: 32
        y: 24
        width: Math.min(root.width - 64, 760)
        spacing: 12

        Label { text: qsTr("Import & backup"); font.pixelSize: 24 }

        Rectangle {
            objectName: "dataMessage"
            visible: root.message !== ""
            Layout.fillWidth: true
            implicitHeight: messageLabel.implicitHeight + 20
            radius: Math.min(8, theme.radius)
            color: root.messageIsError ? "#3a1a1a" : "#1a2a1e"
            border.color: root.messageIsError ? "#e05555" : "#3f8f55"
            Label { id: messageLabel; anchors.fill: parent; anchors.margins: 10; text: root.message; wrapMode: Text.Wrap }
        }

        Card {
            Label { text: qsTr("Import"); font.bold: true; font.pixelSize: 16 }
            Label {
                text: qsTr("Bring your items from 1Password (.1pux), Apple Passwords (CSV), Bitwarden (unencrypted JSON) or any CSV. You see a preview before anything is saved.")
                wrapMode: Text.Wrap; opacity: 0.8; Layout.fillWidth: true
            }
            Button { objectName: "importButton"; text: qsTr("Import…"); highlighted: true; onClicked: backend.pickImportFile() }
        }

        Card {
            Label { text: qsTr("Export"); font.bold: true; font.pixelSize: 16 }
            Label {
                text: qsTr("An encrypted backup you can restore in omapasswd, or a plain JSON file to take your data anywhere.")
                wrapMode: Text.Wrap; opacity: 0.8; Layout.fillWidth: true
            }
            Button { objectName: "exportButton"; text: qsTr("Export…"); onClicked: exportDialog.openFresh() }
        }

        Card {
            objectName: "backupsCard"
            Label { text: qsTr("Automatic backups"); font.bold: true; font.pixelSize: 16 }
            Label {
                text: qsTr("Every week, an encrypted copy of each account is saved on this computer, keeping the last %1. It opens with your master password and Secret Key alone, even without the server.").arg(root.b.keep || 8)
                wrapMode: Text.Wrap; opacity: 0.8; Layout.fillWidth: true
            }
            RowLayout {
                Layout.fillWidth: true
                Label { text: qsTr("Weekly backups"); Layout.fillWidth: true }
                Switch {
                    objectName: "backupsSwitch"
                    checked: backend.settings.backups !== false
                    onToggled: { const s = Object.assign({}, backend.settings); s.backups = checked; backend.saveSettings(s) }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Label {
                    objectName: "backupDir"
                    text: qsTr("Folder: %1").arg(root.b.dir || "")
                    elide: Text.ElideMiddle
                    opacity: 0.7
                    Layout.fillWidth: true
                }
                Button { objectName: "backupFolder"; flat: true; text: qsTr("Change folder…"); onClicked: backend.chooseBackupFolder() }
            }
            Repeater {
                model: root.b.accounts || []
                delegate: Label {
                    required property var modelData
                    text: qsTr("%1: last backup %2 · %n copy(ies) · last verified %3", "", modelData.copies)
                          .arg(modelData.email).arg(root.when(modelData.last_backup)).arg(root.when(modelData.last_verified))
                    wrapMode: Text.Wrap
                    font.pixelSize: 13
                    Layout.fillWidth: true
                }
            }
            Rectangle {
                objectName: "verifyReminder"
                visible: root.b.verify_reminder === true
                Layout.fillWidth: true
                implicitHeight: reminderLabel.implicitHeight + 16
                radius: Math.min(8, theme.radius)
                color: "#33290f"
                border.color: "#d9a441"
                Label {
                    id: reminderLabel
                    anchors.fill: parent
                    anchors.margins: 8
                    text: qsTr("No backup has been tested in 90 days. Verify the latest one to be sure it can be restored.")
                    wrapMode: Text.Wrap
                }
            }
            Flow {
                Layout.fillWidth: true
                spacing: 8
                Button { objectName: "backupNow"; text: qsTr("Back up now"); enabled: !backend.busy; onClicked: backend.runBackup() }
                Button { objectName: "verifyBackup"; text: qsTr("Verify backup"); enabled: !backend.busy; onClicked: backend.verifyBackups() }
                Button { objectName: "restoreButton"; flat: true; text: qsTr("Restore from a file…"); onClicked: backend.pickRestoreFile() }
            }
        }
    }

    // ---- Importação: mapeamento (CSV genérico), prévia e resumo ----
    ThemedDialog {
        id: importDialog
        objectName: "importDialog"
        width: Math.min(parent ? parent.width - 48 : 600, 600)
        property string path: ""
        property var preview: ({})
        property var mapping: []
        property var outcome: null
        property string error: ""
        readonly property string step: outcome ? "done" : preview.needs_mapping ? "mapping" : "preview"
        readonly property var roles: [
            { role: "title", text: qsTr("Title") }, { role: "url", text: qsTr("Website") },
            { role: "username", text: qsTr("Username") }, { role: "password", text: qsTr("Password") },
            { role: "notes", text: qsTr("Notes") }, { role: "totp", text: qsTr("2FA code") },
            { role: "tags", text: qsTr("Tags") }, { role: "field", text: qsTr("Custom field") },
            { role: "ignore", text: qsTr("Ignore") }]
        title: step === "mapping" ? qsTr("Match the columns")
             : step === "done" ? qsTr("Import finished")
             : qsTr("Import %1").arg(preview.file_name || "")
        closePolicy: Popup.CloseOnEscape

        function load(p, pv) {
            path = p; preview = pv; outcome = null; error = ""
            if (pv.needs_mapping) mapping = pv.suggested.map(c => c.role)
            if (!opened) open()
        }
        function mappingValue() {
            return mapping.map((r, i) => r === "field" ? { role: "field", label: preview.headers[i] } : { role: r })
        }
        function finish(r) { outcome = r; error = "" }
        onRejected: if (step !== "done" && preview.id) backend.cancelImport(preview.id)

        ColumnLayout {
            anchors.fill: parent
            spacing: 10

            // Mapeamento.
            Label {
                visible: importDialog.step === "mapping"
                text: qsTr("This CSV has %n row(s). Choose what each column holds; passwords are hidden in the sample.", "", importDialog.preview.rows || 0)
                wrapMode: Text.Wrap; Layout.fillWidth: true; opacity: 0.8
            }
            Repeater {
                model: importDialog.step === "mapping" ? importDialog.preview.headers : []
                delegate: RowLayout {
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        Label { text: modelData; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                        Label {
                            text: ((importDialog.preview.sample || [])[0] || [])[index] || ""
                            opacity: 0.6; font.pixelSize: 12; elide: Text.ElideRight; Layout.fillWidth: true
                        }
                    }
                    ComboBox {
                        objectName: "mapColumn_" + index
                        Layout.preferredWidth: 240
                        model: importDialog.roles
                        textRole: "text"
                        currentIndex: Math.max(0, importDialog.roles.findIndex(r => r.role === importDialog.mapping[index]))
                        onActivated: i => {
                            const m = importDialog.mapping.slice()
                            m[index] = importDialog.roles[i].role
                            importDialog.mapping = m
                        }
                    }
                }
            }

            // Prévia.
            ColumnLayout {
                visible: importDialog.step === "preview"
                Layout.fillWidth: true
                spacing: 6
                Label {
                    objectName: "importTotal"
                    text: qsTr("%n item(s) will be imported:", "", (importDialog.preview.counts || {}).total || 0)
                    font.bold: true
                }
                Repeater {
                    model: Object.keys((importDialog.preview.counts || {}).by_kind || {})
                    delegate: Label {
                        required property var modelData
                        text: "• " + root.kindText(modelData) + ": " + importDialog.preview.counts.by_kind[modelData]
                    }
                }
                Label {
                    visible: ((importDialog.preview.counts || {}).attachments || 0) > 0
                    text: qsTr("%n attachment(s)", "", (importDialog.preview.counts || {}).attachments || 0)
                    opacity: 0.8
                }
                Label {
                    objectName: "importConverted"
                    visible: (importDialog.preview.converted || []).length > 0
                    text: qsTr("Imported as Secure note, with all fields kept: %1").arg((importDialog.preview.converted || []).map(c => c.title + " (" + c.from + ")").join(", "))
                    wrapMode: Text.Wrap; Layout.fillWidth: true; color: "#d9a441"
                }
                RowLayout {
                    Layout.fillWidth: true
                    Label { text: qsTr("Save to") }
                    ComboBox {
                        id: importVault
                        objectName: "importVault"
                        Layout.fillWidth: true
                        model: root.writableVaults
                        textRole: "name"
                        currentIndex: Math.max(0, root.writableVaults.findIndex(v => v.vault_id === importDialog.preview.vault))
                        onActivated: i => {
                            if (importDialog.preview.id) backend.cancelImport(importDialog.preview.id)
                            backend.previewImport(importDialog.path, importDialog.preview.format === "csv" ? importDialog.mappingValue() : null,
                                                  root.writableVaults[i].vault_id)
                        }
                    }
                }
                ColumnLayout {
                    objectName: "importDuplicates"
                    visible: (importDialog.preview.duplicates || []).length > 0
                    spacing: 0
                    Label {
                        text: qsTr("%n item(s) already exist in this vault (same title, website and username):", "", (importDialog.preview.duplicates || []).length)
                        wrapMode: Text.Wrap; Layout.fillWidth: true
                    }
                    RadioButton { id: dupSkip; objectName: "dupSkip"; text: qsTr("Skip them"); checked: true }
                    RadioButton { id: dupMerge; objectName: "dupMerge"; text: qsTr("Merge into the existing items") }
                    RadioButton { id: dupImport; objectName: "dupImport"; text: qsTr("Import them anyway") }
                }
            }

            // Resumo.
            ColumnLayout {
                visible: importDialog.step === "done"
                Layout.fillWidth: true
                Label {
                    objectName: "importSummary"
                    text: importDialog.outcome ? qsTr("%1 created, %2 merged, %3 skipped.").arg(importDialog.outcome.created).arg(importDialog.outcome.merged).arg(importDialog.outcome.skipped) : ""
                    font.bold: true
                }
                Label {
                    objectName: "importDeleteReminder"
                    text: importDialog.outcome ? qsTr("The exported file %1 holds your passwords in plain text. Delete it, and empty the trash, once you have checked the import. omapasswd did not change or delete it.").arg(importDialog.outcome.path) : ""
                    wrapMode: Text.Wrap; Layout.fillWidth: true; color: "#d9a441"
                }
            }

            Label { visible: importDialog.error !== ""; text: importDialog.error; color: "#e05555"; wrapMode: Text.Wrap; Layout.fillWidth: true }
        }

        footer: DialogButtonBox {
            background: null
            Button {
                visible: importDialog.step !== "done"
                text: qsTr("Cancel"); flat: true
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                objectName: "importNext"
                text: importDialog.step === "mapping" ? qsTr("Continue") : importDialog.step === "done" ? qsTr("Close") : qsTr("Import")
                highlighted: true
                enabled: !backend.busy
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: {
                    if (importDialog.step === "mapping") {
                        backend.previewImport(importDialog.path, importDialog.mappingValue(), importDialog.preview.vault || "")
                    } else if (importDialog.step === "preview") {
                        backend.commitImport(importDialog.preview.id, importDialog.preview.vault,
                                             dupMerge.checked ? "merge" : dupImport.checked ? "import" : "skip")
                    } else {
                        importDialog.close()
                    }
                }
            }
        }
    }

    // ---- Exportação ----
    ThemedDialog {
        id: exportDialog
        objectName: "exportDialog"
        width: Math.min(parent ? parent.width - 48 : 560, 560)
        title: qsTr("Export")
        property string error: ""
        readonly property bool json: plainFormat.checked
        readonly property bool ready: json ? masterField.text !== ""
                                           : backupPassword.text.length >= 8 && backupPassword.text === backupConfirm.text
        function openFresh() {
            error = ""; backupPassword.text = ""; backupConfirm.text = ""; masterField.text = ""
            encryptedFormat.checked = true; scope.currentIndex = 0
            open()
        }
        ColumnLayout {
            anchors.fill: parent
            spacing: 8
            ComboBox {
                id: scope
                objectName: "exportScope"
                Layout.fillWidth: true
                model: [{ name: qsTr("The whole account"), vault_id: "" }].concat(backend.vaults)
                textRole: "name"
            }
            RadioButton { id: encryptedFormat; objectName: "exportEncrypted"; text: qsTr("Encrypted backup (.opwbackup)"); checked: true }
            RadioButton { id: plainFormat; objectName: "exportPlain"; text: qsTr("Plain JSON") }
            TextField {
                id: backupPassword
                objectName: "exportPassword"
                visible: !exportDialog.json
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Password for this backup (8+ characters)")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            TextField {
                id: backupConfirm
                objectName: "exportConfirm"
                visible: !exportDialog.json
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Repeat the password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            Label {
                visible: !exportDialog.json
                text: qsTr("Without this password the backup cannot be opened. Keep it somewhere safe.")
                wrapMode: Text.Wrap; Layout.fillWidth: true; opacity: 0.7
            }
            Label {
                objectName: "exportPlainWarning"
                visible: exportDialog.json
                text: qsTr("The JSON file holds every password, code and note in plain text. Anyone who gets the file can read it. Delete it as soon as you are done.")
                wrapMode: Text.Wrap; Layout.fillWidth: true; color: "#e05555"
            }
            TextField {
                id: masterField
                objectName: "exportMaster"
                visible: exportDialog.json
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            Label { visible: exportDialog.error !== ""; text: exportDialog.error; color: "#e05555"; wrapMode: Text.Wrap; Layout.fillWidth: true }
        }
        footer: DialogButtonBox {
            background: null
            Button { text: qsTr("Cancel"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            Button {
                objectName: "exportGo"
                text: qsTr("Choose where to save…")
                highlighted: true
                enabled: exportDialog.ready && !backend.busy
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: {
                    exportDialog.error = ""
                    backend.exportData(exportDialog.json ? "json" : "backup", scope.model[scope.currentIndex].vault_id,
                                       exportDialog.json ? masterField.text : backupPassword.text)
                }
            }
        }
    }

    // ---- Restauração ----
    ThemedDialog {
        id: restoreDialog
        objectName: "restoreDialog"
        width: Math.min(parent ? parent.width - 48 : 520, 520)
        title: qsTr("Restore backup")
        property string path: ""
        property bool kit: false
        property string error: ""
        function ask(p, isKit) {
            path = p; kit = isKit; error = ""
            restorePassword.text = ""; restoreMaster.text = ""; restoreSecret.text = ""
            open()
        }
        ColumnLayout {
            anchors.fill: parent
            spacing: 8
            Label {
                text: restoreDialog.kit
                    ? qsTr("This is an automatic backup. Enter the master password and the Secret Key from the Emergency Kit of the account it came from. Its items are added to this account.")
                    : qsTr("Enter the password chosen when this backup was exported. Its items are added to this account.")
                wrapMode: Text.Wrap; Layout.fillWidth: true
            }
            TextField {
                id: restorePassword
                objectName: "restorePassword"
                visible: !restoreDialog.kit
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Backup password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            TextField {
                id: restoreMaster
                objectName: "restoreMaster"
                visible: restoreDialog.kit
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            TextField {
                id: restoreSecret
                objectName: "restoreSecret"
                visible: restoreDialog.kit
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Secret Key (OP1-…)")
                font.family: "monospace"
                Layout.fillWidth: true
            }
            Label { visible: restoreDialog.error !== ""; text: restoreDialog.error; color: "#e05555"; wrapMode: Text.Wrap; Layout.fillWidth: true }
        }
        footer: DialogButtonBox {
            background: null
            Button { text: qsTr("Cancel"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            Button {
                objectName: "restoreGo"
                text: qsTr("Restore")
                highlighted: true
                enabled: !backend.busy && (restoreDialog.kit ? restoreMaster.text !== "" && restoreSecret.text !== "" : restorePassword.text !== "")
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: {
                    restoreDialog.error = ""
                    backend.restoreBackup(restoreDialog.path, restorePassword.text, restoreMaster.text, restoreSecret.text.trim())
                }
            }
        }
    }
}
