import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Busca flutuante: digite, escolha com as setas e copie com um atalho.
// A janela fecha logo depois de copiar; a área de transferência fica com o
// daemon, então o conteúdo continua lá.
Item {
    id: root
    function current() { return list.currentIndex >= 0 ? backend.items[list.currentIndex] : null }
    function copyField(field) {
        const it = current()
        if (!it) return
        pending = field
        backend.selectItem(it.vault_id, it.id)
    }
    property string pending: ""

    Connections {
        target: backend
        function onSelectedChanged() {
            if (pending !== "" && backend.selected.item) {
                backend.copy(pending)
                pending = ""
            }
        }
    }

    Shortcut { sequences: [StandardKey.Copy]; context: Qt.ApplicationShortcut; onActivated: copyField("password") }
    Shortcut { sequence: "Ctrl+Shift+C"; context: Qt.ApplicationShortcut; onActivated: copyField("username") }
    Shortcut { sequence: "Ctrl+Alt+C"; context: Qt.ApplicationShortcut; onActivated: copyField("totp") }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        SearchField {
            id: query
            objectName: "quickQuery"
            large: true
            shortcut: "Esc"
            placeholderText: qsTr("Search your vault")
            Layout.fillWidth: true
            Component.onCompleted: forceActiveFocus()
            onVisibleChanged: if (visible) forceActiveFocus()
            onTextChanged: { backend.query = text; list.currentIndex = 0 }
            Keys.onDownPressed: list.incrementCurrentIndex()
            Keys.onUpPressed: list.decrementCurrentIndex()
            Keys.onReturnPressed: copyField("password")
            // O campo de texto fica com o Ctrl+C mesmo sem seleção; sem nada
            // selecionado, ele copia a senha do resultado escolhido.
            Keys.onPressed: e => {
                if (e.matches(StandardKey.Copy) && selectedText === "") { copyField("password"); e.accepted = true }
            }
        }
        Hairline { fade: 0.12; Layout.fillWidth: true }

        Text {
            text: query.text !== "" ? qsTr("Results") : qsTr("All items")
            font.pixelSize: Style.size.caption
            font.weight: Font.Medium
            font.letterSpacing: Style.captionSpacing
            font.capitalization: Font.AllUppercase
            color: Style.faint
            leftPadding: 20
            topPadding: 16
            bottomPadding: 4
        }
        ListView {
            id: list
            objectName: "quickList"
            SmoothWheel { flickable: list }
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: 8
            Layout.rightMargin: 8
            Layout.bottomMargin: 8
            clip: true
            spacing: 2
            model: backend.items
            currentIndex: 0
            highlightMoveDuration: 0
            ScrollBar.vertical: GScrollBar {}
            delegate: ItemRow {
                required property var modelData
                required property int index
                width: ListView.view.width
                implicitHeight: 52
                topPadding: 9
                bottomPadding: 9
                leftPadding: 12
                rightPadding: 12
                itemId: modelData.id
                title: modelData.title || ""
                subtitle: modelData.detail || modelData.username || modelData.vault || ""
                current: ListView.isCurrentItem
                favorite: modelData.favorite === true
                shortcut: "Ctrl C"
                onClicked: { list.currentIndex = index; root.copyField("password") }
            }
            Text {
                anchors.centerIn: parent
                visible: list.count === 0
                text: query.text !== "" ? qsTr("Nothing found") : qsTr("No items yet.")
                font.pixelSize: Style.size.body
                color: Style.faint
            }
        }

        FooterBar {
            objectName: "quickFooter"
            horizontalPadding: 18
            Layout.fillWidth: true
            ShortcutHint { keys: "Ctrl C"; text: qsTr("password") }
            ShortcutHint { keys: "Ctrl ⇧ C"; text: qsTr("username") }
            ShortcutHint { keys: "Ctrl Alt C"; text: qsTr("2FA code") }
            Item { Layout.fillWidth: true }
            ShortcutHint { keys: "↑ ↓"; text: qsTr("navigate") }
        }
    }
}
