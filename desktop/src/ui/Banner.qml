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
    implicitHeight: row.implicitHeight + 20
    radius: Style.radius.control
    color: Style.withAlpha(tone, kind === "ok" ? 0.12 : 0.14)
    border.width: kind === "ok" ? 0 : 1
    border.color: Style.withAlpha(tone, 0.35)
    Accessible.role: Accessible.AlertMessage
    Accessible.name: label.text

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: 14
        anchors.rightMargin: 10
        anchors.topMargin: 10
        anchors.bottomMargin: 10
        spacing: 10
        Icon {
            name: root.iconName
            color: root.tone
            Layout.alignment: Qt.AlignTop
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
            spacing: 6
            visible: children.length > 0
        }
    }
}
