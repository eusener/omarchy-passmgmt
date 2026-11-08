import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material

// Caixa de diálogo com o fundo escuro e os cantos do tema. O título quebra a
// linha em vez de cortar, porque costuma levar um e-mail ou um nome de cofre.
// Campos de texto aqui dentro usam `Material.containerStyle: Material.Filled`:
// no estilo de contorno, o recorte da borda para o rótulo flutuante não sai
// dentro de popups e o rótulo aparece riscado.
Dialog {
    id: dialog
    parent: Overlay.overlay
    anchors.centerIn: parent
    modal: true
    width: Math.min(parent ? parent.width - 48 : 480, 480)
    Overlay.modal: Rectangle { color: "#a0000000" }
    Material.roundedScale: theme.radius
    background: Rectangle { color: "#1d1d22"; radius: Math.min(12, theme.radius); border.color: "#2c2c33" }
    header: Label {
        text: dialog.title
        visible: text !== ""
        font.pixelSize: 18
        font.bold: true
        wrapMode: Text.Wrap
        padding: 24
        topPadding: 20
        bottomPadding: 0
    }
    footer: DialogButtonBox { background: null }
}
