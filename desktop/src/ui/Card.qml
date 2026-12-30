import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import "."

// Cartão: agrupa linhas (FieldRow, separadas por Hairline). No vidro, é um
// véu claro com luz no topo; no opaco, a camada `raised` do tema. `elevated` é
// o cartão que importa na tela (as credenciais do item): sobe uma camada, com
// sombra e mais luz. Um por tela; os outros ficam rentes ao fundo.
Item {
    id: root
    default property alias content: column.data
    property real cardRadius: Style.radius.card
    property alias spacing: column.spacing
    property bool elevated: false

    implicitWidth: column.implicitWidth
    implicitHeight: column.implicitHeight

    RectangularShadow {
        anchors.fill: parent
        visible: root.elevated
        radius: root.cardRadius
        blur: 32
        offset.y: 8
        color: Style.cardShadow
    }
    Rectangle {
        anchors.fill: parent
        radius: root.cardRadius
        color: Style.glass ? Style.veil(Style.cardAlpha + (root.elevated ? 0.03 : 0))
             : root.elevated ? Style.raised : Style.withAlpha(Style.raised, 0.72)
        border.width: 1
        border.color: Style.line
        clip: true

        Rectangle {
            visible: Style.glass
            x: root.cardRadius * 0.6
            y: 1
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, root.elevated ? 0.18 : 0.09)
        }

        ColumnLayout {
            id: column
            width: parent.width
            spacing: 0
        }
    }
}
