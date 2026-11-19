import QtQuick
import QtQuick.Layouts
import "."

// Uma linha de FormSection: um campo ou um FieldPair. Aparece quando algum
// filho tem `shown` (ou é visível, para filhos sem essa propriedade); o
// separador do topo some na primeira linha visível da seção.
ColumnLayout {
    id: root
    default property alias content: holder.data
    property bool first: false
    readonly property bool shown: {
        for (let i = 0; i < holder.children.length; i++) {
            const c = holder.children[i]
            if (c.shown !== undefined ? c.shown : c.visible) return true
        }
        return false
    }
    visible: shown
    spacing: 0
    Layout.fillWidth: true

    Hairline { visible: !root.first; Layout.fillWidth: true }
    ColumnLayout {
        id: holder
        spacing: 0
        Layout.fillWidth: true
    }
}
