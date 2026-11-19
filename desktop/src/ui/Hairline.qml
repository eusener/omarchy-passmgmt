import QtQuick
import "."

// Separador de 1 px que some nas pontas (10% de cada lado).
Rectangle {
    property real fade: 0.10
    implicitHeight: 1
    height: 1
    gradient: Gradient {
        orientation: Gradient.Horizontal
        GradientStop { position: 0; color: "transparent" }
        GradientStop { position: fade; color: Style.veil(0.12) }
        GradientStop { position: 1 - fade; color: Style.veil(0.12) }
        GradientStop { position: 1; color: "transparent" }
    }
}
