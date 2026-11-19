import QtQuick
import QtQuick.Layouts
import "."

// Seção de formulário: um Card com título opcional e linhas (FormLine). Some
// quando nenhuma linha tem conteúdo; o separador só aparece entre linhas
// visíveis.
ColumnLayout {
    id: root
    property string title
    default property alias lines: card.content
    readonly property bool shown: {
        const kids = card.content
        for (let i = 0; i < kids.length; i++)
            if (kids[i].shown) return true
        return false
    }
    visible: shown
    spacing: 8
    Layout.fillWidth: true

    // Marca a primeira linha visível (sem separador acima).
    function relayout() {
        let seen = false
        const kids = card.content
        for (let i = 0; i < kids.length; i++) {
            const k = kids[i]
            if (k.first === undefined) continue
            k.first = !seen && k.shown
            if (k.shown) seen = true
        }
    }
    Component.onCompleted: {
        const kids = card.content
        for (let i = 0; i < kids.length; i++)
            if (kids[i].shownChanged) kids[i].shownChanged.connect(() => Qt.callLater(root.relayout))
        relayout()
    }

    Text {
        visible: root.title !== ""
        text: root.title.toUpperCase()
        font.pixelSize: Style.size.caption
        font.weight: Font.DemiBold
        font.letterSpacing: 1
        color: Style.faint
        Layout.leftMargin: 4
    }
    Card {
        id: card
        Layout.fillWidth: true
    }
}
