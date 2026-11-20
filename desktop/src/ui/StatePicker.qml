import QtQuick
import "."
import "Formats.js" as F

// Escolha da UF entre as 27 unidades da federação (e "—" para nenhuma). Um
// valor fora da lista (importado) aparece como opção extra, sem se perder.
GComboBox {
    id: root
    property string value
    signal picked(string value)

    readonly property var choices: {
        const list = [""].concat(F.STATES)
        if (value !== "" && list.indexOf(value) < 0)
            list.push(value)
        return list
    }
    model: choices.map(s => s === "" ? "—" : s)
    currentIndex: Math.max(0, choices.indexOf(value))
    implicitWidth: 96
    onActivated: index => picked(choices[index])
    Accessible.name: qsTr("State")
}
