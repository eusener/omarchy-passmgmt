import QtQuick
import QtQuick.Layouts
import "."

// Linha de um cartão: rótulo pequeno, o valor (conteúdo padrão) e, à direita,
// `extras` (anel, revelar…), o atalho e as `actions` (copiar, abrir), nessa ordem.
Item {
    id: root
    property string label
    property string shortcut: ""
    default property alias content: valueColumn.data
    property alias actions: actionRow.data
    property alias extras: extraRow.data
    property int verticalPadding: 13
    property int horizontalPadding: 16

    Layout.fillWidth: true
    implicitWidth: row.implicitWidth + 2 * horizontalPadding
    implicitHeight: row.implicitHeight + 2 * verticalPadding

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: root.horizontalPadding
        anchors.rightMargin: root.horizontalPadding
        anchors.topMargin: root.verticalPadding
        anchors.bottomMargin: root.verticalPadding
        spacing: 12

        ColumnLayout {
            spacing: 3
            Layout.fillWidth: true
            Text {
                objectName: "fieldLabel"
                visible: root.label !== ""
                text: root.label
                font.pixelSize: Style.size.small
                color: Style.faint
                Layout.fillWidth: true
                elide: Text.ElideRight
            }
            ColumnLayout {
                id: valueColumn
                spacing: 6
                Layout.fillWidth: true
            }
        }
        RowLayout {
            id: extraRow
            spacing: 4
            visible: children.length > 0
        }
        Kbd {
            visible: root.shortcut !== ""
            text: root.shortcut
        }
        RowLayout {
            id: actionRow
            spacing: 4
            visible: children.length > 0
        }
    }
}
