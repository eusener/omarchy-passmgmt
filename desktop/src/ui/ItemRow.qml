import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import "."

// Linha da lista de itens: avatar, título, subtítulo e marcas (favorito,
// cofre compartilhado, aguardando sync, aviso da Watchtower, atalho). Quem
// recebe o foco é a ListView; a linha atual mostra o anel quando ela tem foco
// (`focused`), e as setas andam entre as linhas.
T.ItemDelegate {
    id: control
    property string itemId
    property string title
    property string subtitle
    property bool current: false
    property bool favorite: false
    property bool shared: false
    property bool pending: false
    property bool warn: false
    property string shortcut: ""
    property string sharedTip: ""
    property bool focused: ListView.view ? ListView.view.activeFocus && current : false

    implicitHeight: 50
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + leftPadding + rightPadding)
    leftPadding: 10
    rightPadding: 10
    topPadding: 8
    bottomPadding: 8
    spacing: 12
    hoverEnabled: true
    focusPolicy: Qt.NoFocus
    highlighted: current
    text: title
    Accessible.name: title + (subtitle !== "" ? ", " + subtitle : "")

    contentItem: RowLayout {
        spacing: control.spacing
        Avatar {
            itemId: control.itemId
            title: control.title
            glow: control.current && Style.glass
        }
        ColumnLayout {
            spacing: 2
            Layout.fillWidth: true
            RowLayout {
                spacing: 6
                Layout.fillWidth: true
                Text {
                    text: control.title
                    font.pixelSize: Style.size.strong
                    font.weight: Font.Medium
                    color: Style.text
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Icon {
                    visible: control.favorite
                    name: "star"
                    size: 12
                    color: Style.accent
                }
                Icon {
                    id: sharedIcon
                    visible: control.shared
                    name: "users"
                    size: 12
                    color: Style.faint
                    HoverHandler { id: sharedHover }
                    GToolTip { visible: sharedHover.hovered && control.sharedTip !== ""; text: control.sharedTip }
                }
            }
            Text {
                visible: text !== ""
                text: control.subtitle
                font.pixelSize: Style.size.small
                color: Style.muted
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
        }
        Icon {
            objectName: "pendingMark"
            visible: control.pending
            name: "clock"
            size: 12
            color: Style.warn
            HoverHandler { id: pendingHover }
            GToolTip { visible: pendingHover.hovered; text: qsTr("Waiting to sync") }
        }
        StatusDot {
            visible: control.warn
            size: 7
            color: Style.warn
        }
        Kbd {
            visible: control.shortcut !== "" && control.current
            text: control.shortcut
        }
    }

    background: Rectangle {
        radius: Style.radius.row
        color: control.current ? "transparent" : control.hovered ? Style.veil(0.05) : "transparent"
        gradient: control.current ? activeGradient : null
        border.width: control.focused ? 2 : control.current ? 1 : 0
        border.color: control.focused ? Style.accent : Style.accLine
        Gradient {
            id: activeGradient
            GradientStop { position: 0; color: Style.accA }
            GradientStop { position: 1; color: Style.accB }
        }
        Rectangle {
            visible: control.current
            x: Style.radius.row * 0.6
            y: 1
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, 0.10)
        }
    }
}
