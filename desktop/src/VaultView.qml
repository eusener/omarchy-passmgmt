import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Três colunas, como no 1Password: cofres, lista de itens e o item. As
// configurações e a integridade ocupam as duas colunas da direita.
Item {
    id: root
    property alias item: detail
    property string page: "items"
    // Cofre aberto na página de membros.
    property string pageVault: ""

    function requestQuit() { detail.requestQuit() }
    function newItem(kind) {
        if (backend.vaultById(backend.currentVault).permission === "read") {
            toast.show(qsTr("You can only read this vault. Pick another vault for new items."), true)
            return
        }
        page = "items"
        detail.startNew(kind)
    }
    function openVault(id) { pageVault = id; page = "vault" }
    // "Corrigir" na Watchtower: abre o item já em edição, quando ele carregar.
    property string pendingEdit: ""
    // O número de vazadas aparece na barra lateral desde o desbloqueio.
    Component.onCompleted: backend.loadWatchtower()
    function fixItem(vaultId, itemId) {
        page = "items"
        pendingEdit = itemId
        backend.selectItem(vaultId, itemId)
    }
    Connections {
        target: backend
        function onSelectedChanged() {
            if (root.pendingEdit !== "" && (backend.selected.item || {}).id === root.pendingEdit) {
                root.pendingEdit = ""
                detail.startEdit()
            }
        }
    }

    Shortcut { sequence: "Ctrl+F"; context: Qt.ApplicationShortcut; onActivated: { root.page = "items"; search.forceActiveFocus() } }
    Shortcut { sequence: "Ctrl+N"; context: Qt.ApplicationShortcut; onActivated: root.newItem("login") }
    // Com texto selecionado num campo, Ctrl+C fica com o campo e copia a seleção.
    Shortcut {
        sequences: [StandardKey.Copy]
        context: Qt.ApplicationShortcut
        enabled: !detail.editing && !root.textSelected()
        onActivated: backend.copy("password")
    }
    Shortcut { sequence: "Ctrl+Shift+C"; context: Qt.ApplicationShortcut; enabled: !detail.editing; onActivated: backend.copy("username") }
    Shortcut { sequence: "Ctrl+Alt+C"; context: Qt.ApplicationShortcut; enabled: !detail.editing; onActivated: backend.copy("totp") }
    Shortcut { sequence: "Ctrl+R"; context: Qt.ApplicationShortcut; onActivated: backend.sync() }
    Shortcut { sequence: "Ctrl+,"; context: Qt.ApplicationShortcut; onActivated: root.page = "settings" }

    function textSelected() {
        const f = Window.activeFocusItem
        return !!f && f.selectedText !== undefined && f.selectedText.length > 0
    }

    // Falhas que o usuário precisa ver, com o que fazer.
    readonly property var problems: {
        const list = []
        if (backend.syncState === "outdated")
            list.push(qsTr("Your server needs omapasswd %1 or newer. Update the package to sync again; everything stays available on this device.").arg(backend.requiredVersion))
        else if (backend.syncState === "offline")
            list.push(qsTr("The server can't be reached. Your changes stay on this device and sync when it's back."))
        else if (backend.syncState === "error")
            list.push(qsTr("The last sync failed. Open Integrity for details, or press Ctrl+R to try again."))
        if (!backend.wayland)
            list.push(qsTr("WAYLAND_DISPLAY is not set for the omapasswd service: copying won't work. Run `systemctl --user import-environment WAYLAND_DISPLAY` and restart it."))
        if (backend.clockSkew !== 0) {
            // O servidor manda a hora em cada resposta; um relógio desviado faz os sites recusarem os códigos 2FA.
            const secs = Math.abs(backend.clockSkew)
            const amount = secs >= 120 ? qsTr("%n minutes", "", Math.round(secs / 60)) : qsTr("%n seconds", "", secs)
            list.push((backend.clockSkew > 0
                ? qsTr("This computer's clock is %1 ahead of the server, so 2FA codes may be rejected.")
                : qsTr("This computer's clock is %1 behind the server, so 2FA codes may be rejected.")).arg(amount)
                + " " + qsTr("Turn on automatic time with `timedatectl set-ntp true`."))
        }
        if (backend.missingTools.indexOf("wl-copy") >= 0)
            list.push(qsTr("wl-copy is missing, so passwords can't be copied. Install the wl-clipboard package."))
        return list
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Coluna 1: cofres, páginas e status de sync.
        Rectangle {
            Layout.preferredWidth: 220
            Layout.fillHeight: true
            color: "#141417"
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                spacing: 4
                RowLayout {
                    Layout.bottomMargin: 12
                    Label { text: "omapasswd"; font.pixelSize: 18; font.bold: true; color: theme.accent; Layout.fillWidth: true }
                    ToolButton {
                        text: "+"
                        font.pixelSize: 20
                        onClicked: newMenu.open()
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("New item (Ctrl+N)")
                        Menu {
                            id: newMenu
                            MenuItem { text: qsTr("Login"); onTriggered: root.newItem("login") }
                            MenuItem { text: qsTr("Secure note"); onTriggered: root.newItem("secure_note") }
                            MenuItem { text: qsTr("Card"); onTriggered: root.newItem("card") }
                            MenuItem { text: qsTr("Identity"); onTriggered: root.newItem("identity") }
                            MenuItem { text: qsTr("Wi-Fi network"); onTriggered: root.newItem("wifi_network") }
                            MenuItem { objectName: "newSshKey"; text: qsTr("SSH key…"); onTriggered: sshKeyDialog.openFresh() }
                            MenuSeparator {}
                            MenuItem { objectName: "newVault"; text: qsTr("Vault…"); onTriggered: newVaultDialog.open() }
                        }
                    }
                }
                SidebarEntry {
                    text: qsTr("All items")
                    active: root.page === "items" && backend.currentVault === ""
                    onClicked: { root.page = "items"; backend.selectVault("") }
                }
                Repeater {
                    model: backend.vaults
                    SidebarEntry {
                        id: entry
                        objectName: "vault_" + modelData.name
                        text: modelData.name
                        active: (root.page === "items" && backend.currentVault === modelData.vault_id)
                            || (root.page === "vault" && root.pageVault === modelData.vault_id)
                        rightPadding: 40
                        onClicked: { root.page = "items"; backend.selectVault(modelData.vault_id) }
                        // Compartilhado: ícone de pessoas. Em qualquer cofre, o botão abre os membros.
                        ToolButton {
                            objectName: "members_" + modelData.name
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            visible: modelData.shared === true || entry.hovered || entry.active
                            opacity: modelData.shared === true ? 0.9 : 0.5
                            icon.source: "qrc:/icons/shared.svg"
                            icon.width: 16
                            icon.height: 16
                            onClicked: root.openVault(modelData.vault_id)
                            ToolTip.visible: hovered
                            ToolTip.text: modelData.shared === true ? qsTr("Shared vault: members") : qsTr("Share this vault")
                        }
                    }
                }
                Item { Layout.fillHeight: true }
                SidebarEntry { text: qsTr("Trash"); onClicked: { root.page = "items"; backend.loadTrash(); detail.showTrash() } }
                SidebarEntry {
                    objectName: "navWatchtower"
                    readonly property int alerts: (backend.watchtower.breached || []).length
                    text: alerts > 0 ? qsTr("Watchtower (%1)").arg(alerts) : qsTr("Watchtower")
                    active: root.page === "watchtower"
                    onClicked: root.page = "watchtower"
                }
                SidebarEntry { objectName: "navData"; text: qsTr("Import & backup"); active: root.page === "data"; onClicked: root.page = "data" }
                SidebarEntry { objectName: "navWifi"; text: qsTr("Wi-Fi"); active: root.page === "wifi"; onClicked: root.page = "wifi" }
                SidebarEntry { objectName: "navIntegrity"; text: qsTr("Integrity"); active: root.page === "integrity"; onClicked: root.page = "integrity" }
                SidebarEntry { text: qsTr("Settings"); active: root.page === "settings"; onClicked: root.page = "settings" }
                Label {
                    Layout.topMargin: 8
                    text: backend.syncState === "syncing" ? qsTr("Syncing…")
                        : backend.syncState === "offline" ? qsTr("Offline")
                        : backend.syncState === "error" ? qsTr("Sync error")
                        : backend.syncState === "outdated" ? qsTr("Update needed")
                        : backend.lastSync > 0 ? qsTr("Synced at %1").arg(new Date(backend.lastSync).toLocaleTimeString(Qt.locale(), Locale.ShortFormat))
                        : qsTr("Not synced yet")
                    opacity: 0.6
                    font.pixelSize: 12
                    color: backend.syncState === "idle" || backend.syncState === "syncing" ? "white" : "#e05555"
                }
                Label {
                    visible: backend.swapOnDisk
                    text: qsTr("Swap on disk is active: keys may reach the disk. Prefer zram or encrypted swap.")
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    font.pixelSize: 11
                    color: "#d9a441"
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Cofres recebidos à espera de conferência de quem os criou.
            Repeater {
                model: backend.pendingShares
                Rectangle {
                    objectName: "pendingShare"
                    Layout.fillWidth: true
                    implicitHeight: pendingRow.implicitHeight + 16
                    color: "#1d2433"
                    RowLayout {
                        id: pendingRow
                        anchors.fill: parent
                        anchors.margins: 8
                        anchors.leftMargin: 16
                        Label {
                            text: modelData.key_changed
                                ? qsTr("%1 shared a vault with you, but their key changed since you last checked it. Confirm with them before accepting.").arg(modelData.email)
                                : qsTr("%1 shared a vault with you. Check their fingerprint to see it.").arg(modelData.email)
                            wrapMode: Text.Wrap
                            color: modelData.key_changed ? "#f2b8b8" : "#c8d6f0"
                            Layout.fillWidth: true
                        }
                        Button {
                            objectName: "reviewShare"
                            text: qsTr("Review")
                            flat: true
                            enabled: !modelData.key_changed
                            onClicked: { acceptDialog.share = modelData; acceptDialog.open() }
                        }
                    }
                }
            }
            // Promoções em cofres órfãos, até o usuário dispensar.
            Repeater {
                model: backend.promotions
                Rectangle {
                    objectName: "promotion"
                    Layout.fillWidth: true
                    implicitHeight: promoRow.implicitHeight + 16
                    color: "#3a2e14"
                    RowLayout {
                        id: promoRow
                        anchors.fill: parent
                        anchors.margins: 8
                        anchors.leftMargin: 16
                        Label {
                            text: modelData.you
                                ? qsTr("You are now a manager of %1: its previous manager's account was deleted, and its key was rotated.").arg(modelData.vault)
                                : qsTr("%1 is now a manager of %2: its previous manager's account was deleted.").arg(modelData.email).arg(modelData.vault)
                            wrapMode: Text.Wrap
                            color: "#f0c674"
                            Layout.fillWidth: true
                        }
                        Button { text: qsTr("Members"); flat: true; onClicked: root.openVault(modelData.vault_id) }
                        Button { text: qsTr("Dismiss"); flat: true; onClicked: backend.dismissPromotion(modelData.vault_id, modelData.seq) }
                    }
                }
            }

            // Avisos no topo, cada um com a ação sugerida.
            Repeater {
                model: root.problems
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: problemText.implicitHeight + 16
                    color: "#3a2e14"
                    Label {
                        id: problemText
                        anchors.fill: parent
                        anchors.margins: 8
                        anchors.leftMargin: 16
                        text: modelData
                        wrapMode: Text.Wrap
                        color: "#f0c674"
                    }
                }
            }

            StackLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                currentIndex: root.page === "settings" ? 1 : root.page === "integrity" ? 2 : root.page === "vault" ? 3 : root.page === "wifi" ? 4 : root.page === "data" ? 5 : root.page === "watchtower" ? 6 : 0

                RowLayout {
                    spacing: 0
                    // Coluna 2: busca e lista.
                    Rectangle {
                        Layout.preferredWidth: 320
                        Layout.fillHeight: true
                        color: "#18181c"
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 8
                            TextField {
                                id: search
                                objectName: "search"
                                placeholderText: qsTr("Search")
                                Layout.fillWidth: true
                                onTextChanged: backend.query = text
                                Keys.onDownPressed: { list.forceActiveFocus(); list.currentIndex = 0 }
                                Keys.onReturnPressed: { list.forceActiveFocus(); list.currentIndex = 0; list.open() }
                                // Sem seleção no campo, Ctrl+C copia a senha do item aberto.
                                Keys.onPressed: e => {
                                    if (e.matches(StandardKey.Copy) && selectedText === "") { backend.copy("password"); e.accepted = true }
                                }
                            }
                            ListView {
                                id: list
                                objectName: "itemList"
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                clip: true
                                model: backend.items
                                keyNavigationEnabled: true
                                highlightMoveDuration: 0
                                activeFocusOnTab: true
                                function open() {
                                    if (currentIndex >= 0 && currentIndex < count)
                                        backend.selectItem(backend.items[currentIndex].vault_id, backend.items[currentIndex].id)
                                }
                                delegate: ItemRow {
                                    width: ListView.view.width
                                    entry: modelData
                                    current: ListView.isCurrentItem
                                    onClicked: { list.currentIndex = index; list.open() }
                                }
                                Keys.onReturnPressed: open()
                                Keys.onEnterPressed: open()
                                Keys.onUpPressed: currentIndex <= 0 ? search.forceActiveFocus() : decrementCurrentIndex()
                                Label {
                                    anchors.centerIn: parent
                                    visible: list.count === 0
                                    text: backend.query !== "" ? qsTr("Nothing found") : qsTr("No items yet. Press Ctrl+N to add one.")
                                    opacity: 0.5
                                }
                            }
                        }
                    }
                    // Coluna 3: o item.
                    ItemDetail {
                        id: detail
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                    }
                }
                Loader { active: root.page === "settings"; sourceComponent: SettingsPage {} }
                Loader { active: root.page === "integrity"; sourceComponent: IntegrityPage {} }
                Loader { active: root.page === "vault"; sourceComponent: VaultPage { vaultId: root.pageVault } }
                Loader { active: root.page === "wifi"; sourceComponent: WifiPage {} }
                Loader { active: root.page === "data"; sourceComponent: DataPage {} }
                Loader {
                    active: root.page === "watchtower"
                    sourceComponent: WatchtowerPage { onFixItem: (vaultId, itemId) => root.fixItem(vaultId, itemId) }
                }
            }
        }
    }

    // Cofre novo: só o nome; o compartilhamento vem depois, na página dele.
    // Chave SSH: gerada ou importada pelo daemon, que guarda a chave privada.
    ThemedDialog {
        id: sshKeyDialog
        objectName: "sshKeyDialog"
        property string path: ""
        property bool needsPassphrase: false
        property string failure: ""
        function openFresh() {
            if (backend.vaultById(backend.currentVault).permission === "read") {
                toast.show(qsTr("You can only read this vault. Pick another vault for new items."), true)
                return
            }
            path = ""; needsPassphrase = false; failure = ""; sshTitle.text = ""; sshPassphrase.text = ""
            open()
            sshTitle.forceActiveFocus()
        }
        title: qsTr("New SSH key")
        ColumnLayout {
            width: sshKeyDialog.availableWidth
            spacing: 8
            TextField {
                id: sshTitle
                objectName: "sshTitle"
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Name (e.g. Notebook, GitHub)")
                Layout.fillWidth: true
            }
            Label { text: qsTr("Generate a new key"); font.bold: true; Layout.topMargin: 4 }
            RowLayout {
                Layout.fillWidth: true
                Button {
                    objectName: "generateEd25519"
                    text: qsTr("Ed25519 (recommended)")
                    highlighted: true
                    enabled: !backend.busy
                    onClicked: { sshKeyDialog.failure = ""; backend.generateSshKey(sshTitle.text, "ed25519") }
                }
                Button {
                    objectName: "generateRsa"
                    text: qsTr("RSA 4096")
                    flat: true
                    enabled: !backend.busy
                    onClicked: { sshKeyDialog.failure = ""; backend.generateSshKey(sshTitle.text, "rsa4096") }
                }
            }
            Label { text: qsTr("Or import an existing key"); font.bold: true; Layout.topMargin: 8 }
            Label {
                text: qsTr("The file is only read: it stays where it is, untouched. A key with a passphrase is decrypted here and saved without it, protected by your vault.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                opacity: 0.7
                font.pixelSize: 12
            }
            RowLayout {
                Layout.fillWidth: true
                Button {
                    objectName: "pickSshFile"
                    text: qsTr("Choose file…")
                    flat: true
                    enabled: !backend.busy
                    onClicked: backend.pickSshKeyFile()
                }
                Label {
                    text: sshKeyDialog.path
                    elide: Text.ElideMiddle
                    Layout.fillWidth: true
                    opacity: 0.8
                    font.family: "monospace"
                }
            }
            TextField {
                id: sshPassphrase
                objectName: "sshPassphrase"
                visible: sshKeyDialog.needsPassphrase
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Passphrase of the key file")
                echoMode: TextInput.Password
                Layout.fillWidth: true
                onAccepted: importButton.clicked()
            }
            Button {
                id: importButton
                objectName: "importSshKey"
                visible: sshKeyDialog.path !== ""
                text: qsTr("Import")
                highlighted: true
                enabled: !backend.busy && (!sshKeyDialog.needsPassphrase || sshPassphrase.text !== "")
                onClicked: { sshKeyDialog.failure = ""; backend.importSshKey(sshTitle.text, sshKeyDialog.path, sshPassphrase.text) }
            }
            BusyIndicator { running: backend.busy; visible: running; implicitWidth: 32; implicitHeight: 32 }
            Label {
                objectName: "sshFailure"
                visible: sshKeyDialog.failure !== ""
                text: sshKeyDialog.failure
                color: "#e05555"
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
        }
        standardButtons: Dialog.Cancel
        Connections {
            target: backend
            function onSshKeyFilePicked(p) { sshKeyDialog.path = p; sshKeyDialog.needsPassphrase = false }
            function onSshKeyFailed(message, needsPassphrase) {
                sshKeyDialog.needsPassphrase = needsPassphrase || sshKeyDialog.needsPassphrase
                sshKeyDialog.failure = needsPassphrase ? "" : message
                if (needsPassphrase) sshPassphrase.forceActiveFocus()
            }
            function onSshKeyCreated() { sshKeyDialog.close(); sshPassphrase.text = ""; toast.show(qsTr("SSH key saved.")) }
        }
    }

    ThemedDialog {
        id: newVaultDialog
        objectName: "newVaultDialog"
        title: qsTr("New vault")
        onOpened: { vaultName.text = ""; vaultName.forceActiveFocus() }
        ColumnLayout {
            width: newVaultDialog.availableWidth
            TextField {
                id: vaultName
                objectName: "vaultName"
                Material.containerStyle: Material.Filled
                placeholderText: qsTr("Name, like Family or Work")
                Layout.fillWidth: true
                onAccepted: newVaultDialog.accept()
            }
        }
        standardButtons: Dialog.Cancel | Dialog.Ok
        onAccepted: if (vaultName.text.trim() !== "") backend.createVault(vaultName.text.trim())
    }
    Connections {
        target: backend
        function onVaultCreated(id) { root.openVault(id) }
    }

    // Aceitar um cofre recebido: conferir a impressão digital de quem o criou.
    ThemedDialog {
        id: acceptDialog
        objectName: "acceptShareDialog"
        property var share: ({})
        width: Math.min(parent ? parent.width - 48 : 520, 520)
        title: qsTr("Vault shared by %1").arg(share.email || "")
        ColumnLayout {
            width: acceptDialog.availableWidth
            spacing: 12
            Label {
                text: qsTr("Ask %1 to read you their fingerprint from Settings › Sharing, in person or on a call. Accept only if it matches.").arg(acceptDialog.share.email || "")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
            Label {
                text: acceptDialog.share.fingerprint || ""
                font.family: "monospace"
                font.pixelSize: 15
                color: theme.accent
                wrapMode: Text.WrapAnywhere
                Layout.fillWidth: true
            }
        }
        footer: DialogButtonBox {
            background: null
            Button { text: qsTr("Not now"); flat: true; DialogButtonBox.buttonRole: DialogButtonBox.RejectRole }
            Button {
                objectName: "acceptShare"
                text: qsTr("They match, accept")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: backend.acceptShare(share.vault_id, share.fingerprint)
    }

    component SidebarEntry: ItemDelegate {
        property bool active: false
        Layout.fillWidth: true
        highlighted: active
        Material.roundedScale: theme.radius
    }

    component ItemRow: ItemDelegate {
        property var entry
        property bool current
        highlighted: current
        contentItem: ColumnLayout {
            spacing: 2
            RowLayout {
                Label { text: "★"; color: theme.accent; visible: entry.favorite === true }
                Label { text: entry.title; font.bold: true; elide: Text.ElideRight; Layout.fillWidth: true }
                Image {
                    visible: backend.vaultById(entry.vault_id).shared === true
                    source: "qrc:/icons/shared.svg"
                    sourceSize: Qt.size(14, 14)
                    opacity: 0.6
                    ToolTip.visible: sharedHover.hovered
                    ToolTip.text: qsTr("In the shared vault %1").arg(entry.vault)
                    HoverHandler { id: sharedHover }
                }
                Label {
                    visible: entry.pending === true
                    text: "●"
                    font.pixelSize: 10
                    color: "#d9a441"
                    ToolTip.visible: pendingHover.hovered
                    ToolTip.text: qsTr("Waiting to sync")
                    HoverHandler { id: pendingHover }
                }
            }
            Label {
                text: entry.username || entry.vault || ""
                opacity: 0.6
                font.pixelSize: 12
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
        }
    }
}
