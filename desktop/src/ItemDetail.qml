import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Detalhe do item, com edição no próprio painel e campos conforme o tipo.
// Ctrl+Z / Ctrl+Shift+Z desfazem e refazem as alterações da edição atual. Na
// leitura, os valores são texto selecionável: com uma seleção, Ctrl+C copia o
// trecho selecionado, e não a senha.
Item {
    id: root
    property bool editing: false
    property bool trashMode: false
    property var draft: ({})
    property var undoStack: []
    property var redoStack: []
    readonly property var current: backend.selected.item || ({})
    readonly property var shown: editing ? draft : current
    readonly property var data_: shown.data || ({})
    readonly property bool dirty: editing && JSON.stringify(draft) !== JSON.stringify(current)
    // Tipos com formulário próprio, fora da tabela `specs`.
    readonly property bool ownForm: data_.type === "card" || data_.type === "identity"
    // Erro do segredo 2FA digitado ou colado; impede salvar.
    property string totpError: ""
    // Membro somente leitura do cofre do item: nada de edição.
    readonly property bool readOnly: backend.vaultById(backend.selected.vault_id || "").permission === "read"
    readonly property var vault: backend.vaultById(backend.selected.vault_id || "")
    // O que a Watchtower apontou neste item ({} enquanto não carregou).
    readonly property var problem: (backend.watchtower, root.current.id !== undefined
        ? backend.watchtowerFor(backend.selected.vault_id || "", root.current.id) : ({}))
    // Força da senha: a do daemon na leitura, a estimada ao digitar na edição.
    readonly property int strengthScore: editing
        ? (backend.draftStrength.score !== undefined ? backend.draftStrength.score : -1)
        : (backend.selected.strength !== undefined && backend.selected.strength !== null ? backend.selected.strength : -1)
    readonly property int strengthLength: editing ? (backend.draftStrength.length || 0) : (backend.selected.password_length || 0)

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

    function relativeTime(ms) { return Style.relativeTime(ms) }
    function shortcutFor(copy) {
        return copy === "password" ? "Ctrl C" : copy === "username" ? "Ctrl \u21e7 C" : copy === "totp" ? "Ctrl Alt C" : ""
    }
    function askStrength() {
        const d = draft.data || {}
        if (d.type === "login" || d.type === "wifi_network")
            backend.strengthFor(d.password || "", [draft.title || "", d.username || ""])
    }
    onDraftChanged: if (editing) askStrength()
    onEditingChanged: if (!editing) backend.strengthFor("")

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

    Text {
        anchors.centerIn: parent
        visible: !root.editing && !root.trashMode && root.current.id === undefined
        text: qsTr("Select an item")
        font.pixelSize: Style.size.body
        color: Style.faint
    }

    // Lixeira.
    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: 32
        anchors.rightMargin: 32
        anchors.topMargin: 24
        visible: root.trashMode
        spacing: 8
        Text { text: qsTr("Trash"); font.pixelSize: Style.size.title; font.weight: Font.DemiBold; color: Style.text }
        Text { text: qsTr("Items stay here for 30 days."); font.pixelSize: Style.size.small; color: Style.muted; Layout.bottomMargin: 12 }
        ListView {
            id: trashList
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 2
            clip: true
            model: backend.trash
            SmoothWheel { flickable: trashList }
            delegate: ItemRow {
                required property var modelData
                width: ListView.view.width
                itemId: modelData.id
                title: modelData.title || ""
                subtitle: modelData.vault || ""
                hoverEnabled: false
                GButton {
                    parent: contentItem
                    text: qsTr("Restore")
                    variant: "ghost"
                    onClicked: backend.restoreFromTrash(modelData.vault_id, modelData.id)
                }
            }
            Text {
                anchors.centerIn: parent
                visible: parent.count === 0
                text: qsTr("The trash is empty.")
                font.pixelSize: Style.size.body
                color: Style.faint
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        visible: !root.trashMode && (root.editing || root.current.id !== undefined)

        Flickable {
            id: flick
            objectName: "detailScroll"
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: body.implicitHeight + 24 + 32
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: GScrollBar {}
            SmoothWheel { flickable: flick }

            ColumnLayout {
                id: body
                x: 32
                y: 24
                width: flick.width - 64
                spacing: 16

                // Cabeçalho: avatar, título, tipo e cofre, ações. Avatar e botões
                // se alinham pela linha do título (o campo, na edição), não pelo
                // bloco com o subtítulo.
                RowLayout {
                    id: header
                    readonly property Item titleLine: root.editing ? titleField : titleText
                    readonly property real titleCenter: titleColumn.Layout.topMargin + titleLine.y + titleLine.height / 2
                    // Centro comum: o do campo de título na edição, o do avatar (56) fora dela.
                    readonly property real lineCenter: root.editing ? Math.max(titleCenter, 28) : 28
                    spacing: 16
                    Layout.fillWidth: true
                    Avatar {
                        objectName: "detailAvatar"
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: header.lineCenter - height / 2
                        itemId: root.shown.id || ""
                        title: root.shown.title || ""
                        size: 56
                        radius: 16
                        fontSize: 24
                        glow: Style.glass
                    }
                    ColumnLayout {
                        id: titleColumn
                        spacing: 4
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: root.editing ? Math.max(0, 28 - titleField.height / 2) : Math.max(0, (56 - implicitHeight) / 2)
                        GTextField {
                            id: titleField
                            objectName: "titleField"
                            visible: root.editing
                            text: root.draft.title || ""
                            placeholderText: qsTr("Title")
                            font.pixelSize: Style.size.heading
                            Layout.fillWidth: true
                            onTextEdited: root.change(["title"], text)
                            Component.onCompleted: if (root.editing && !root.draft.id) forceActiveFocus()
                        }
                        Text {
                            id: titleText
                            visible: !root.editing
                            text: root.current.title || ""
                            font.pixelSize: Style.size.title
                            font.weight: Font.DemiBold
                            color: Style.text
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        Text {
                            objectName: "itemSubtitle"
                            text: [root.kindNames[root.data_.type] || "",
                                   root.vault.name ? qsTr("vault %1").arg(root.vault.name) : "",
                                   root.vault.shared === true ? qsTr("shared") : "",
                                   root.readOnly ? qsTr("read only") : "",
                                   backend.selected.pending && !root.editing ? qsTr("waiting to sync") : ""].filter(t => t !== "").join(" · ")
                            font.pixelSize: Style.size.small
                            color: Style.muted
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                    IconButton {
                        objectName: "favoriteToggle"
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: header.lineCenter - height / 2
                        visible: root.editing
                        iconName: "star"
                        checked: root.draft.favorite === true
                        iconColor: checked ? Style.accent : Style.muted
                        text: qsTr("Favorite")
                        onClicked: root.change(["favorite"], !root.draft.favorite)
                    }
                    GButton {
                        objectName: "editButton"
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: header.lineCenter - height / 2
                        visible: !root.editing
                        enabled: !root.readOnly
                        iconName: "pencil"
                        text: qsTr("Edit")
                        onClicked: root.startEdit()
                        // Desabilitado, o botão não recebe hover; o HoverHandler recebe.
                        HoverHandler { id: editHover }
                        GToolTip { visible: editHover.hovered && root.readOnly; text: qsTr("You can only read this vault") }
                    }
                    IconButton {
                        objectName: "moreActions"
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: header.lineCenter - height / 2
                        visible: !root.editing
                        iconName: "ellipsis"
                        iconSize: 16
                        text: qsTr("More actions")
                        onClicked: moreMenu.popup(this, width - moreMenu.width, height + 4)
                        GMenu {
                            id: moreMenu
                            GMenuItem { objectName: "historyAction"; iconName: "clock"; text: qsTr("History"); onTriggered: backend.loadHistory() }
                            GMenuItem {
                                iconName: "qr-code"
                                text: qsTr("Show QR code")
                                visible: root.data_.type === "wifi_network"
                                height: visible ? implicitHeight : 0
                                onTriggered: wifiQr.show(backend.selected.vault_id, root.current.id)
                            }
                            GMenuItem {
                                objectName: "attachFromMenu"
                                iconName: "upload"
                                text: qsTr("Attach file…")
                                visible: !root.readOnly
                                height: visible ? implicitHeight : 0
                                enabled: !backend.busy
                                onTriggered: backend.addAttachment()
                            }
                            GMenuSeparator { visible: !root.readOnly }
                            GMenuItem {
                                objectName: "trashAction"
                                iconName: "trash"
                                text: qsTr("Move to trash")
                                visible: !root.readOnly
                                height: visible ? implicitHeight : 0
                                onTriggered: backend.deleteSelected()
                            }
                        }
                    }
                    GButton { objectName: "cancelEdit"; Layout.alignment: Qt.AlignTop; Layout.topMargin: header.lineCenter - height / 2; visible: root.editing; variant: "ghost"; text: qsTr("Cancel"); onClicked: root.cancel() }
                    GButton { objectName: "saveEdit"; Layout.alignment: Qt.AlignTop; Layout.topMargin: header.lineCenter - height / 2; visible: root.editing; variant: "primary"; text: qsTr("Save"); onClicked: root.save() }
                }

                Banner {
                    visible: root.current.conflict_resolved === true && !root.editing
                    kind: "warn"
                    text: qsTr("This item had a sync conflict. The other version is in the history.")
                }

                // Campos do tipo (menos o site, que vai no segundo cartão) e o código 2FA.
                CardFields {
                    objectName: "cardFields"
                    detail: root
                    visible: root.data_.type === "card"
                }
                IdentityFields {
                    objectName: "identityFields"
                    detail: root
                    visible: root.data_.type === "identity"
                }

                Card {
                    id: fieldsCard
                    elevated: true
                    // Cartão e identidade têm formulários próprios (CardFields, IdentityFields).
                    readonly property var fields: (root.ownForm ? [] : root.specs[root.data_.type] || []).filter(f => f.key !== "url"
                        && (root.editing ? !f.readOnly || f.kind === "bool" : !f.editOnly))
                    visible: fields.length > 0 || totpRow.visible
                    Layout.fillWidth: true
                    Repeater {
                        model: fieldsCard.fields
                        ColumnLayout {
                            required property var modelData
                            required property int index
                            spacing: 0
                            Layout.fillWidth: true
                            Hairline { visible: index > 0; Layout.fillWidth: true }
                            DetailField { spec: modelData }
                        }
                    }
                    // Código 2FA atual (o segredo só aparece na edição), com o tempo
                    // que resta num anel que esvazia até o próximo código.
                    ColumnLayout {
                        id: totpRow
                        visible: !root.editing && backend.totpCode !== ""
                        spacing: 0
                        Layout.fillWidth: true
                        Hairline { visible: fieldsCard.fields.length > 0; Layout.fillWidth: true }
                        DetailField {
                            spec: ({ key: "_totp", label: qsTr("2FA code"), copy: "totp", mono: true })
                            display: backend.totpCode.length > 6
                                ? backend.totpCode.slice(0, 4) + " " + backend.totpCode.slice(4)
                                : backend.totpCode.slice(0, 3) + " " + backend.totpCode.slice(3)
                            countdown: true
                        }
                    }
                }

                // Cadastro do 2FA: ler o QR que o site mostra, da tela ou de uma imagem.
                RowLayout {
                    visible: root.editing && root.data_.type === "login"
                    spacing: 8
                    Layout.topMargin: -8
                    GButton {
                        objectName: "scanTotpScreen"
                        variant: "ghost"
                        iconName: "scan-line"
                        text: qsTr("Read QR from screen")
                        enabled: !backend.busy
                        onClicked: backend.scanTotp("screen")
                    }
                    GButton {
                        objectName: "scanTotpFile"
                        variant: "ghost"
                        iconName: "qr-code"
                        text: qsTr("Open QR image…")
                        enabled: !backend.busy
                        onClicked: backend.scanTotp("file")
                    }
                }
                Text {
                    objectName: "totpError"
                    visible: root.editing && root.totpError !== ""
                    text: root.totpError
                    font.pixelSize: Style.size.small
                    color: Style.danger
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    Layout.topMargin: -8
                }

                // Site, notas e etiquetas.
                Card {
                    id: extraCard
                    readonly property bool hasUrl: root.data_.type === "login" && (root.editing || root.valueOf({ key: "url" }) !== "")
                    readonly property bool hasNotes: root.editing || (root.shown.notes || "") !== ""
                    readonly property bool hasTags: root.editing || (root.current.tags || []).length > 0
                    visible: hasUrl || hasNotes || hasTags
                    Layout.fillWidth: true
                    DetailField {
                        visible: extraCard.hasUrl
                        spec: (root.specs.login || []).find(f => f.key === "url") || ({})
                    }
                    Hairline { visible: extraCard.hasUrl && extraCard.hasNotes; Layout.fillWidth: true }
                    DetailField {
                        visible: extraCard.hasNotes
                        spec: ({ key: "_notes", label: qsTr("Notes"), multiline: true })
                        display: root.shown.notes || ""
                        onEditedText: v => root.change(["notes"], v)
                    }
                    Hairline { visible: extraCard.hasTags && (extraCard.hasUrl || extraCard.hasNotes); Layout.fillWidth: true }
                    // Etiquetas na mesma linha do rótulo, como no mockup.
                    Item {
                        objectName: "tagsRow"
                        visible: extraCard.hasTags && !root.editing
                        Layout.fillWidth: true
                        implicitHeight: tagsFlow.implicitHeight + 24
                        RowLayout {
                            id: tagsFlow
                            anchors.fill: parent
                            anchors.margins: 12
                            anchors.leftMargin: 16
                            anchors.rightMargin: 16
                            spacing: 8
                            Text {
                                text: qsTr("Tags")
                                font.pixelSize: Style.size.small
                                color: Style.faint
                                Layout.rightMargin: 8
                            }
                            Flow {
                                spacing: 8
                                Layout.fillWidth: true
                                Repeater {
                                    model: root.current.tags || []
                                    Tag { required property var modelData; text: modelData }
                                }
                            }
                        }
                    }
                    DetailField {
                        visible: extraCard.hasTags && root.editing
                        spec: ({ key: "_tags", label: qsTr("Tags (comma separated)") })
                        display: (root.shown.tags || []).join(", ")
                        onEditedText: v => root.change(["tags"], v.split(",").map(t => t.trim()).filter(t => t !== ""))
                    }
                }

                // O que a Watchtower achou neste item.
                Banner {
                    id: watchtowerBanner
                    objectName: "watchtowerBanner"
                    readonly property string problemKind: root.problem.kind || ""
                    visible: !root.editing && problemKind !== "" && problemKind !== "ignored"
                    kind: problemKind === "none" ? "ok" : problemKind === "breached" ? "danger" : "warn"
                    text: problemKind === "none" ? qsTr("No problems found by Watchtower.")
                        : problemKind === "breached" ? qsTr("This password appears in %n known data breach(es). Change it.", "", root.problem.count || 1)
                        : problemKind === "reused" ? qsTr("This password is also used in %n other item(s).", "", root.problem.others || 1)
                        : problemKind === "weak" ? qsTr("This password is weak and easy to guess.")
                        : problemKind === "no_2fa" ? qsTr("This site offers two-factor authentication, and this login doesn't use it.")
                        : ""
                    actions: GButton {
                        objectName: "watchtowerBannerFix"
                        visible: watchtowerBanner.problemKind !== "none" && !root.readOnly
                        text: qsTr("Fix")
                        onClicked: root.startEdit()
                    }
                }

                // Códigos de recuperação do 2FA.
                Card {
                    id: recovery
                    readonly property var codes: root.data_.recovery_codes || []
                    readonly property int unused: codes.filter(c => !c.used).length
                    visible: root.data_.type === "login" && (root.editing || codes.length > 0)
                    Layout.fillWidth: true
                    FieldRow {
                        label: ""
                        Text {
                            objectName: "recoveryCount"
                            text: root.editing || recovery.codes.length === 0
                                ? qsTr("Recovery codes (one per line)")
                                : qsTr("Recovery codes · %n of %1 left", "", recovery.unused).arg(recovery.codes.length)
                            font.pixelSize: Style.size.small
                            color: Style.faint
                        }
                        GTextArea {
                            id: recoveryEdit
                            objectName: "recoveryEdit"
                            visible: root.editing
                            mono: true
                            wrapMode: TextEdit.NoWrap
                            Layout.fillWidth: true
                            // Sem ligação: o texto digitado fica como está (com a linha
                            // em branco do Enter) enquanto a lista é atualizada.
                            function load() { if (!activeFocus) text = recovery.codes.map(c => c.code).join("\n") }
                            onVisibleChanged: if (visible) load()
                            // Os códigos revelados chegam depois de abrir a edição; desfazer também muda a lista.
                            Connections { target: root; function onDraftChanged() { recoveryEdit.load() } }
                            onTextChanged: if (activeFocus) root.change(["data", "recovery_codes"], root.parseRecoveryCodes(text, recovery.codes))
                        }
                        Repeater {
                            model: root.editing ? [] : recovery.codes
                            RowLayout {
                                objectName: "recovery_" + index
                                required property var modelData
                                required property int index
                                spacing: 8
                                GCheckBox {
                                    id: usedBox
                                    checked: modelData.used === true
                                    enabled: !root.readOnly
                                    onToggled: backend.markRecoveryCode(index, checked)
                                    HoverHandler { id: usedHover }
                                    GToolTip { visible: usedHover.hovered; text: usedBox.checked ? qsTr("Used") : qsTr("Mark as used") }
                                }
                                TextEdit {
                                    text: backend.revealed ? modelData.code : "••••••"
                                    readOnly: true
                                    selectByMouse: backend.revealed
                                    font.family: Style.mono
                                    font.pixelSize: Style.size.strong
                                    font.strikeout: modelData.used === true
                                    color: Style.text
                                    opacity: modelData.used === true ? 0.45 : 1
                                    selectionColor: Style.accent
                                    selectedTextColor: Style.accentFg
                                }
                            }
                        }
                        GButton {
                            visible: !root.editing && !backend.revealed && recovery.codes.length > 0
                            variant: "ghost"
                            iconName: "eye"
                            text: qsTr("Reveal codes")
                            onClicked: backend.reveal()
                        }
                    }
                }

                GButton {
                    objectName: "showWifiQr"
                    visible: !root.editing && root.data_.type === "wifi_network"
                    variant: "secondary"
                    iconName: "qr-code"
                    text: qsTr("Show QR code")
                    onClicked: wifiQr.show(backend.selected.vault_id, root.current.id)
                }
                WifiQrDialog { id: wifiQr }

                // Anexos: só fora da edição, porque anexar grava o item na hora.
                Card {
                    id: attachmentsBox
                    objectName: "attachments"
                    visible: !root.editing && root.current.id !== undefined && list.length > 0
                    readonly property var list: root.current.attachments || []
                    readonly property var missing: backend.selected.missing_attachments || []
                    Layout.fillWidth: true
                    FieldRow {
                        label: qsTr("Attachments")
                        Repeater {
                            model: attachmentsBox.list
                            delegate: RowLayout {
                                id: attRow
                                required property var modelData
                                required property int index
                                readonly property bool absent: attachmentsBox.missing.indexOf(modelData.id) >= 0
                                spacing: 8
                                Layout.fillWidth: true
                                Icon { name: "file-text" }
                                Text {
                                    text: attRow.modelData.file_name
                                    font.pixelSize: Style.size.strong
                                    color: Style.text
                                    elide: Text.ElideMiddle
                                    Layout.fillWidth: true
                                }
                                Text {
                                    text: attRow.absent ? qsTr("not downloaded yet") : root.fileSize(attRow.modelData.size)
                                    font.pixelSize: Style.size.small
                                    color: attRow.absent ? Style.warn : Style.muted
                                }
                                IconButton {
                                    objectName: "saveAttachment_" + attRow.index
                                    iconName: "download"
                                    text: qsTr("Save…")
                                    enabled: !attRow.absent
                                    onClicked: backend.saveAttachment(attRow.modelData.id, attRow.modelData.file_name)
                                }
                                IconButton {
                                    objectName: "removeAttachment_" + attRow.index
                                    visible: !root.readOnly
                                    iconName: "trash"
                                    text: qsTr("Remove")
                                    onClicked: { removeAttachmentDialog.attachment = attRow.modelData; removeAttachmentDialog.open() }
                                }
                            }
                        }
                        GButton {
                            objectName: "addAttachment"
                            visible: !root.readOnly && !root.trashMode
                            variant: "ghost"
                            iconName: "plus"
                            text: qsTr("Attach file…")
                            enabled: !backend.busy
                            onClicked: backend.addAttachment()
                        }
                    }
                }

                // Histórico de versões (aberto pelo menu do item).
                Card {
                    visible: !root.editing && backend.history.length > 0
                    Layout.fillWidth: true
                    FieldRow {
                        label: qsTr("History")
                        Repeater {
                            model: root.editing ? [] : backend.history
                            RowLayout {
                                required property var modelData
                                spacing: 8
                                Layout.fillWidth: true
                                Text {
                                    text: new Date(modelData.created_at).toLocaleString(Qt.locale(), Locale.ShortFormat) + (modelData.conflict ? "  · " + qsTr("conflict") : "")
                                    font.pixelSize: Style.size.body
                                    color: Style.text
                                    Layout.fillWidth: true
                                }
                                GButton { visible: !root.readOnly; variant: "ghost"; text: qsTr("Restore"); onClicked: backend.restoreRevision(modelData.rev) }
                            }
                        }
                    }
                }
            }
        }

        FooterBar {
            visible: !root.editing && root.current.id !== undefined
            Layout.fillWidth: true
            Text {
                objectName: "modifiedAt"
                text: root.current.updated_at ? qsTr("Modified %1").arg(root.relativeTime(root.current.updated_at)) : ""
                font.pixelSize: Style.size.small
                color: Style.muted
                Layout.fillWidth: true
            }
            ShortcutHint { keys: "?"; text: qsTr("shortcuts") }
            ShortcutHint { keys: "Ctrl L"; text: qsTr("lock") }
        }
    }

    GDialog {
        id: removeAttachmentDialog
        objectName: "removeAttachmentDialog"
        property var attachment: ({})
        title: qsTr("Remove %1?").arg(attachment.file_name || "")
        contentItem: Text {
            text: qsTr("The attachment leaves this item on all devices. The previous version of the item, in its history, still has it.")
            font.pixelSize: Style.size.body
            color: Style.muted
            wrapMode: Text.Wrap
        }
        footer: GDialogButtonBox {
            GButton { variant: "ghost"; text: qsTr("Cancel"); DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            GButton {
                objectName: "removeAttachmentConfirm"
                variant: "primary"
                text: qsTr("Remove")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: backend.removeAttachment(attachment.id)
    }

    GDialog {
        id: breachDialog
        objectName: "breachDialog"
        property int count: 0
        title: qsTr("This password has been leaked")
        contentItem: Text {
            text: qsTr("It appears %Ln time(s) in known data breaches, so attackers try it first. Generate a new password instead?", "", breachDialog.count)
            font.pixelSize: Style.size.body
            color: Style.muted
            wrapMode: Text.Wrap
        }
        footer: GDialogButtonBox {
            // Fechar com Esc volta à edição; salvar com a senha vazada é uma escolha explícita.
            GButton {
                objectName: "breachSaveAnyway"
                variant: "ghost"
                text: qsTr("Save anyway")
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: { breachDialog.close(); root.finishSave() }
            }
            GButton {
                objectName: "breachGenerate"
                variant: "primary"
                text: qsTr("Generate new password")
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

    GDialog {
        id: quitDialog
        objectName: "quitDialog"
        title: qsTr("Discard changes?")
        standardButtons: Dialog.Discard | Dialog.Cancel
        onDiscarded: Qt.quit()
    }
    GDialog {
        id: discardDialog
        title: qsTr("Discard changes?")
        standardButtons: Dialog.Discard | Dialog.Cancel
        onDiscarded: { root.editing = false; close() }
    }

    // Uma linha de campo: rótulo, valor (ou controle de edição), atalho e ações.
    component DetailField: FieldRow {
        id: field
        property var spec: ({})
        // Para campos fora de `data` (notas, tags, código 2FA).
        property var display: undefined
        // Anel com o tempo restante do código 2FA.
        property bool countdown: false
        signal editedText(string v)
        readonly property var value: display !== undefined ? display : root.valueOf(spec)
        readonly property bool masked: spec.secret === true && !backend.revealed
        readonly property bool isPassword: spec.key === "password"

        function edit(v) { if (display !== undefined) editedText(v); else root.setValue(spec, v) }

        label: spec.kind === "bool" ? "" : (spec.label || "")
        shortcut: root.editing || value === "" ? "" : root.shortcutFor(spec.copy || "")

        GTextField {
            objectName: "edit_" + (field.spec.key || "")
            visible: root.editing && !field.spec.multiline && !field.spec.kind && !field.spec.readOnly
            text: String(field.value)
            // Digitar desfaz a ligação de `text`; valores que chegam de fora
            // (QR lido, senha gerada, desfazer) ainda precisam aparecer.
            readonly property string bound: String(field.value)
            onBoundChanged: if (!activeFocus && text !== bound) text = bound
            echoMode: field.masked ? TextInput.Password : TextInput.Normal
            mono: field.spec.mono === true || field.spec.secret === true
            Layout.fillWidth: true
            onTextEdited: field.edit(text)
        }
        GTextArea {
            visible: root.editing && field.spec.multiline === true
            text: String(field.value)
            Layout.fillWidth: true
            onTextChanged: if (activeFocus) field.edit(text)
        }
        GComboBox {
            visible: field.spec.kind === "choice"
            enabled: root.editing
            model: (field.spec.choices || []).map(c => c[1])
            currentIndex: (field.spec.choices || []).findIndex(c => c[0] === field.value)
            onActivated: i => root.setValue(field.spec, field.spec.choices[i][0])
        }
        GCheckBox {
            visible: field.spec.kind === "bool"
            enabled: root.editing
            text: field.spec.label || ""
            checked: field.value === true
            onToggled: root.setValue(field.spec, checked)
        }
        // Leitura: texto selecionável (Ctrl+C copia a seleção).
        TextEdit {
            objectName: "value_" + (field.spec.key || "")
            readonly property bool isUrl: field.spec.key === "url"
            readonly property bool isCode: field.spec.key === "_totp"
            visible: !field.spec.kind && (!root.editing || field.spec.readOnly === true)
            text: field.value === "" ? "—"
                : field.masked ? "••••••••••••••••"
                : isUrl ? String(field.value).replace(/^https?:\/\//, "").replace(/\/$/, "")
                : String(field.value)
            readOnly: true
            selectByMouse: !field.masked
            selectByKeyboard: !field.masked
            color: isCode || isUrl ? Style.accent : Style.text
            selectionColor: Style.accent
            selectedTextColor: Style.accentFg
            font.family: field.spec.mono || field.spec.secret ? Style.mono : Style.sans
            font.pixelSize: isCode ? Style.size.code : Style.size.strong
            font.weight: isCode ? Font.Medium : Font.Normal
            font.letterSpacing: field.masked ? 1.96 : isCode ? 1 : 0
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
        StrengthMeter {
            objectName: field.isPassword ? "strengthMeter" : ""
            visible: field.isPassword && root.strengthScore >= 0 && (root.editing || field.value !== "")
            score: root.strengthScore
            length: root.strengthLength
        }

        extras: [
            RowLayout {
                objectName: field.countdown ? "totpCountdown" : ""
                visible: field.countdown
                spacing: 8
                TotpRing {
                    remaining: backend.totpRemaining
                    period: backend.totpPeriod
                }
                Text {
                    text: qsTr("%1s").arg(backend.totpRemaining)
                    font.pixelSize: Style.size.small
                    color: backend.totpRemaining <= 5 ? Style.danger : Style.muted
                    Layout.preferredWidth: 24
                }
                HoverHandler { id: countdownHover }
                GToolTip { visible: countdownHover.hovered; text: qsTr("%n seconds until the next code", "", backend.totpRemaining) }
            },
            GButton {
                objectName: field.spec.generate === true ? "generate_" + field.spec.key : ""
                visible: root.editing && field.spec.generate === true
                variant: "ghost"
                iconName: "dices"
                text: qsTr("Generate")
                onClicked: { generator.target = field.spec; generator.open() }
            },
            IconButton {
                objectName: "reveal_" + (field.spec.key || "")
                visible: !root.editing && field.spec.secret === true && field.value !== ""
                iconName: backend.revealed ? "eye-off" : "eye"
                text: backend.revealed ? qsTr("Hide") : qsTr("Reveal")
                onClicked: backend.revealed ? backend.selectItem(backend.selected.vault_id, root.current.id) : backend.reveal()
            }
        ]
        actions: [
            IconButton {
                objectName: "copy_" + (field.spec.key || "")
                visible: !root.editing && (field.spec.copy || "") !== "" && field.value !== ""
                iconName: "copy"
                text: qsTr("Copy")
                onClicked: backend.copy(field.spec.copy)
            },
            IconButton {
                visible: !root.editing && field.spec.key === "url" && field.value !== ""
                iconName: "external-link"
                text: qsTr("Open website")
                onClicked: Qt.openUrlExternally(/^https?:\/\//.test(field.value) ? field.value : "https://" + field.value)
            }
        ]
    }
}
