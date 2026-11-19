import QtQuick
import QtQuick.Layouts
import "ui"

// Aviso curto no rodapé; erros ficam mais tempo e em vermelho.
Item {
    id: toast
    property bool isError: false
    width: Math.min(row.implicitWidth + 32, parent.width - 48)
    height: row.implicitHeight + 20
    opacity: 0
    visible: opacity > 0
    Accessible.role: Accessible.AlertMessage
    Accessible.name: label.text

    function show(text, error) {
        label.text = text
        isError = error === true
        opacity = 1
        timer.interval = isError ? 6000 : 2500
        timer.restart()
    }

    Behavior on opacity { NumberAnimation { duration: 150 } }
    Timer { id: timer; onTriggered: toast.opacity = 0 }

    PopupBackground { anchors.fill: parent }
    Rectangle {
        anchors.fill: parent
        radius: Style.radius.card
        color: toast.isError ? Style.withAlpha(Style.danger, 0.12) : "transparent"
        border.width: 1
        border.color: toast.isError ? Style.withAlpha(Style.danger, 0.5) : Style.line
    }
    RowLayout {
        id: row
        anchors.centerIn: parent
        width: parent.width - 32
        spacing: 10
        Icon {
            name: toast.isError ? "circle-alert" : "circle-check"
            color: toast.isError ? Style.danger : Style.ok
            Layout.alignment: Qt.AlignVCenter
        }
        Text {
            id: label
            font.pixelSize: Style.size.body
            color: Style.text
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            Layout.maximumWidth: toast.parent ? toast.parent.width - 120 : 600
        }
    }
    MouseArea { anchors.fill: parent; onClicked: { toast.opacity = 0; backend.clearError() } }
}
