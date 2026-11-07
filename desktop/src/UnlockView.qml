import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

// O StackLayout mantém todas as telas vivas: cada uma só pega o foco quando
// aparece, ou as teclas iriam para um campo escondido.
Item {
    onVisibleChanged: if (visible) password.forceActiveFocus()
    function submit() {
        if (password.text.length > 0) {
            backend.unlock(password.text)
            password.text = ""
        }
    }

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width - 64, 380)
        spacing: 16

        Rectangle {
            Layout.alignment: Qt.AlignHCenter
            width: 64; height: 64
            radius: Math.min(16, theme.radius * 2)
            color: theme.accent
            Label {
                anchors.centerIn: parent
                text: "\u{1F512}"
                font.pixelSize: 28
                color: theme.accentForeground
            }
        }
        Label {
            text: qsTr("Vault locked")
            font.pixelSize: 22
            Layout.alignment: Qt.AlignHCenter
        }
        TextField {
            id: password
            placeholderText: qsTr("Master password")
            echoMode: TextInput.Password
            Layout.fillWidth: true
            enabled: !backend.busy
            onAccepted: parent.parent.submit()
            Component.onCompleted: if (visible) forceActiveFocus()
        }
        Button {
            text: backend.busy ? qsTr("Unlocking…") : qsTr("Unlock")
            highlighted: true
            Layout.fillWidth: true
            enabled: !backend.busy && password.text.length > 0
            onClicked: parent.parent.submit()
        }
        Button {
            text: qsTr("Unlock with system sign-in")
            flat: true
            Layout.fillWidth: true
            enabled: !backend.busy
            onClicked: backend.unlockQuick()
        }
    }
}
