import QtQuick
import QtQuick.Layouts
import "."

// Cartão: agrupa linhas (FieldRow, separadas por Hairline). No vidro, é um
// véu claro com luz no topo; no opaco, a camada `raised` do tema.
Rectangle {
    id: root
    default property alias content: column.data
    property real cardRadius: Style.radius.card
    property alias spacing: column.spacing

    implicitWidth: column.implicitWidth
    implicitHeight: column.implicitHeight
    radius: cardRadius
    color: Style.glass ? Style.veil(Style.cardAlpha) : Style.raised
    border.width: 1
    border.color: Style.line
    clip: true

    Rectangle {
        visible: Style.glass
        x: root.radius * 0.6
        y: 1
        width: parent.width - 2 * x
        height: 1
        color: Qt.rgba(1, 1, 1, 0.09)
    }

    ColumnLayout {
        id: column
        width: parent.width
        spacing: 0
    }
}
