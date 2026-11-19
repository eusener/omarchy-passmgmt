import QtQuick
import QtQuick.Layouts
import "."

// Força da senha: 4 barras e o rótulo ("Forte · 20 caracteres"). `score` é o
// do zxcvbn (0 a 4), ou -1 enquanto não se sabe.
RowLayout {
    id: root
    property int score: -1
    property int length: 0
    readonly property var names: [qsTr("Very weak"), qsTr("Weak"), qsTr("Fair"), qsTr("Good"), qsTr("Strong")]
    readonly property int filled: score < 0 ? 0 : Math.max(1, score)
    readonly property color tone: score <= 1 ? Style.danger : score === 2 ? Style.warn : Style.ok
    readonly property string label: score < 0 ? "" : names[Math.min(score, 4)] + " · " + qsTr("%n character(s)", "", length)

    spacing: 8
    visible: score >= 0
    Accessible.role: Accessible.StaticText
    Accessible.name: label

    Row {
        spacing: 3
        Repeater {
            model: 4
            StatusDot {
                width: 22
                height: 4
                radius: 2
                glow: index < root.filled
                color: index < root.filled ? root.tone : Style.veil(0.12)
            }
        }
    }
    Text {
        objectName: "strengthLabel"
        text: root.label
        font.pixelSize: Style.size.caption
        color: Style.muted
    }
}
