import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Detalhe do item, com edição no próprio painel e campos conforme o tipo.
// Ctrl+Z / Ctrl+Shift+Z desfazem e refazem as alterações da edição atual. Na
// leitura, os valores são texto selecionável: com uma seleção, Ctrl+C copia o
// trecho selecionado, e não a senha.
Rectangle {
    id: root
    color: "transparent"
    property bool editing: false
    property bool trashMode: false
    property var draft: ({})
    property var undoStack: []
    property var redoStack: []
    readonly property var current: backend.selected.item || ({})
    readonly property var shown: editing ? draft : current
    readonly property var data_: shown.data || ({})
    readonly property bool dirty: editing && JSON.stringify(draft) !== JSON.stringify(current)
    // Erro do segredo 2FA digitado ou colado; impede salvar.
    property string totpError: ""
    // Membro somente leitura do cofre do item: nada de edição.
    readonly property bool readOnly: backend.vaultById(backend.selected.vault_id || "").permission === "read"

    // Campos de cada tipo. `copy` é o nome do campo para o daemon copiar;
    // `secret` esconde o valor até revelar; `kind` muda o controle de edição.
    readonly property var specs: ({
        login: [
            { key: "username", label: qsTr("Username"), copy: "username" },
            { key: "password", label: qsTr("Password"), copy: "password", secret: true, generate: true },
            { key: "url", label: qsTr("Website") },
            { key: "totp", label: qsTr("2FA secret (otpauth:// or base32)"), secret: true, editOnly: true, mono: true }
        ],
        card: [
            { key: "holder", label: qsTr("Cardholder") },
            { key: "number", label: qsTr("Number"), copy: "number", secret: true, mono: true },
            { key: "expiry", label: qsTr("Expiry (MM/YY)") },
            { key: "cvv", label: qsTr("Security code"), copy: "cvv", secret: true, mono: true },
            { key: "pin", label: qsTr("PIN"), secret: true, mono: true },
            { key: "brand", label: qsTr("Brand") }
        ],
        identity: [
            { key: "full_name", label: qsTr("Full name") },
            { key: "email", label: qsTr("Email") },
            { key: "phone", label: qsTr("Phone") },
            { key: "birth_date", label: qsTr("Date of birth") },
            { key: "document_number", label: qsTr("Document number"), mono: true },
            { key: "address_line1", label: qsTr("Address") },
            { key: "address_line2", label: qsTr("Address line 2") },
            { key: "city", label: qsTr("City") },
            { key: "state", label: qsTr("State") },
            { key: "postal_code", label: qsTr("Postal code") },
            { key: "country", label: qsTr("Country") }
        ],
        wifi_network: [
            { key: "ssid", label: qsTr("Network name") },
            { key: "password", label: qsTr("Password"), copy: "password", secret: true, generate: true },
            { key: "security", label: qsTr("Security"), kind: "choice",
              choices: [["open", qsTr("Open")], ["wpa_psk", "WPA2"], ["sae", "WPA3"]] },
            { key: "hidden", label: qsTr("Hidden network"), kind: "bool" }
        ],
        ssh_key: [
            { key: "public_key", label: qsTr("Public key"), mono: true, readOnly: true, copy: "public_key" },
            { key: "fingerprint", label: qsTr("Fingerprint"), mono: true, readOnly: true, copy: "fingerprint" },
            { key: "use_in_agent", label: qsTr("Use in the SSH agent"), kind: "bool" },
            { key: "allow_forwarding", label: qsTr("Allow agent forwarding"), kind: "bool" }
        ],
        passkey: [
            { key: "rp_id", label: qsTr("Website"), readOnly: true },
            { key: "user_name", label: qsTr("Username"), readOnly: true }
        ],
        secure_note: [],
        document: []
    })
    readonly property var kindNames: ({
        login: qsTr("Login"), card: qsTr("Card"), identity: qsTr("Identity"), wifi_network: qsTr("Wi-Fi network"),
        ssh_key: qsTr("SSH key"), passkey: qsTr("Passkey"), secure_note: qsTr("Secure note"), document: qsTr("Document")
    })

    function valueOf(spec) {
        const d = data_
        if (spec.key === "url") return d.urls && d.urls.length ? d.urls[0].url : ""
        const v = d[spec.key]
        return v === undefined || v === null ? (spec.kind === "bool" ? false : "") : v
    }
    function setValue(spec, v) {
        if (spec.key === "url") change(["data", "urls"], v ? [{ url: v, exact_host: false, allow_http: false }] : [])
        else if (spec.key === "totp") { change(["data", "totp"], v === "" ? null : v); backend.checkTotp(v) }
        else change(["data", spec.key], v)
    }

    // Os códigos de recuperação colados do site: um por linha (ou separados por
    // vírgula), sem repetidos, mantendo marcados os que já foram usados.
    function parseRecoveryCodes(text, previous) {
        const out = []
        for (const raw of text.split(/[\n\r,;]/)) {
            const code = raw.trim().split(/\s+/).join(" ")
            if (code === "" || out.some(c => c.code === code)) continue
            out.push({ code: code, used: (previous || []).some(p => p.code === code && p.used) })
        }
        return out
    }

    function fileSize(bytes) {
        if (bytes >= 1024 * 1024) return qsTr("%1 MB").arg((bytes / 1048576).toLocaleString(Qt.locale(), 'f', 1))
        if (bytes >= 1024) return qsTr("%1 KB").arg(Math.round(bytes / 1024).toLocaleString(Qt.locale(), 'f', 0))
        return qsTr("%1 bytes").arg(bytes)
    }

    function startNew(kind) {
        trashMode = false
        totpError = ""
        draft = backend.newItem(kind)
        undoStack = []; redoStack = []
        editing = true
    }
    function startEdit() {
        if (!current.id) return
        backend.reveal()
        draft = JSON.parse(JSON.stringify(current))
        undoStack = []; redoStack = []
        totpError = ""
        editing = true
    }
    function change(path, value) {
        undoStack = undoStack.concat([JSON.stringify(draft)])
        redoStack = []
        const d = JSON.parse(JSON.stringify(draft))
        let o = d
        for (let i = 0; i < path.length - 1; i++) o = o[path[i]]
        o[path[path.length - 1]] = value
        draft = d
    }
    function undo() {
        if (!undoStack.length) return
        redoStack = redoStack.concat([JSON.stringify(draft)])
        draft = JSON.parse(undoStack[undoStack.length - 1])
        undoStack = undoStack.slice(0, -1)
    }
    function redo() {
        if (!redoStack.length) return
        undoStack = undoStack.concat([JSON.stringify(draft)])
        draft = JSON.parse(redoStack[redoStack.length - 1])
        redoStack = redoStack.slice(0, -1)
    }
    // Salvar um login com senha nova passa antes pela checagem de vazamentos
    // (só o prefixo do hash sai da máquina). Se a senha aparece num vazamento,
    // o usuário decide antes de concluir.
    property bool awaitingBreachCheck: false
    function save() {
        if (!draft.title) { toast.show(qsTr("Give the item a title."), true); return }
        if (totpError !== "") { toast.show(qsTr("Fix the 2FA secret before saving."), true); return }
        const d = draft.data || {}
        const before = draft.id && draft.id === current.id ? (current.data || {}).password : undefined
        if (d.type === "login" && (d.password || "") !== "" && d.password !== before) {
            awaitingBreachCheck = true
            backend.checkBreach(d.password)
            return
        }
        finishSave()
    }
    function finishSave() {
        backend.saveItem(draft)
        editing = false
    }
    function cancel() { dirty ? discardDialog.open() : editing = false }
    function showTrash() { trashMode = true; editing = false }
    function requestQuit() { dirty ? quitDialog.open() : Qt.quit() }

    Shortcut { sequences: [StandardKey.Undo]; context: Qt.ApplicationShortcut; enabled: root.editing; onActivated: root.undo() }
    Shortcut { sequences: [StandardKey.Redo, "Ctrl+Shift+Z"]; context: Qt.ApplicationShortcut; enabled: root.editing; onActivated: root.redo() }
    Shortcut { sequence: "Ctrl+S"; context: Qt.ApplicationShortcut; enabled: root.editing; onActivated: root.save() }
    Shortcut { sequence: "Ctrl+E"; context: Qt.ApplicationShortcut; enabled: !root.editing && !root.readOnly && root.current.id !== undefined; onActivated: root.startEdit() }
    // Com um diálogo aberto, o Esc é dele (fecha o diálogo, não a edição).
    Shortcut { sequence: "Esc"; context: Qt.ApplicationShortcut; enabled: root.editing && !breachDialog.opened && !generator.opened; onActivated: root.cancel() }

    Connections {
        target: backend
        function onTotpChecked(text, error) {
            if (root.editing && (root.draft.data || {}).totp === text) root.totpError = error
            else if (text === "") root.totpError = ""
        }
        function onTotpScanned(text, issuer, account) {
            if (!root.editing) return
            root.change(["data", "totp"], text)
            root.totpError = ""
            if (!root.draft.title && issuer) root.change(["title"], issuer)
            if (!(root.draft.data || {}).username && account) root.change(["data", "username"], account)
            toast.show(qsTr("2FA added from the QR code."))
        }
        function onAttachmentDone(action, detail) {
            if (action === "added") toast.show(qsTr("%1 attached. It is encrypted and goes to your other devices on the next sync.").arg(detail))
            else if (action === "saved") toast.show(qsTr("Saved to %1").arg(detail))
            else toast.show(qsTr("Attachment removed."))
        }
        function onBreachChecked(count) {
            if (!root.awaitingBreachCheck) return
            root.awaitingBreachCheck = false
            if (count > 0) {
                breachDialog.count = count
                breachDialog.open()
            } else {
                root.finishSave()
            }
        }
        function onSelectedChanged() {
            root.trashMode = false
            if (root.editing && backend.revealed && root.draft.id === root.current.id)
                root.draft = JSON.parse(JSON.stringify(root.current))
        }
    }

    Label {
        anchors.centerIn: parent
        visible: !root.editing && !root.trashMode && root.current.id === undefined
        text: qsTr("Select an item")
        opacity: 0.4
    }

    // Lixeira.
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 24
        visible: root.trashMode
        Label { text: qsTr("Trash"); font.pixelSize: 22 }
        Label { text: qsTr("Items stay here for 30 days."); opacity: 0.6 }
        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: backend.trash
            delegate: RowLayout {
                width: ListView.view.width
                Label { text: modelData.title; Layout.fillWidth: true }
                Button { text: qsTr("Restore"); flat: true; onClicked: backend.restoreFromTrash(modelData.vault_id, modelData.id) }
            }
            Label { anchors.centerIn: parent; visible: parent.count === 0; text: qsTr("The trash is empty."); opacity: 0.5 }
        }
    }

    Flickable {
        anchors.fill: parent
        anchors.margins: 24
        visible: !root.trashMode && (root.editing || root.current.id !== undefined)
        contentHeight: body.implicitHeight
        clip: true

        ColumnLayout {
            id: body
            width: parent.width
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                ToolButton {
                    text: root.shown.favorite ? "★" : "☆"
                    font.pixelSize: 20
                    Material.foreground: root.shown.favorite ? theme.accent : "white"
                    // Fora da edição só mostra; desabilitado, o Material o deixaria cinza.
                    hoverEnabled: root.editing
                    onClicked: if (root.editing) root.change(["favorite"], !root.draft.favorite)
                    ToolTip.visible: hovered && root.editing
                    ToolTip.text: qsTr("Favorite")
                }
                TextField {
                    objectName: "titleField"
                    visible: root.editing
                    text: root.draft.title || ""
                    placeholderText: qsTr("Title")
                    font.pixelSize: 20
                    Layout.fillWidth: true
                    // Espaço para o rótulo flutuante, que o recorte do Flickable cortaria.
                    Layout.topMargin: 8
                    onTextEdited: root.change(["title"], text)
                    Component.onCompleted: if (root.editing && !root.draft.id) forceActiveFocus()
                }
                ColumnLayout {
                    visible: !root.editing
                    Layout.fillWidth: true
                    spacing: 0
                    Label { text: root.current.title || ""; font.pixelSize: 24; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                    Label {
                        readonly property var vault: backend.vaultById(backend.selected.vault_id || "")
                        text: (root.kindNames[root.data_.type] || "")
                            + (vault.shared === true ? "  · " + qsTr("shared vault %1").arg(vault.name) : "")
                            + (root.readOnly ? "  · " + qsTr("read only") : "")
                            + (backend.selected.pending ? "  · " + qsTr("waiting to sync") : "")
                        opacity: 0.6
                        font.pixelSize: 12
                    }
                }
                Button {
                    objectName: "editButton"
                    visible: !root.editing
                    enabled: !root.readOnly
                    text: qsTr("Edit")
                    onClicked: root.startEdit()
                    ToolTip.visible: editHover.hovered && root.readOnly
                    ToolTip.text: qsTr("You can only read this vault")
                    // Desabilitado, o botão não recebe hover; o HoverHandler recebe.
                    HoverHandler { id: editHover }
                }
                Button { visible: root.editing; text: qsTr("Cancel"); flat: true; onClicked: root.cancel() }
                Button { visible: root.editing; text: qsTr("Save"); highlighted: true; onClicked: root.save() }
            }

            Label {
                visible: root.current.conflict_resolved === true && !root.editing
                text: qsTr("This item had a sync conflict. The other version is in the history.")
                color: "#d9a441"
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }

            Repeater {
                model: root.specs[root.data_.type] || []
                FieldRow {
                    required property var modelData
                    spec: modelData
                    visible: root.editing ? !modelData.readOnly || modelData.kind === "bool" : !modelData.editOnly
                }
            }

            // Cadastro do 2FA: ler o QR que o site mostra, da tela ou de uma imagem.
            RowLayout {
                visible: root.editing && root.data_.type === "login"
                Layout.topMargin: -8
                Button {
                    objectName: "scanTotpScreen"
                    text: qsTr("Read QR from screen")
                    flat: true
                    enabled: !backend.busy
                    onClicked: backend.scanTotp("screen")
                }
                Button {
                    objectName: "scanTotpFile"
                    text: qsTr("Open QR image…")
                    flat: true
                    enabled: !backend.busy
                    onClicked: backend.scanTotp("file")
                }
            }
            Label {
                objectName: "totpError"
                visible: root.editing && root.totpError !== ""
                text: root.totpError
                color: "#e05555"
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                Layout.topMargin: -10
            }

            // Código 2FA atual (o segredo só aparece na edição), com o tempo
            // que resta num anel que esvazia até o próximo código.
            FieldRow {
                visible: !root.editing && backend.totpCode !== ""
                spec: ({ key: "_totp", label: qsTr("2FA code"), copy: "totp", mono: true })
                display: backend.totpCode.length > 6
                    ? backend.totpCode.slice(0, 4) + " " + backend.totpCode.slice(4)
                    : backend.totpCode.slice(0, 3) + " " + backend.totpCode.slice(3)
                countdown: true
            }

            // Códigos de recuperação do 2FA.
            ColumnLayout {
                id: recovery
                readonly property var codes: root.data_.recovery_codes || []
                readonly property int unused: codes.filter(c => !c.used).length
                visible: root.data_.type === "login" && (root.editing || codes.length > 0)
                Layout.fillWidth: true
                spacing: 2
                Label {
                    objectName: "recoveryCount"
                    text: root.editing || recovery.codes.length === 0
                        ? qsTr("Recovery codes (one per line)")
                        : qsTr("Recovery codes · %n of %1 left", "", recovery.unused).arg(recovery.codes.length)
                    opacity: 0.6
                    font.pixelSize: 12
                }
                TextArea {
                    id: recoveryEdit
                    objectName: "recoveryEdit"
                    visible: root.editing
                    // Sem ligação: o texto digitado fica como está (com a linha
                    // em branco do Enter) enquanto a lista é atualizada.
                    function load() { if (!activeFocus) text = recovery.codes.map(c => c.code).join("\n") }
                    onVisibleChanged: if (visible) load()
                    // Os códigos revelados chegam depois de abrir a edição; desfazer também muda a lista.
                    Connections { target: root; function onDraftChanged() { recoveryEdit.load() } }
                    font.family: "monospace"
                    wrapMode: TextEdit.NoWrap
                    Layout.fillWidth: true
                    onTextChanged: if (activeFocus) root.change(["data", "recovery_codes"], root.parseRecoveryCodes(text, recovery.codes))
                }
                Repeater {
                    model: root.editing ? [] : recovery.codes
                    RowLayout {
                        objectName: "recovery_" + index
                        required property var modelData
                        required property int index
                        spacing: 4
                        CheckBox {
                            checked: modelData.used === true
                            enabled: !root.readOnly
                            onToggled: backend.markRecoveryCode(index, checked)
                            ToolTip.visible: hovered
                            ToolTip.text: checked ? qsTr("Used") : qsTr("Mark as used")
                        }
                        TextEdit {
                            text: backend.revealed ? modelData.code : "••••••"
                            readOnly: true
                            selectByMouse: backend.revealed
                            font.family: "monospace"
                            font.pixelSize: 15
                            font.strikeout: modelData.used === true
                            color: "white"
                            opacity: modelData.used === true ? 0.45 : 1
                            selectionColor: theme.accent
                            selectedTextColor: "black"
                        }
                    }
                }
                Button {
                    visible: !root.editing && !backend.revealed && recovery.codes.length > 0
                    text: qsTr("Reveal codes")
                    flat: true
                    onClicked: backend.reveal()
                }
            }

            Button {
                objectName: "showWifiQr"
                visible: !root.editing && root.data_.type === "wifi_network"
                text: qsTr("Show QR code")
                flat: true
                onClicked: wifiQr.show(backend.selected.vault_id, root.current.id)
            }
            WifiQrDialog { id: wifiQr }

            // Anexos: só fora da edição, porque anexar grava o item na hora.
            ColumnLayout {
                id: attachmentsBox
                objectName: "attachments"
                visible: !root.editing && root.current.id !== undefined
                readonly property var list: root.current.attachments || []
                readonly property var missing: backend.selected.missing_attachments || []
                Layout.fillWidth: true
                spacing: 4
                Label {
                    visible: attachmentsBox.list.length > 0
                    text: qsTr("Attachments")
                    opacity: 0.6
                    font.pixelSize: 12
                }
                Repeater {
                    model: attachmentsBox.list
                    delegate: RowLayout {
                        id: attRow
                        required property var modelData
                        required property int index
                        readonly property bool absent: attachmentsBox.missing.indexOf(modelData.id) >= 0
                        Layout.fillWidth: true
                        Label { text: attRow.modelData.file_name; elide: Text.ElideMiddle; Layout.fillWidth: true }
                        Label {
                            text: attRow.absent ? qsTr("not downloaded yet") : root.fileSize(attRow.modelData.size)
                            color: attRow.absent ? "#d9a441" : "white"
                            opacity: attRow.absent ? 1 : 0.6
                            font.pixelSize: 12
                        }
                        Button {
                            objectName: "saveAttachment_" + attRow.index
                            text: qsTr("Save…")
                            flat: true
                            enabled: !attRow.absent
                            onClicked: backend.saveAttachment(attRow.modelData.id, attRow.modelData.file_name)
                        }
                        Button {
                            objectName: "removeAttachment_" + attRow.index
                            visible: !root.readOnly
                            text: qsTr("Remove")
                            flat: true
                            onClicked: { removeAttachmentDialog.attachment = attRow.modelData; removeAttachmentDialog.open() }
                        }
                    }
                }
                Button {
                    objectName: "addAttachment"
                    visible: !root.readOnly && !root.trashMode
                    text: qsTr("Attach file…")
                    flat: true
                    enabled: !backend.busy
                    onClicked: backend.addAttachment()
                }
            }

            FieldRow {
                spec: ({ key: "_notes", label: qsTr("Notes"), multiline: true })
                display: root.shown.notes || ""
                onEditedText: v => root.change(["notes"], v)
            }
            FieldRow {
                spec: ({ key: "_tags", label: qsTr("Tags (comma separated)") })
                display: (root.shown.tags || []).join(", ")
                visible: root.editing || (root.current.tags || []).length > 0
                onEditedText: v => root.change(["tags"], v.split(",").map(t => t.trim()).filter(t => t !== ""))
            }

            RowLayout {
                visible: !root.editing
                Button { text: qsTr("History"); flat: true; onClicked: backend.loadHistory() }
                Item { Layout.fillWidth: true }
                Button { visible: !root.readOnly; text: qsTr("Move to trash"); flat: true; Material.foreground: "#e05555"; onClicked: backend.deleteSelected() }
            }
            Repeater {
                model: root.editing ? [] : backend.history
                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: new Date(modelData.created_at).toLocaleString(Qt.locale(), Locale.ShortFormat) + (modelData.conflict ? "  · " + qsTr("conflict") : "")
                        Layout.fillWidth: true
                        opacity: 0.8
                    }
                    Button { visible: !root.readOnly; text: qsTr("Restore"); flat: true; onClicked: backend.restoreRevision(modelData.rev) }
                }
            }
        }
    }

    ThemedDialog {
        id: removeAttachmentDialog
        objectName: "removeAttachmentDialog"
        property var attachment: ({})
        title: qsTr("Remove %1?").arg(attachment.file_name || "")
        ColumnLayout {
            anchors.fill: parent
            Label {
                text: qsTr("The attachment leaves this item on all devices. The previous version of the item, in its history, still has it.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
        }
        footer: DialogButtonBox {
            background: null
            Button { text: qsTr("Cancel"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            Button {
                objectName: "removeAttachmentConfirm"
                text: qsTr("Remove")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: backend.removeAttachment(attachment.id)
    }

    ThemedDialog {
        id: breachDialog
        objectName: "breachDialog"
        property int count: 0
        title: qsTr("This password has been leaked")
        ColumnLayout {
            anchors.fill: parent
            Label {
                text: qsTr("It appears %Ln time(s) in known data breaches, so attackers try it first. Generate a new password instead?", "", breachDialog.count)
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
        }
        footer: DialogButtonBox {
            background: null
            // Fechar com Esc volta à edição; salvar com a senha vazada é uma escolha explícita.
            Button {
                objectName: "breachSaveAnyway"
                text: qsTr("Save anyway")
                flat: true
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: { breachDialog.close(); root.finishSave() }
            }
            Button {
                objectName: "breachGenerate"
                text: qsTr("Generate new password")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: {
            generator.target = root.specs.login.find(f => f.key === "password")
            generator.open()
        }
    }

    GeneratorPopup {
        id: generator
        objectName: "generatorPopup"
        property var target
        anchors.centerIn: parent
        onAccepted: value => root.setValue(target, value)
    }

    Dialog {
        id: quitDialog
        objectName: "quitDialog"
        anchors.centerIn: parent
        title: qsTr("Discard changes?")
        standardButtons: Dialog.Discard | Dialog.Cancel
        modal: true
        Overlay.modal: Rectangle { color: "#99000000" }
        onDiscarded: Qt.quit()
    }
    Dialog {
        id: discardDialog
        anchors.centerIn: parent
        title: qsTr("Discard changes?")
        standardButtons: Dialog.Discard | Dialog.Cancel
        modal: true
        Overlay.modal: Rectangle { color: "#99000000" }
        onDiscarded: { root.editing = false; close() }
    }

    // Uma linha de campo: rótulo, valor (ou controle de edição) e copiar.
    component FieldRow: ColumnLayout {
        id: field
        property var spec: ({})
        // Para campos fora de `data` (notas, tags, código 2FA).
        property var display: undefined
        property string extraText: ""
        // Anel com o tempo restante do código 2FA.
        property bool countdown: false
        signal editedText(string v)
        readonly property var value: display !== undefined ? display : root.valueOf(spec)
        readonly property bool masked: spec.secret === true && !backend.revealed
        Layout.fillWidth: true
        spacing: 2

        function edit(v) { if (display !== undefined) editedText(v); else root.setValue(spec, v) }

        Label { text: field.spec.label || ""; opacity: 0.6; font.pixelSize: 12; visible: field.spec.kind !== "bool" }
        RowLayout {
            Layout.fillWidth: true
            TextField {
                objectName: "edit_" + (field.spec.key || "")
                visible: root.editing && !field.spec.multiline && !field.spec.kind && !field.spec.readOnly
                text: String(field.value)
                // Digitar desfaz a ligação de `text`; valores que chegam de fora
                // (QR lido, senha gerada, desfazer) ainda precisam aparecer.
                readonly property string bound: String(field.value)
                onBoundChanged: if (!activeFocus && text !== bound) text = bound
                echoMode: field.masked ? TextInput.Password : TextInput.Normal
                font.family: field.spec.mono ? "monospace" : Qt.application.font.family
                Layout.fillWidth: true
                onTextEdited: field.edit(text)
            }
            TextArea {
                visible: root.editing && field.spec.multiline === true
                text: String(field.value)
                Layout.fillWidth: true
                wrapMode: TextEdit.Wrap
                onTextChanged: if (activeFocus) field.edit(text)
            }
            ComboBox {
                visible: field.spec.kind === "choice"
                enabled: root.editing
                model: (field.spec.choices || []).map(c => c[1])
                currentIndex: (field.spec.choices || []).findIndex(c => c[0] === field.value)
                onActivated: i => root.setValue(field.spec, field.spec.choices[i][0])
            }
            CheckBox {
                visible: field.spec.kind === "bool"
                enabled: root.editing
                text: field.spec.label || ""
                checked: field.value === true
                onToggled: root.setValue(field.spec, checked)
            }
            // Leitura: texto selecionável (Ctrl+C copia a seleção).
            TextEdit {
                objectName: "value_" + (field.spec.key || "")
                visible: !field.spec.kind && (!root.editing || field.spec.readOnly === true)
                text: field.value === "" ? "—" : field.masked ? "••••••••" : String(field.value)
                readOnly: true
                selectByMouse: !field.masked
                selectByKeyboard: !field.masked
                color: "white"
                selectionColor: theme.accent
                selectedTextColor: "black"
                font.family: field.spec.mono || field.spec.secret ? "monospace" : Qt.application.font.family
                font.pixelSize: 15
                wrapMode: TextEdit.WrapAnywhere
                Layout.fillWidth: true
                activeFocusOnTab: true
                MouseArea {
                    anchors.fill: parent
                    enabled: field.masked
                    cursorShape: Qt.PointingHandCursor
                    onClicked: backend.reveal()
                }
            }
            Label { visible: field.extraText !== ""; text: field.extraText; opacity: 0.6 }
            Item {
                objectName: "totpCountdown"
                visible: field.countdown
                implicitWidth: 28
                implicitHeight: 28
                readonly property real fraction: backend.totpPeriod > 0 ? backend.totpRemaining / backend.totpPeriod : 0
                // Nos últimos 5 segundos o anel fica vermelho: melhor esperar o próximo.
                readonly property color tint: backend.totpRemaining <= 5 ? "#e05555" : theme.accent
                onFractionChanged: ring.requestPaint()
                onTintChanged: ring.requestPaint()
                Canvas {
                    id: ring
                    anchors.fill: parent
                    onPaint: {
                        const ctx = getContext("2d")
                        ctx.reset()
                        const r = width / 2 - 2
                        ctx.lineWidth = 3
                        ctx.strokeStyle = "#33ffffff"
                        ctx.beginPath(); ctx.arc(width / 2, height / 2, r, 0, 2 * Math.PI); ctx.stroke()
                        ctx.strokeStyle = parent.tint
                        ctx.beginPath()
                        ctx.arc(width / 2, height / 2, r, -Math.PI / 2, -Math.PI / 2 + 2 * Math.PI * parent.fraction)
                        ctx.stroke()
                    }
                }
                Label {
                    anchors.centerIn: parent
                    text: backend.totpRemaining
                    font.pixelSize: 10
                    color: parent.tint
                }
                ToolTip.visible: countdownHover.hovered
                ToolTip.text: qsTr("%n seconds until the next code", "", backend.totpRemaining)
                HoverHandler { id: countdownHover }
            }
            Button {
                visible: root.editing && field.spec.generate === true
                text: qsTr("Generate")
                flat: true
                onClicked: { generator.target = field.spec; generator.open() }
            }
            Button {
                visible: !root.editing && field.spec.secret === true && field.value !== ""
                text: backend.revealed ? qsTr("Hide") : qsTr("Reveal")
                flat: true
                onClicked: backend.revealed ? backend.selectItem(backend.selected.vault_id, root.current.id) : backend.reveal()
            }
            Button {
                visible: !root.editing && (field.spec.copy || "") !== "" && field.value !== ""
                text: qsTr("Copy")
                flat: true
                onClicked: backend.copy(field.spec.copy)
            }
        }
    }
}
