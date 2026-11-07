import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Busca flutuante: digite, escolha com as setas e copie com um atalho.
// A janela fecha logo depois de copiar; a área de transferência fica com o
// daemon, então o conteúdo continua lá.
Item {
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
        anchors.margins: 16
        spacing: 8
        TextField {
            id: query
            objectName: "quickQuery"
            placeholderText: qsTr("Search your vault")
            font.pixelSize: 18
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
        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: backend.items
            currentIndex: 0
            highlightMoveDuration: 0
            delegate: ItemDelegate {
                width: ListView.view.width
                highlighted: ListView.isCurrentItem
                text: modelData.title + (modelData.username ? "  ·  " + modelData.username : "")
                onClicked: { list.currentIndex = index; copyField("password") }
            }
        }
        Label {
            text: qsTr("Enter or Ctrl+C: password · Ctrl+Shift+C: username · Ctrl+Alt+C: 2FA code · Esc: close")
            opacity: 0.5
            font.pixelSize: 12
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
    }
}
