import QtQuick
import QtQuick.Layouts
import "."

// Campo com máscara: mostra `display(value)`, aplica `mask` ao digitar e
// emite `edited` com o valor canônico (`canonical(texto)`). `warning(valor)`
// devolve um aviso para mostrar abaixo do campo, ou "" — o aviso nunca impede
// salvar. Sem as funções, comporta-se como um campo comum.
ColumnLayout {
    id: root
    property string value
    property var mask: null
    property var display: null
    property var canonical: null
    property var warning: null
    property alias placeholderText: field.placeholderText
    property alias mono: field.mono
    property alias echoMode: field.echoMode
    property alias inputMethodHints: field.inputMethodHints
    property alias maximumLength: field.maximumLength
    property alias field: field
    readonly property string warningText: warning ? warning(value) : ""
    signal edited(string value)

    spacing: 4
    Layout.fillWidth: true

    function shown(v) { return display ? display(v) : v }

    GTextField {
        id: field
        objectName: root.objectName !== "" ? root.objectName + "Input" : ""
        text: root.shown(root.value)
        invalid: root.warningText !== ""
        Layout.fillWidth: true
        onTextEdited: {
            if (root.mask) {
                const masked = root.mask(text)
                if (masked !== text) {
                    text = masked
                    cursorPosition = text.length
                }
            }
            root.edited(root.canonical ? root.canonical(text) : text)
        }
        // Valor trocado por fora (desfazer, outro campo): mostra o novo.
        Connections {
            target: root
            function onValueChanged() {
                const want = root.shown(root.value)
                const mine = root.canonical ? root.canonical(field.text) : field.text
                if (mine !== root.value)
                    field.text = want
            }
        }
    }
    Text {
        objectName: root.objectName !== "" ? root.objectName + "Warning" : ""
        visible: root.warningText !== ""
        text: root.warningText
        font.pixelSize: Style.size.small
        color: Style.danger
        wrapMode: Text.Wrap
        Layout.fillWidth: true
    }
}
