import QtQuick
import "."

// A camada mais funda da janela: a porta de cofre de ponta a ponta, nas cores
// do tema, sob a luz ambiente (ui/shaders/backdrop.frag). `focusX` e `focusY`
// (0 a 1) dizem onde fica o volante. Sem GPU, a imagem entra bem apagada.
Item {
    id: root
    property real focusX: 0.5
    property real focusY: 0.5
    // Altura da imagem em relação à maior medida da janela.
    property real zoom: 0.8
    property real relief: 1
    property real light: 1
    property bool animated: false
    readonly property bool _software: GraphicsInfo.api === GraphicsInfo.Software

    function _v(c) { return Qt.vector4d(c.r, c.g, c.b, c.a) }

    Behavior on focusX { enabled: root.animated; NumberAnimation { duration: 480; easing.type: Easing.InOutCubic } }
    Behavior on focusY { enabled: root.animated; NumberAnimation { duration: 480; easing.type: Easing.InOutCubic } }
    Behavior on relief { enabled: root.animated; NumberAnimation { duration: 480; easing.type: Easing.InOutCubic } }

    Accessible.ignored: true

    Image {
        id: art
        objectName: "backdropImage"
        source: Qt.resolvedUrl("../images/vault.jpg")
        anchors.fill: parent
        fillMode: Image.PreserveAspectCrop
        mipmap: true
        visible: root._software
        opacity: root._software ? 0.12 * root.relief : 1
    }

    ShaderEffect {
        objectName: "backdropLight"
        anchors.fill: parent
        visible: !root._software && art.status === Image.Ready
        fragmentShader: Qt.resolvedUrl("shaders/backdrop.frag.qsb")
        property var source: art
        property size itemSize: Qt.size(width, height)
        property point hub: Qt.point(width * root.focusX, height * root.focusY)
        property real span: Math.max(width, height) * root.zoom
        property real relief: root.relief
        property real light: root.light
        property real cover: Style.glass ? 0.55 : 1
        property vector4d lowColor: root._v(Style.backdropLow)
        property vector4d highColor: root._v(Style.backdropHigh)
    }
}
