import QtQuick
import QtQuick.Layouts
import "ui"
import "ui/Formats.js" as F

// Um campo dos formulários de cartão e identidade. Lê `detail.data_[key]` e
// grava com `detail.change`. Na edição: texto com máscara (`mask`, `display`,
// `canonical`) e aviso (`warning`, que não impede salvar), lista (`choices`),
// UF (`kind: "state"`) ou escolha segmentada (`kind: "segmented"`). Na
// leitura: o valor formatado, com copiar e revelar; vazio, não aparece.
FieldRow {
    id: field
    required property Item detail
    property string key
    property string copy: ""
    property bool secret: false
    property bool mono: false
    property string kind: "text"
    property var choices: []
    property var mask: null
    property var display: null
    property var canonical: null
    property var warning: null
    property int maximumLength: 32767
    property string badge: ""
    property string placeholder: ""

    readonly property bool editing: detail.editing
    readonly property string value: {
        const v = detail.data_[key]
        return v === undefined || v === null ? "" : String(v)
    }
    readonly property bool masked: secret && !backend.revealed
    readonly property string shownText: display ? display(value) : value

    property bool shown: editing || value !== ""
    // `write(v)`, se definido, grava no lugar de `detail.change` (para mudar
    // mais de um campo de uma vez, como número e bandeira).
    property var write: null
    function store(v) { if (write) write(v); else detail.change(["data", key], v) }

    objectName: "field_" + key
    Layout.alignment: Qt.AlignTop
    visible: shown
    verticalPadding: 11

    MaskedField {
        objectName: "edit_" + field.key
        visible: field.editing && field.kind === "text"
        value: field.value
        mask: field.mask
        display: field.display
        canonical: field.canonical
        warning: field.warning
        mono: field.mono || field.secret
        maximumLength: field.maximumLength
        placeholderText: field.placeholder
        onEdited: v => field.store(v)
    }
    GComboBox {
        objectName: "choice_" + field.key
        visible: field.editing && field.kind === "choice"
        readonly property var options: {
            const list = field.choices.slice()
            if (field.value !== "" && !list.some(c => c[0] === field.value))
                list.push([field.value, field.value])
            return list
        }
        model: options.map(c => c[1])
        currentIndex: options.findIndex(c => c[0] === field.value)
        Layout.fillWidth: true
        onActivated: i => field.store(options[i][0])
    }
    StatePicker {
        objectName: "state_" + field.key
        visible: field.editing && field.kind === "state"
        value: field.value
        Layout.fillWidth: true
        onPicked: v => field.store(v)
    }
    Segmented {
        objectName: "segmented_" + field.key
        visible: field.editing && field.kind === "segmented"
        options: field.choices.map(c => c[1])
        currentIndex: field.choices.findIndex(c => c[0] === field.value)
        onActivated: i => field.store(field.choices[i][0] === field.value ? "" : field.choices[i][0])
    }
    // Leitura: texto selecionável; secreto mascarado até revelar. A etiqueta
    // ("Vencido") desce para a linha de baixo quando não cabe ao lado.
    Flow {
        id: readRow
        visible: !field.editing
        spacing: 8
        Layout.fillWidth: true
        TextEdit {
            objectName: "value_" + field.key
            width: Math.min(implicitWidth, readRow.width)
            text: field.masked ? "••••••••••••" : field.kind === "choice" || field.kind === "segmented"
                ? ((field.choices.find(c => c[0] === field.value) || [field.value, field.value])[1])
                : field.shownText
            readOnly: true
            selectByMouse: !field.masked
            selectByKeyboard: !field.masked
            color: Style.text
            selectionColor: Style.accent
            selectedTextColor: Style.accentFg
            font.family: field.mono || field.secret ? Style.mono : Style.sans
            font.pixelSize: Style.size.strong
            font.letterSpacing: field.masked ? 1.96 : 0
            wrapMode: TextEdit.Wrap
            activeFocusOnTab: true
            MouseArea {
                anchors.fill: parent
                enabled: field.masked
                cursorShape: Qt.PointingHandCursor
                onClicked: backend.reveal()
            }
        }
        Tag {
            objectName: "badge_" + field.key
            visible: field.badge !== ""
            text: field.badge
            danger: true
        }
    }

    extras: IconButton {
        objectName: "reveal_" + field.key
        visible: !field.editing && field.secret && field.value !== ""
        iconName: backend.revealed ? "eye-off" : "eye"
        text: backend.revealed ? qsTr("Hide") : qsTr("Reveal")
        onClicked: backend.revealed ? backend.selectItem(backend.selected.vault_id, field.detail.current.id) : backend.reveal()
    }
    actions: IconButton {
        objectName: "copy_" + field.key
        visible: !field.editing && field.copy !== "" && field.value !== ""
        iconName: "copy"
        text: qsTr("Copy")
        onClicked: backend.copy(field.copy)
    }
}
