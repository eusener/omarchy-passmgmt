import QtQuick
import QtQuick.Shapes
import "."

// Anel do código 2FA: esvazia até o próximo código; nos últimos 5 s fica vermelho.
Item {
    id: root
    property int remaining: 0
    property int period: 30
    property int size: 26
    property real stroke: 3
    readonly property real fraction: period > 0 ? Math.max(0, Math.min(1, remaining / period)) : 0
    readonly property color tone: remaining <= 5 ? Style.danger : Style.accent

    implicitWidth: size
    implicitHeight: size

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeWidth: root.stroke
            strokeColor: Style.veil(0.12)
            fillColor: "transparent"
            PathAngleArc {
                centerX: root.size / 2
                centerY: root.size / 2
                radiusX: root.size / 2 - root.stroke
                radiusY: radiusX
                startAngle: 0
                sweepAngle: 360
            }
        }
        ShapePath {
            strokeWidth: root.stroke
            strokeColor: root.tone
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathAngleArc {
                centerX: root.size / 2
                centerY: root.size / 2
                radiusX: root.size / 2 - root.stroke
                radiusY: radiusX
                startAngle: -90
                sweepAngle: 360 * root.fraction
            }
        }
    }
}
