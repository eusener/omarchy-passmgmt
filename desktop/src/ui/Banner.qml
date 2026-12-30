import QtQuick
import QtQuick.Layouts
import "."

// Faixa de aviso com ícone, texto e ação opcional (`actions`).
// kind: "ok", "info", "warn" ou "danger".
Rectangle {
    id: root
    property string kind: "info"
    property alias text: label.text
    property string iconName: kind === "ok" ? "shield-check" : kind === "danger" ? "triangle-alert"
                            : kind === "warn" ? "circle-alert" : "info"
    property alias actions: actionRow.data
    readonly property color tone: kind === "ok" ? Style.ok : kind === "danger" ? Style.danger
                                : kind === "warn" ? Style.warn : Style.info

    Layout.fillWidth: true
    // Calculada aqui: escondida, a faixa não refaz o layout, e a altura de uma
    // ação que sumiu enquanto isso ficaria guardada.
    readonly property real actionHeight: {
        let h = 0
        for (const c of actionRow.children)
            if (c.visible) h = Math.max(h, c.implicitHeight)
        return h
    }
    implicitHeight: Math.max(16, label.implicitHeight, actionHeight) + 16
    radius: Style.radius.control
    color: Style.withAlpha(tone, kind === "ok" ? 0.12 : 0.14)
    border.width: kind === "ok" ? 0 : 1
    border.color: Style.withAlpha(tone, 0.35)
    Accessible.role: Accessible.AlertMessage
    Accessible.name: label.text

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 8
        anchors.topMargin: 8
        anchors.bottomMargin: 8
        spacing: 8
        Icon {
            name: root.iconName
            color: root.tone
            Layout.alignment: label.lineCount > 1 ? Qt.AlignTop : Qt.AlignVCenter
        }
        Text {
            id: label
            font.pixelSize: Style.size.small
            color: Style.text
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }
        RowLayout {
            id: actionRow
            spacing: 8
            visible: children.length > 0
            // Uma ação escondida ainda daria altura à linha e empurraria o texto
            // para baixo do centro.
            Layout.maximumHeight: root.actionHeight
        }
    }
}
