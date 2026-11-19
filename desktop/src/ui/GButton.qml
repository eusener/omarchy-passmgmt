import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Templates as T
import "."

// Botão. Variantes: "primary" (degradê do destaque, com brilho), "secondary"
// (vidro claro com contorno), "ghost" (só texto) e "danger" (texto vermelho).
// `large` é o tamanho do desbloqueio (44 px, raio 14). `shortcut` aparece ao
// lado do texto, apagado.
T.Button {
    id: control
    property string variant: highlighted ? "primary" : flat ? "ghost" : "secondary"
    property string iconName
    property bool large: false
    // Pequeno: 30 px e texto 12, para ações em linhas de lista.
    property bool small: false
    property string shortcut: ""

    readonly property bool _primary: variant === "primary"
    readonly property color _fg: _primary ? Style.accentFg
                                : variant === "danger" ? Style.danger
                                : variant === "ghost" && !hovered ? Style.muted : Style.text

    implicitHeight: large ? 44 : small ? 30 : 34
    implicitWidth: Math.max(implicitBackgroundWidth, implicitContentWidth + leftPadding + rightPadding)
    leftPadding: variant === "ghost" || variant === "danger" ? 10 : small ? 12 : 14
    rightPadding: leftPadding
    topPadding: 0
    bottomPadding: 0
    spacing: 8
    hoverEnabled: true
    opacity: enabled ? 1 : 0.45
    font.family: Style.sans
    font.pixelSize: large ? Style.size.strong : small ? Style.size.small : Style.size.body
    font.weight: _primary ? Font.DemiBold : Font.Medium
    Accessible.name: text

    contentItem: RowLayout {
        spacing: control.spacing
        Item { Layout.fillWidth: true }
        Icon {
            visible: control.iconName !== ""
            name: control.iconName
            size: 15
            color: control._fg
        }
        Text {
            visible: control.text !== ""
            text: control.text
            font: control.font
            color: control._fg
            elide: Text.ElideRight
        }
        Text {
            visible: control.shortcut !== ""
            text: control.shortcut
            font.family: Style.mono
            font.pixelSize: Style.size.caption
            color: control._fg
            opacity: 0.65
        }
        Item { Layout.fillWidth: true }
    }

    background: Item {
        Rectangle {
            id: bg
            anchors.fill: parent
            radius: control.large ? Style.radius.card : Style.radius.control
            visible: control.variant !== "ghost" && control.variant !== "danger" || control.hovered || control.visualFocus
            color: control._primary ? Style.accent
                 : control.variant === "secondary" ? Style.veil(control.hovered ? 0.11 : 0.07)
                 : Style.veil(0.08)
            gradient: control._primary && Style.glass ? primaryGradient : null
            border.width: control.visualFocus ? 2 : control.variant === "secondary" ? 1 : 0
            border.color: control.visualFocus ? (control._primary ? Style.text : Style.accent) : Style.line
            Gradient {
                id: primaryGradient
                GradientStop { position: 0; color: control.down ? Style.accent : Style.accentHi }
                GradientStop { position: 1; color: Style.accent }
            }
            // Brilho e degradê só no vidro; no recuo opaco, o botão é liso.
            layer.enabled: control._primary && control.enabled && Style.glass
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: Style.accGlow
                shadowBlur: control.large ? 0.9 : 0.6
                blurMax: 32
                shadowVerticalOffset: control.large ? 8 : 6
                shadowHorizontalOffset: 0
            }
            Rectangle {
                visible: Style.glass && (control.variant === "secondary" || control._primary)
                x: parent.radius * 0.6
                y: 1
                width: parent.width - 2 * x
                height: 1
                color: Qt.rgba(1, 1, 1, control._primary ? 0.45 : 0.10)
            }
        }
    }
}
