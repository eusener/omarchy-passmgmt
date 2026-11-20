import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import "."

// Entrada da barra lateral: ícone (ou amostra de cor de cofre), texto,
// contagem ou selo, e um espaço à direita para ações (`trailing`).
T.ItemDelegate {
    id: control
    property string iconName
    property color swatch: "transparent"
    property bool active: false
    property string count: ""
    property int badge: 0
    default property alias trailing: trail.data

    implicitHeight: 32
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + leftPadding + rightPadding)
    leftPadding: 10
    rightPadding: 10
    topPadding: 0
    bottomPadding: 0
    spacing: 10
    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    highlighted: active
    Layout.fillWidth: true
    Accessible.name: text + (count !== "" ? ", " + count : "") + (badge > 0 ? ", " + badge : "")

    contentItem: RowLayout {
        spacing: control.spacing
        Icon {
            visible: control.iconName !== ""
            name: control.iconName
            color: control.active ? Style.text : control.hovered ? Style.text : Style.muted
        }
        StatusDot {
            visible: control.iconName === "" && control.swatch.a > 0
            size: 14
            radius: 4
            color: control.swatch
        }
        Text {
            text: control.text
            font.pixelSize: Style.size.body
            font.weight: control.active ? Font.Medium : Font.Normal
            color: control.active || control.hovered ? Style.text : Style.muted
            elide: Text.ElideRight
            Layout.fillWidth: true
        }
        RowLayout {
            id: trail
            spacing: 6
            visible: children.length > 0
        }
        Text {
            visible: control.count !== "" && control.badge === 0
            text: control.count
            font.pixelSize: Style.size.small
            color: Style.muted
        }
        Rectangle {
            visible: control.badge > 0
            implicitWidth: Math.max(18, badgeText.implicitWidth + 10)
            implicitHeight: 18
            radius: 9
            color: Style.danger
            Text {
                id: badgeText
                anchors.centerIn: parent
                text: control.badge
                font.pixelSize: Style.size.caption
                font.weight: Font.DemiBold
                color: Style.accentFg
            }
        }
    }

    background: Rectangle {
        radius: Style.radius.control
        color: control.active ? "transparent" : control.hovered ? Style.veil(0.06) : "transparent"
        gradient: control.active ? activeGradient : null
        border.width: control.visualFocus ? 2 : control.active ? 1 : 0
        border.color: control.visualFocus ? Style.accent : Style.accLine
        Gradient {
            id: activeGradient
            GradientStop { position: 0; color: Style.accA }
            GradientStop { position: 1; color: Style.accB }
        }
        Rectangle {
            visible: control.active
            x: Style.radius.control * 0.6
            y: 1
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, 0.10)
        }
    }
}
