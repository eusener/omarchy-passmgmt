import QtQuick
import QtQuick.Layouts
import QtTest
import "../../src/ui"

// Componentes base: carregam sem erro, recebem foco pelo Tab, respondem ao
// teclado e se espelham em idiomas da direita para a esquerda.
Item {
    id: scene
    width: 600
    height: 700

    property int navClicks: 0
    property int rowClicks: 0
    property int actionClicks: 0

    Column {
        id: ltr
        width: 300
        spacing: 4

        NavEntry {
            id: nav
            width: 232
            text: "Logins"
            iconName: "key-round"
            count: "71"
            onClicked: scene.navClicks++
        }
        ListView {
            id: list
            width: 340
            height: 104
            spacing: 2
            activeFocusOnTab: true
            keyNavigationEnabled: true
            model: [{ id: "i1", title: "GitHub", sub: "voce@exemplo.com" }, { id: "i2", title: "Banco", sub: "agência 0001" }]
            delegate: ItemRow {
                required property var modelData
                required property int index
                width: ListView.view.width
                itemId: modelData.id
                title: modelData.title
                subtitle: modelData.sub
                current: ListView.isCurrentItem
                warn: index === 0
                onClicked: scene.rowClicks++
            }
            Keys.onReturnPressed: scene.rowClicks++
        }
        Card {
            width: 400
            FieldRow {
                id: field
                label: "senha"
                shortcut: "Ctrl C"
                Text { text: "••••••••" }
                actions: IconButton {
                    id: copyButton
                    objectName: "copyButton"
                    iconName: "copy"
                    text: "Copiar senha"
                    onClicked: scene.actionClicks++
                }
            }
            Hairline { Layout.fillWidth: true }
        }
    }

    Column {
        id: rtl
        y: 300
        width: 400
        spacing: 4
        LayoutMirroring.enabled: true
        LayoutMirroring.childrenInherit: true

        NavEntry {
            id: navRtl
            width: 232
            text: "Logins"
            iconName: "key-round"
            count: "71"
        }
        ItemRow {
            id: rowRtl
            width: 340
            itemId: "i1"
            title: "GitHub"
            subtitle: "voce@exemplo.com"
        }
        FieldRow {
            id: fieldRtl
            width: 400
            label: "senha"
            Text { text: "••••" }
            actions: IconButton { iconName: "copy"; text: "Copiar" }
        }
    }

    // Os outros componentes, só para garantir que carregam.
    Row {
        y: 520
        spacing: 8
        Kbd { text: "Ctrl F" }
        Tag { text: "dev" }
        StatusDot {}
        Avatar { itemId: "x"; title: "Banco" }
        StrengthMeter { id: meter; score: 4; length: 20 }
        TotpRing { remaining: 18 }
        GButton { text: "Destravar"; variant: "primary"; large: true; shortcut: "Enter" }
        GButton { text: "Editar"; iconName: "pencil" }
        GSwitch { text: "Transparência"; checked: true }
        GCheckBox { text: "Usado" }
    }
    Row {
        y: 600
        spacing: 8
        SearchField { width: 200; placeholderText: "Buscar"; shortcut: "Ctrl F" }
        GTextField { width: 150; placeholderText: "Senha"; echoMode: TextInput.Password }
        GComboBox { model: ["Aberta", "WPA2", "WPA3"] }
        Banner { width: 200; kind: "ok"; text: "Nenhum problema" }
        FooterBar { width: 200; ShortcutHint { keys: "?"; text: "atalhos" } }
    }
    GMenu { id: menu; GMenuItem { text: "Login"; iconName: "key-round" } GMenuSeparator {} GMenuItem { text: "Cofre…" } }
    GDialog { id: dialog; title: "Descartar alterações?"; standardButtons: GDialog.Discard | GDialog.Cancel }

    function leftOf(a, b) {
        return a.mapToItem(scene, 0, 0).x < b.mapToItem(scene, 0, 0).x
    }
    function findText(item, text) {
        if (item.text === text && item.hasOwnProperty("font") && !item.hasOwnProperty("checkable"))
            return item
        for (let i = 0; i < item.children.length; ++i) {
            const found = findText(item.children[i], text)
            if (found) return found
        }
        return null
    }
    function findIcon(item) {
        if (item.hasOwnProperty("name") && item.hasOwnProperty("size") && item.hasOwnProperty("color") && item.visible && item.name !== "")
            return item
        for (let i = 0; i < item.children.length; ++i) {
            const found = findIcon(item.children[i])
            if (found) return found
        }
        return null
    }

    TestCase {
        name: "Components"
        when: windowShown

        function test_tabMovesThroughTheControls() {
            nav.forceActiveFocus()
            verify(nav.activeFocus)
            keyClick(Qt.Key_Tab)
            verify(list.activeFocus, "the item list takes focus after NavEntry")
            keyClick(Qt.Key_Down)
            compare(list.currentIndex, 1, "arrows move between rows")
            keyClick(Qt.Key_Tab)
            verify(copyButton.activeFocus, "the FieldRow action takes focus after the list, not each row")
        }

        function test_keyboardActivates() {
            scene.navClicks = 0
            scene.rowClicks = 0
            scene.actionClicks = 0
            nav.forceActiveFocus()
            keyClick(Qt.Key_Space)
            compare(scene.navClicks, 1)
            list.forceActiveFocus()
            keyClick(Qt.Key_Return)
            compare(scene.rowClicks, 1)
            copyButton.forceActiveFocus()
            keyClick(Qt.Key_Space)
            compare(scene.actionClicks, 1)
        }

        function test_focusIsVisible() {
            nav.forceActiveFocus()
            keyClick(Qt.Key_Tab)
            verify(nav.background.border.width === 1 || nav.background.border.width === 0)
            list.currentIndex = 0
            const current = list.itemAtIndex(0)
            verify(current.focused)
            compare(current.background.border.width, 2)
            list.focus = false
            nav.forceActiveFocus()
            verify(!current.focused)
            compare(current.background.border.width, 1)
            keyClick(Qt.Key_Tab)
            keyClick(Qt.Key_Backtab)
            verify(nav.visualFocus)
            compare(nav.background.border.width, 2)
        }

        function test_mirroredInRightToLeft() {
            // Da esquerda para a direita, o ícone vem antes do texto; espelhado, depois.
            verify(leftOf(findIcon(nav), findText(nav, "Logins")))
            verify(!leftOf(findIcon(navRtl), findText(navRtl, "Logins")))
            const row = list.itemAtIndex(0)
            const avatar = row.contentItem.children[0], avatarRtl = rowRtl.contentItem.children[0]
            verify(leftOf(avatar, findText(row, "GitHub")))
            verify(!leftOf(avatarRtl, findText(rowRtl, "GitHub")))
            verify(leftOf(findText(field, "senha"), copyButton))
            const copyRtl = fieldRtl.actions[0]
            verify(!leftOf(findText(fieldRtl, "senha"), copyRtl))
        }

        function test_strengthLabel() {
            verify(meter.label.startsWith("Strong · 20 character"), meter.label)
            meter.score = 0
            compare(meter.filled, 1)
            meter.score = -1
            verify(!meter.visible)
        }

        function test_menuAndDialogOpen() {
            menu.popup(10, 10)
            tryVerify(() => menu.opened)
            menu.close()
            dialog.open()
            tryVerify(() => dialog.opened)
            verify(dialog.footer.count === 2)
            dialog.close()
        }
    }
}
