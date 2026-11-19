import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import "ui"

// Três colunas, como no 1Password: cofres, lista de itens e o item. As
// configurações e a integridade ocupam as duas colunas da direita.
Item {
    id: root
    property alias item: detail
    property string page: "items"
    // Cofre aberto na página de membros.
    property string pageVault: ""

    // Total de itens de todos os cofres (contagens por cofre vêm do daemon).
    readonly property int totalItems: backend.vaults.reduce((n, v) => n + (v.items || 0), 0)
    readonly property var kindNames: ({
        login: qsTr("Login"), card: qsTr("Card"), identity: qsTr("Identity"), wifi_network: qsTr("Wi-Fi network"),
        ssh_key: qsTr("SSH key"), passkey: qsTr("Passkey"), secure_note: qsTr("Secure note"), document: qsTr("Document")
    })
    readonly property var categories: [
        { kind: "login", icon: "key-round", name: qsTr("Logins") },
        { kind: "card", icon: "credit-card", name: qsTr("Cards") },
        { kind: "secure_note", icon: "file-text", name: qsTr("Secure notes") },
        { kind: "identity", icon: "user", name: qsTr("Identities") },
        { kind: "wifi_network", icon: "wifi", name: qsTr("Wi-Fi networks") },
        { kind: "ssh_key", icon: "terminal", name: qsTr("SSH keys") }
    ]
    // Título do grupo da lista: o filtro ou o cofre escolhido.
    readonly property string listCaption: {
        const cat = categories.find(c => c.kind === backend.filter)
        if (cat) return cat.name
        if (backend.filter === "favorites") return qsTr("Favorites")
        if (backend.currentVault !== "") return backend.vaultById(backend.currentVault).name || ""
        return qsTr("All items")
    }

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
        if (backend.swapOnDisk)
            list.push(qsTr("Swap on disk is active: keys may reach the disk. Prefer zram or encrypted swap."))
        if (backend.missingTools.indexOf("wl-copy") >= 0)
            list.push(qsTr("wl-copy is missing, so passwords can't be copied. Install the wl-clipboard package."))
        return list
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Coluna 1: filtros, cofres, categorias, segurança, ferramentas e status de sync.
        Rectangle {
            id: sidebar
            Layout.preferredWidth: Style.sidebarWidth
            Layout.fillHeight: true
            color: Style.glass ? Style.shade(0.16) : Style.side
            Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Style.line }

            ColumnLayout {
                anchors.fill: parent
                anchors.topMargin: 14
                anchors.bottomMargin: 10
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 18

                RowLayout {
                    spacing: 10
                    Layout.leftMargin: 6
                    Layout.rightMargin: 4
                    Layout.preferredHeight: 36
                    Rectangle {
                        implicitWidth: 28
                        implicitHeight: 28
                        radius: Style.radius.logo
                        gradient: Gradient {
                            GradientStop { position: 0; color: Style.accentHi }
                            GradientStop { position: 1; color: Style.accent }
                        }
                        Icon { anchors.centerIn: parent; name: "key-round"; size: 15; color: Style.accentFg }
                    }
                    Text {
                        text: "omapasswd"
                        font.pixelSize: Style.size.brand
                        font.weight: Font.DemiBold
                        color: Style.text
                        Layout.fillWidth: true
                    }
                    IconButton {
                        objectName: "newButton"
                        iconName: "plus"
                        iconSize: 18
                        text: qsTr("New item (Ctrl+N)")
                        onClicked: newMenu.popup(this, 0, height + 4)
                        GMenu {
                            id: newMenu
                            GMenuItem { iconName: "key-round"; text: qsTr("Login"); onTriggered: root.newItem("login") }
                            GMenuItem { iconName: "file-text"; text: qsTr("Secure note"); onTriggered: root.newItem("secure_note") }
                            GMenuItem { iconName: "credit-card"; text: qsTr("Card"); onTriggered: root.newItem("card") }
                            GMenuItem { iconName: "user"; text: qsTr("Identity"); onTriggered: root.newItem("identity") }
                            GMenuItem { iconName: "wifi"; text: qsTr("Wi-Fi network"); onTriggered: root.newItem("wifi_network") }
                            GMenuItem { objectName: "newSshKey"; iconName: "terminal"; text: qsTr("SSH key…"); onTriggered: sshKeyDialog.openFresh() }
                            GMenuSeparator {}
                            GMenuItem { objectName: "newVault"; iconName: "vault"; text: qsTr("Vault…"); onTriggered: newVaultDialog.open() }
                        }
                    }
                }

                // Os grupos rolam; a marca e o rodapé ficam fixos.
                Flickable {
                    id: navScroll
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentHeight: groups.implicitHeight
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    ScrollBar.vertical: GScrollBar {}

                    ColumnLayout {
                        id: groups
                        width: navScroll.width
                        spacing: 18

                        ColumnLayout {
                            spacing: 2
                            Layout.fillWidth: true
                            NavEntry {
                                objectName: "navAll"
                                iconName: "layout-grid"
                                text: qsTr("All items")
                                count: root.totalItems
                                active: root.page === "items" && backend.currentVault === "" && backend.filter === "all"
                                onClicked: { root.page = "items"; backend.filter = "all"; backend.selectVault("") }
                            }
                            NavEntry {
                                objectName: "navFavorites"
                                iconName: "star"
                                text: qsTr("Favorites")
                                count: backend.counts.favorites || 0
                                active: root.page === "items" && backend.filter === "favorites"
                                onClicked: { root.page = "items"; backend.filter = "favorites" }
                            }
                        }

                        ColumnLayout {
                            spacing: 2
                            Layout.fillWidth: true
                            SidebarCaption { text: qsTr("Vaults") }
                            Repeater {
                                model: backend.vaults
                                NavEntry {
                                    id: entry
                                    objectName: "vault_" + modelData.name
                                    swatch: Style.avatarColor(modelData.vault_id)
                                    text: modelData.name
                                    count: modelData.items !== undefined ? modelData.items : ""
                                    active: (root.page === "items" && backend.currentVault === modelData.vault_id)
                                        || (root.page === "vault" && root.pageVault === modelData.vault_id)
                                    onClicked: { root.page = "items"; backend.selectVault(modelData.vault_id) }
                                    // Compartilhado: ícone de pessoas, sempre. Em qualquer cofre, ele abre os membros.
                                    IconButton {
                                        objectName: "members_" + modelData.name
                                        implicitWidth: 22
                                        implicitHeight: 22
                                        iconName: "users"
                                        iconSize: 14
                                        visible: modelData.shared === true || entry.hovered || entry.active
                                        opacity: modelData.shared === true ? 1 : 0.6
                                        text: modelData.shared === true ? qsTr("Shared vault: members") : qsTr("Share this vault")
                                        onClicked: root.openVault(modelData.vault_id)
                                    }
                                }
                            }
                        }

                        ColumnLayout {
                            spacing: 2
                            Layout.fillWidth: true
                            SidebarCaption { text: qsTr("Categories") }
                            Repeater {
                                model: root.categories
                                NavEntry {
                                    objectName: "filter_" + modelData.kind
                                    iconName: modelData.icon
                                    text: modelData.name
                                    count: backend.counts[modelData.kind] || 0
                                    active: root.page === "items" && backend.filter === modelData.kind
                                    onClicked: { root.page = "items"; backend.filter = modelData.kind }
                                }
                            }
                        }

                        ColumnLayout {
                            spacing: 2
                            Layout.fillWidth: true
                            SidebarCaption { text: qsTr("Security") }
                            NavEntry {
                                objectName: "navWatchtower"
                                readonly property int alerts: (backend.watchtower.breached || []).length
                                iconName: "shield"
                                text: qsTr("Watchtower")
                                badge: alerts
                                active: root.page === "watchtower"
                                onClicked: root.page = "watchtower"
                            }
                            NavEntry {
                                objectName: "navIntegrity"
                                iconName: "fingerprint"
                                text: qsTr("Integrity")
                                active: root.page === "integrity"
                                onClicked: root.page = "integrity"
                            }
                        }

                        ColumnLayout {
                            spacing: 2
                            Layout.fillWidth: true
                            SidebarCaption { text: qsTr("Tools") }
                            NavEntry {
                                objectName: "navTrash"
                                iconName: "trash"
                                text: qsTr("Trash")
                                onClicked: { root.page = "items"; backend.loadTrash(); detail.showTrash() }
                            }
                            NavEntry {
                                objectName: "navData"
                                iconName: "archive"
                                text: qsTr("Import & backup")
                                active: root.page === "data"
                                onClicked: root.page = "data"
                            }
                            NavEntry {
                                objectName: "navWifi"
                                iconName: "wifi"
                                text: qsTr("Wi-Fi")
                                active: root.page === "wifi"
                                onClicked: root.page = "wifi"
                            }
                        }
                    }
                }

                RowLayout {
                    spacing: 8
                    Layout.leftMargin: 10
                    Layout.rightMargin: 6
                    StatusDot {
                        color: backend.syncState === "idle" || backend.syncState === "syncing" ? Style.ok : Style.danger
                    }
                    Text {
                        objectName: "syncStatus"
                        text: backend.syncState === "syncing" ? qsTr("Syncing…")
                            : backend.syncState === "offline" ? qsTr("Offline")
                            : backend.syncState === "error" ? qsTr("Sync error")
                            : backend.syncState === "outdated" ? qsTr("Update needed")
                            : backend.lastSync > 0 ? qsTr("Synced at %1").arg(new Date(backend.lastSync).toLocaleTimeString(Qt.locale(), Locale.ShortFormat))
                            : qsTr("Not synced yet")
                        font.pixelSize: Style.size.small
                        color: Style.muted
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    IconButton {
                        objectName: "navSettings"
                        iconName: "sliders-horizontal"
                        text: qsTr("Settings (Ctrl+,)")
                        checked: root.page === "settings"
                        onClicked: root.page = "settings"
                    }
                    IconButton {
                        objectName: "lockButton"
                        iconName: "lock"
                        text: qsTr("Lock (Ctrl+L)")
                        onClicked: backend.lock()
                    }
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Avisos no topo: cofres recebidos à espera de conferência, promoções
            // em cofres órfãos e problemas, cada um com a ação sugerida.
            ColumnLayout {
                spacing: 8
                visible: backend.pendingShares.length + backend.promotions.length + root.problems.length > 0
                Layout.fillWidth: true
                Layout.margins: 12
                Layout.bottomMargin: 0
                Repeater {
                    model: backend.pendingShares
                    Banner {
                        objectName: "pendingShare"
                        kind: modelData.key_changed ? "danger" : "info"
                        iconName: "users"
                        text: modelData.key_changed
                            ? qsTr("%1 shared a vault with you, but their key changed since you last checked it. Confirm with them before accepting.").arg(modelData.email)
                            : qsTr("%1 shared a vault with you. Check their fingerprint to see it.").arg(modelData.email)
                        actions: GButton {
                            objectName: "reviewShare"
                            text: qsTr("Review")
                            enabled: !modelData.key_changed
                            onClicked: { acceptDialog.share = modelData; acceptDialog.open() }
                        }
                    }
                }
                Repeater {
                    model: backend.promotions
                    Banner {
                        objectName: "promotion"
                        kind: "warn"
                        text: modelData.you
                            ? qsTr("You are now a manager of %1: its previous manager's account was deleted, and its key was rotated.").arg(modelData.vault)
                            : qsTr("%1 is now a manager of %2: its previous manager's account was deleted.").arg(modelData.email).arg(modelData.vault)
                        actions: [
                            GButton { text: qsTr("Members"); variant: "ghost"; onClicked: root.openVault(modelData.vault_id) },
                            GButton { text: qsTr("Dismiss"); variant: "ghost"; onClicked: backend.dismissPromotion(modelData.vault_id, modelData.seq) }
                        ]
                    }
                }
                Repeater {
                    model: root.problems
                    Banner { kind: "warn"; text: modelData }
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
                        Layout.preferredWidth: Style.listWidth
                        Layout.fillHeight: true
                        color: Style.glass ? "transparent" : Style.list
                        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Style.line }
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.rightMargin: 1
                            spacing: 0
                            SearchField {
                                id: search
                                objectName: "search"
                                placeholderText: backend.currentVault !== ""
                                    ? qsTr("Search in %1").arg(backend.vaultById(backend.currentVault).name || "")
                                    : qsTr("Search all items")
                                shortcut: "Ctrl F"
                                Layout.fillWidth: true
                                Layout.margins: 12
                                Layout.topMargin: 14
                                Layout.bottomMargin: 10
                                onTextChanged: backend.query = text
                                Keys.onDownPressed: { list.forceActiveFocus(); list.currentIndex = 0 }
                                Keys.onReturnPressed: { list.forceActiveFocus(); list.currentIndex = 0; list.open() }
                                // Sem seleção no campo, Ctrl+C copia a senha do item aberto.
                                Keys.onPressed: e => {
                                    if (e.matches(StandardKey.Copy) && selectedText === "") { backend.copy("password"); e.accepted = true }
                                }
                            }
                            SidebarCaption {
                                objectName: "listCaption"
                                text: root.listCaption
                                topPadding: 4
                                Layout.leftMargin: 12
                                Layout.bottomMargin: 6
                            }
                            ListView {
                                id: list
                                objectName: "itemList"
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                Layout.leftMargin: 8
                                Layout.rightMargin: 8
                                clip: true
                                spacing: 2
                                model: backend.items
                                keyNavigationEnabled: true
                                highlightMoveDuration: 0
                                activeFocusOnTab: true
                                ScrollBar.vertical: GScrollBar {}
                                function open() {
                                    if (currentIndex >= 0 && currentIndex < count)
                                        backend.selectItem(backend.items[currentIndex].vault_id, backend.items[currentIndex].id)
                                }
                                delegate: ItemRow {
                                    required property var modelData
                                    required property int index
                                    readonly property var vault: backend.vaultById(modelData.vault_id)
                                    readonly property string problem: (backend.watchtower, backend.watchtowerFor(modelData.vault_id, modelData.id).kind || "")
                                    width: ListView.view.width
                                    itemId: modelData.id
                                    title: modelData.title || ""
                                    subtitle: modelData.detail || modelData.username || root.kindNames[modelData.kind] || ""
                                    current: ListView.isCurrentItem
                                    favorite: modelData.favorite === true
                                    shared: vault.shared === true
                                    sharedTip: qsTr("In the shared vault %1").arg(modelData.vault || "")
                                    pending: modelData.pending === true
                                    warn: problem === "breached" || problem === "reused" || problem === "weak"
                                    onClicked: { list.currentIndex = index; list.open() }
                                }
                                Keys.onReturnPressed: open()
                                Keys.onEnterPressed: open()
                                Keys.onUpPressed: currentIndex <= 0 ? search.forceActiveFocus() : decrementCurrentIndex()

                                // Lista vazia: o porquê e, numa categoria, a ação de criar.
                                ColumnLayout {
                                    anchors.centerIn: parent
                                    width: parent.width - 32
                                    visible: list.count === 0
                                    spacing: 12
                                    Text {
                                        objectName: "emptyList"
                                        text: backend.query !== "" ? qsTr("Nothing found")
                                            : backend.filter === "favorites" ? qsTr("No favorites yet. Mark an item with the star while editing it.")
                                            : root.categories.some(c => c.kind === backend.filter) ? qsTr("Nothing in %1 yet.").arg(root.listCaption)
                                            : qsTr("No items yet. Press Ctrl+N to add one.")
                                        font.pixelSize: Style.size.body
                                        color: Style.muted
                                        wrapMode: Text.Wrap
                                        horizontalAlignment: Text.AlignHCenter
                                        Layout.fillWidth: true
                                    }
                                    GButton {
                                        objectName: "emptyListCreate"
                                        visible: backend.query === "" && root.categories.some(c => c.kind === backend.filter)
                                        iconName: "plus"
                                        text: backend.filter === "ssh_key" ? qsTr("New SSH key") : qsTr("Add item")
                                        Layout.alignment: Qt.AlignHCenter
                                        onClicked: backend.filter === "ssh_key" ? sshKeyDialog.openFresh() : root.newItem(backend.filter)
                                    }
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

    component SidebarCaption: Text {
        font.pixelSize: Style.size.caption
        font.weight: Font.Medium
        font.letterSpacing: Style.captionSpacing
        font.capitalization: Font.AllUppercase
        color: Style.faint
        leftPadding: 10
        Layout.bottomMargin: 4
        elide: Text.ElideRight
        Layout.fillWidth: true
    }
}
