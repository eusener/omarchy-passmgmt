import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Gerador de senhas e frases-senha (o daemon gera com o gerador do sistema).
Popup {
    id: popup
    signal accepted(string value)
    modal: true
    Overlay.modal: Rectangle { color: Style.shade(0.45) }
    width: 420
    padding: 24
    onOpened: regenerate()

    function regenerate() {
        backend.generate(Math.round(length.value), symbols.checked, kind.currentIndex === 1 ? Math.round(words.value) : 0)
    }

    background: Rectangle {
        radius: Style.radius.dialog
        color: Style.withAlpha(Style.glass ? Style.tint : Style.detail, Style.glass ? 0.97 : 1)
        border.width: 1
        border.color: Style.veil(0.12)
        Rectangle {
            x: Style.radius.dialog * 0.6
            y: 1
            width: parent.width - 2 * x
            height: 1
            color: Qt.rgba(1, 1, 1, 0.18)
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 16
        Text {
            text: qsTr("Generate password")
            font.pixelSize: Style.size.heading
            font.weight: Font.DemiBold
            color: Style.text
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: generated.implicitHeight + 24
            radius: Style.radius.row
            color: Style.shade(0.22)
            border.width: 1
            border.color: Style.line
            TextEdit {
                id: generated
                objectName: "generatedValue"
                anchors.fill: parent
                anchors.margins: 12
                text: backend.generated
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.WrapAnywhere
                font.family: Style.mono
                font.pixelSize: Style.size.heading
                color: Style.text
                selectionColor: Style.accent
                selectedTextColor: Style.accentFg
            }
        }
        Segmented {
            id: kind
            options: [qsTr("Random"), qsTr("Passphrase")]
            Layout.fillWidth: true
            onActivated: popup.regenerate()
        }
        RowLayout {
            visible: kind.currentIndex === 0
            spacing: 12
            Text { text: qsTr("Length: %1").arg(Math.round(length.value)); font.pixelSize: Style.size.body; color: Style.muted; Layout.preferredWidth: 112 }
            GSlider { id: length; from: 8; to: 64; value: 20; stepSize: 1; Layout.fillWidth: true; onMoved: popup.regenerate() }
        }
        GCheckBox { id: symbols; visible: kind.currentIndex === 0; text: qsTr("Symbols"); checked: true; onToggled: popup.regenerate() }
        RowLayout {
            visible: kind.currentIndex === 1
            spacing: 12
            Text { text: qsTr("Words: %1").arg(Math.round(words.value)); font.pixelSize: Style.size.body; color: Style.muted; Layout.preferredWidth: 112 }
            GSlider { id: words; from: 3; to: 10; value: 5; stepSize: 1; Layout.fillWidth: true; onMoved: popup.regenerate() }
        }
        RowLayout {
            spacing: 8
            GButton { variant: "ghost"; iconName: "refresh-cw"; text: qsTr("New"); onClicked: popup.regenerate() }
            Item { Layout.fillWidth: true }
            GButton { variant: "ghost"; text: qsTr("Cancel"); onClicked: popup.close() }
            GButton { objectName: "useGenerated"; variant: "primary"; text: qsTr("Use"); onClicked: { popup.accepted(backend.generated); popup.close() } }
        }
    }
}
