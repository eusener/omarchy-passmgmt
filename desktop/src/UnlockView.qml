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
            objectName: "unlockPassword"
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

        // Chave de segurança FIDO2: PIN, toque e pronto. A cada 14 dias a
        // senha mestra volta a ser pedida, para não ser esquecida.
        ColumnLayout {
            id: keyUnlock
            readonly property var key: backend.securityKey
            readonly property bool usable: key.enrolled === true && key.password_required !== true
            visible: key.enrolled === true
            Layout.fillWidth: true
            spacing: 8
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: "#2a2a30"; Layout.topMargin: 4 }
            Label {
                objectName: "securityKeyNotice"
                visible: text !== ""
                text: keyUnlock.key.password_required === true
                    ? qsTr("It's been 14 days since you last used your master password here. Unlock with it this time so you don't forget it.")
                    : keyUnlock.key.library === false
                        ? qsTr("libfido2 is missing, so security keys can't be used. Install the libfido2 package.")
                        : keyUnlock.key.connected === false ? qsTr("Connect your security key to unlock with it.") : ""
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                font.pixelSize: 12
                color: "#d9a441"
            }
            ColumnLayout {
                visible: keyUnlock.usable
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    id: keyPin
                    objectName: "unlockKeyPin"
                    Layout.topMargin: 8
                    placeholderText: qsTr("Security key PIN")
                    echoMode: TextInput.Password
                    Layout.fillWidth: true
                    enabled: !backend.busy
                    onAccepted: keyButton.clicked()
                }
                Button {
                    id: keyButton
                    objectName: "unlockWithKey"
                    text: backend.busy ? qsTr("Touch the key…") : qsTr("Unlock with security key")
                    Layout.fillWidth: true
                    enabled: !backend.busy && keyUnlock.key.library !== false
                    onClicked: { backend.unlockWithSecurityKey(keyPin.text); keyPin.text = "" }
                }
            }
        }
    }
}
