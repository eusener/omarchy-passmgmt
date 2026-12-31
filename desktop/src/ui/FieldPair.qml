import QtQuick
import QtQuick.Layouts
import "."

// Dois ou três campos curtos numa linha; abaixo de `minItemWidth` por campo,
// vira uma coluna. Os filhos dividem a largura pelo Layout.preferredWidth
// deles (com Layout.fillWidth).
GridLayout {
    id: root
    property int minItemWidth: 140
    // `shown` dos filhos que têm (FormField), senão a visibilidade.
    readonly property int count: {
        let n = 0
        for (let i = 0; i < children.length; i++) {
            const c = children[i]
            if (c.shown !== undefined ? c.shown : c.visible) n++
        }
        return n
    }
    readonly property bool shown: count > 0
    readonly property bool stacked: width > 0 && width < count * minItemWidth + (count - 1) * columnSpacing

    columns: stacked ? 1 : Math.max(1, count)
    columnSpacing: 0 // cada campo já tem 16 px de cada lado
    rowSpacing: 8
    Layout.fillWidth: true
}
