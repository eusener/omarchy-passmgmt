import QtQuick
import "."

// Painel de vidro: tinta em degradê, contorno de 1 px, linha de luz no topo e,
// opcionalmente, brilho, borda especular e granulado (ui/shaders/glass.frag).
// As cores entram sem pré-multiplicar. No recuo opaco (`opaque`), a tinta vira
// `opaqueColor` sólida, mantendo contorno e linha de luz. Sem GPU (renderizador
// por software, que não roda shaders), o mesmo desenho sai de Rectangles.
Item {
    id: root

    property real radius: Style.radius.card
    property color topColor: Style.veil(0.10)
    property color bottomColor: Style.veil(0.04)
    property color lineColor: Style.veil(0.12)
    property color lightColor: "white"
    property real highlight: Style.dark ? 0.22 : 0.6
    property real sheen: 0
    property real rim: 0
    property real grain: 0
    property bool opaque: !Style.glass
    property color opaqueColor: Style.detail

    readonly property color _top: opaque ? opaqueColor : topColor
    readonly property color _bottom: opaque ? opaqueColor : bottomColor
    readonly property bool _software: GraphicsInfo.api === GraphicsInfo.Software

    function _v(c) { return Qt.vector4d(c.r, c.g, c.b, c.a) }

    ShaderEffect {
        anchors.fill: parent
        visible: !root._software
        fragmentShader: Qt.resolvedUrl("shaders/glass.frag.qsb")
        property size itemSize: Qt.size(width, height)
        property real radius: root.radius
        property vector4d topColor: root._v(root._top)
        property vector4d bottomColor: root._v(root._bottom)
        property vector4d lineColor: root._v(root.lineColor)
        property vector4d lightColor: root._v(root.lightColor)
        property real highlight: root.highlight
        property real sheen: root.opaque ? 0 : root.sheen
        property real rim: root.rim
        property real grain: root.opaque ? 0 : root.grain
    }

    Loader {
        anchors.fill: parent
        active: root._software
        sourceComponent: Rectangle {
            radius: root.radius
            border.width: 1
            border.color: root.lineColor
            gradient: Gradient {
                GradientStop { position: 0; color: root._top }
                GradientStop { position: 1; color: root._bottom }
            }
            Rectangle {
                x: root.radius * 0.6
                y: 1
                width: parent.width - 2 * x
                height: 1
                color: Qt.rgba(root.lightColor.r, root.lightColor.g, root.lightColor.b, root.highlight)
            }
        }
    }
}
