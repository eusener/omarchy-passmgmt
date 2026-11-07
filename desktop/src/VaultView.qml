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

    function requestQuit() { detail.requestQuit() }
    function newItem(kind) { page = "items"; detail.startNew(kind) }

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
                        text: modelData.name
                        active: root.page === "items" && backend.currentVault === modelData.vault_id
                        onClicked: { root.page = "items"; backend.selectVault(modelData.vault_id) }
                    }
                }
                Item { Layout.fillHeight: true }
                SidebarEntry { text: qsTr("Trash"); onClicked: { root.page = "items"; backend.loadTrash(); detail.showTrash() } }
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
                currentIndex: root.page === "settings" ? 1 : root.page === "integrity" ? 2 : 0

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
            }
        }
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
