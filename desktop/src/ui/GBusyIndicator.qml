import QtQuick
import QtQuick.Shapes
import QtQuick.Templates as T
import "."

// Indicador de carregamento: um arco no destaque girando.
T.BusyIndicator {
    id: control
    implicitWidth: 28
    implicitHeight: 28
    padding: 2
    contentItem: Item {
        visible: control.running
        Shape {
            id: arc
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeWidth: 2.5
                strokeColor: Style.accent
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                PathAngleArc {
                    centerX: arc.width / 2
                    centerY: arc.height / 2
                    radiusX: arc.width / 2 - 2
                    radiusY: radiusX
                    startAngle: 0
                    sweepAngle: 270
                }
            }
            RotationAnimator on rotation {
                running: control.running && control.visible
                from: 0
                to: 360
                duration: 900
                loops: Animation.Infinite
            }
        }
    }
}
