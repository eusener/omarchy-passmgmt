import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import "."

// Escolha entre poucas opções lado a lado (`options`, `currentIndex`).
Rectangle {
    id: root
    property var options: []
    property int currentIndex: 0
    signal activated(int index)

    implicitWidth: row.implicitWidth + 6
    implicitHeight: 34
    radius: Style.radius.control
    color: Style.veil(0.06)
    border.width: 1
    border.color: Style.line

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.margins: 3
        spacing: 2
        Repeater {
            model: root.options
            T.Button {
                id: option
                required property var modelData
                required property int index
                text: modelData
                checked: root.currentIndex === index
                hoverEnabled: true
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitWidth: label.implicitWidth + 24
                Accessible.role: Accessible.RadioButton
                Accessible.name: text
                onClicked: { root.currentIndex = index; root.activated(index) }
                contentItem: Text {
                    id: label
                    text: option.text
                    font.pixelSize: Style.size.body
                    font.weight: option.checked ? Font.Medium : Font.Normal
                    color: option.checked ? Style.text : Style.muted
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                }
                background: Rectangle {
                    radius: Style.radius.control - 2
                    color: option.checked ? Style.accA : option.hovered ? Style.veil(0.06) : "transparent"
                    border.width: option.visualFocus ? 2 : option.checked ? 1 : 0
                    border.color: option.visualFocus ? Style.accent : Style.accLine
                }
            }
        }
    }
}
