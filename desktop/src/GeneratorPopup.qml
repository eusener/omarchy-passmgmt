import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// Gerador de senhas e frases-senha (o daemon gera com o gerador do sistema).
Popup {
    id: popup
    signal accepted(string value)
    modal: true
    Overlay.modal: Rectangle { color: "#99000000" }
    width: 420
    padding: 20
    onOpened: regenerate()

    function regenerate() {
        backend.generate(Math.round(length.value), symbols.checked, phrase.checked ? Math.round(words.value) : 0)
    }

    background: Rectangle { color: "#1d1d22"; radius: Math.min(12, theme.radius * 2); border.color: "#2c2c33" }

    ColumnLayout {
        anchors.fill: parent
        spacing: 10
        Label { text: qsTr("Generate password"); font.pixelSize: 18 }
        TextField {
            text: backend.generated
            readOnly: true
            font.family: "monospace"
            Layout.fillWidth: true
        }
        RowLayout {
            RadioButton { id: random; text: qsTr("Random"); checked: true; onToggled: popup.regenerate() }
            RadioButton { id: phrase; text: qsTr("Passphrase"); onToggled: popup.regenerate() }
        }
        RowLayout {
            visible: random.checked
            Label { text: qsTr("Length: %1").arg(Math.round(length.value)) }
            Slider { id: length; from: 8; to: 64; value: 20; stepSize: 1; Layout.fillWidth: true; onMoved: popup.regenerate() }
        }
        CheckBox { id: symbols; visible: random.checked; text: qsTr("Symbols"); checked: true; onToggled: popup.regenerate() }
        RowLayout {
            visible: phrase.checked
            Label { text: qsTr("Words: %1").arg(Math.round(words.value)) }
            Slider { id: words; from: 3; to: 10; value: 5; stepSize: 1; Layout.fillWidth: true; onMoved: popup.regenerate() }
        }
        RowLayout {
            Button { text: qsTr("New"); flat: true; onClicked: popup.regenerate() }
            Item { Layout.fillWidth: true }
            Button { text: qsTr("Cancel"); flat: true; onClicked: popup.close() }
            Button { text: qsTr("Use"); highlighted: true; onClicked: { popup.accepted(backend.generated); popup.close() } }
        }
    }
}
