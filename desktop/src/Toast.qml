import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material

// Aviso curto no rodapé; erros ficam mais tempo e em vermelho.
Rectangle {
    id: toast
    property bool isError: false
    width: Math.min(label.implicitWidth + 32, parent.width - 48)
    height: label.implicitHeight + 20
    radius: Math.min(8, theme.radius)
    color: isError ? "#5c1f1f" : "#26262b"
    border.color: isError ? "#e05555" : theme.accent
    border.width: 1
    opacity: 0
    visible: opacity > 0

    function show(text, error) {
        label.text = text
        isError = error === true
        opacity = 1
        timer.interval = isError ? 6000 : 2500
        timer.restart()
    }

    Behavior on opacity { NumberAnimation { duration: 150 } }
    Timer { id: timer; onTriggered: toast.opacity = 0 }

    Label {
        id: label
        anchors.centerIn: parent
        width: Math.min(implicitWidth, toast.parent.width - 80)
        wrapMode: Text.Wrap
        color: "white"
    }
    MouseArea { anchors.fill: parent; onClicked: { toast.opacity = 0; backend.clearError() } }
}
