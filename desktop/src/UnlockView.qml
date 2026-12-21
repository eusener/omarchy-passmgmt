import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import "ui"

// Desbloqueio: cartão de vidro com a conta, a senha mestra e, se houver, a
// chave de segurança. O StackLayout mantém todas as telas vivas: cada uma só
// pega o foco quando aparece, ou as teclas iriam para um campo escondido.
Item {
    id: root
    onVisibleChanged: if (visible) password.forceActiveFocus()
    readonly property var account: backend.accounts.length > 0 ? backend.accounts[0] : ({})
    property bool showKey: false
    // Dentro do painel de um pedido: sem cartão, sem sombra, só o formulário.
    property bool embedded: false
    // O título "Cofre travado" (no painel de um pedido, o pedido já diz o que é).
    property bool showTitle: !embedded
    // Num pedido, o botão que o recusa fica ao lado do Destravar.
    property string denyText: ""
    // Na janela pequena do acesso rápido (ou no painel do pedido), só o essencial.
    readonly property bool compact: embedded || (typeof quickMode !== "undefined" && quickMode)
    implicitHeight: embedded ? card.implicitHeight + (showTitle ? 52 : 28) : 0

    function submit() {
        if (password.text.length > 0) {
            backend.unlock(password.text)
            password.text = ""
        }
    }
    function takeFocus() { password.forceActiveFocus() }
    function host(url) { return String(url || "").replace(/^https?:\/\//, "").replace(/\/.*$/, "") }

    // No recuo opaco, o fundo é a camada mais escura do tema.
    Rectangle {
        anchors.fill: parent
        visible: !Style.glass && !root.embedded
        color: Style.side
    }

    ColumnLayout {
        anchors.centerIn: root.embedded ? undefined : parent
        anchors.top: root.embedded ? parent.top : undefined
        anchors.horizontalCenter: root.embedded ? parent.horizontalCenter : undefined
        width: root.embedded ? parent.width : Math.min(parent.width - 32, 380)
        spacing: 22

        Item {
            Layout.fillWidth: true
            implicitHeight: card.implicitHeight + (root.embedded ? 0 : root.compact ? 44 : 64)

            // Sombra do cartão (0 24 60, preto 35%).
            RectangularShadow {
                anchors.fill: parent
                visible: Style.glass && !root.embedded
                radius: Style.radius.dialog
                blur: 60
                offset.y: 24
                color: Qt.rgba(0, 0, 0, 0.35)
            }
            GlassPanel {
                anchors.fill: parent
                visible: !root.embedded
                radius: Style.radius.dialog
                topColor: Style.veil(0.10)
                bottomColor: Style.veil(0.04)
                lineColor: Style.veil(0.12)
                highlight: 0.22
                opaqueColor: Style.list
            }

            ColumnLayout {
                id: card
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.leftMargin: root.embedded ? 20 : 32
                anchors.rightMargin: root.embedded ? 20 : 32
                anchors.topMargin: root.embedded ? (root.showTitle ? 22 : 0) : root.compact ? 24 : 36
                spacing: root.compact ? 14 : 22

                ColumnLayout {
                    spacing: 6
                    Layout.fillWidth: true
                    Text {
                        visible: root.showTitle
                        text: qsTr("Vault locked")
                        font.pixelSize: Style.size.large
                        font.weight: Font.DemiBold
                        color: Style.text
                        Layout.alignment: Qt.AlignHCenter
                    }
                    Text {
                        visible: !root.compact
                        text: qsTr("Type your master password to continue.")
                        font.pixelSize: Style.size.body
                        color: Style.muted
                        wrapMode: Text.Wrap
                        horizontalAlignment: Text.AlignHCenter
                        Layout.fillWidth: true
                    }
                }

                // A conta (e quantas mais há neste dispositivo).
                Rectangle {
                    objectName: "unlockAccount"
                    visible: root.account.email !== undefined && !root.compact
                    Layout.fillWidth: true
                    implicitHeight: accountRow.implicitHeight + 20
                    radius: Style.radius.card
                    color: Style.veil(0.05)
                    border.width: 1
                    border.color: Style.line
                    RowLayout {
                        id: accountRow
                        anchors.fill: parent
                        anchors.margins: 10
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 12
                        Avatar {
                            itemId: root.account.account_id || ""
                            title: root.account.email || ""
                            size: 32
                            radius: 16
                            color: Style.t.avatars[1]
                        }
                        ColumnLayout {
                            spacing: 2
                            Layout.fillWidth: true
                            Text {
                                text: root.account.email || ""
                                font.pixelSize: Style.size.body
                                font.weight: Font.Medium
                                color: Style.text
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                            Text {
                                text: backend.accounts.length > 1
                                    ? qsTr("%1 · and %n more account(s)", "", backend.accounts.length - 1).arg(root.host(root.account.server_url))
                                    : root.host(root.account.server_url)
                                font.pixelSize: Style.size.small
                                color: Style.muted
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }
                        }
                    }
                }

                ColumnLayout {
                    spacing: 8
                    Layout.fillWidth: true
                    Text {
                        text: qsTr("Master password")
                        font.pixelSize: Style.size.small
                        color: Style.faint
                    }
                    GTextField {
                        id: password
                        objectName: "unlockPassword"
                        deep: true
                        echoMode: TextInput.Password
                        invalid: backend.error !== "" && !backend.busy
                        Layout.fillWidth: true
                        enabled: !backend.busy
                        Accessible.name: qsTr("Master password")
                        onAccepted: root.submit()
                        onTextEdited: if (backend.error !== "") backend.clearError()
                        Component.onCompleted: if (visible) forceActiveFocus()
                    }
                    Text {
                        objectName: "unlockError"
                        visible: backend.error !== "" && !backend.busy
                        text: backend.error
                        font.pixelSize: Style.size.small
                        color: Style.danger
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }
                }

                RowLayout {
                    spacing: 8
                    Layout.fillWidth: true
                    GButton {
                        objectName: "unlockDeny"
                        visible: root.denyText !== ""
                        large: true
                        variant: "secondary"
                        text: root.denyText
                        onClicked: backend.answerPrompt(false)
                    }
                    GButton {
                        objectName: "unlockButton"
                        variant: "primary"
                        large: true
                        text: backend.busy ? qsTr("Unlocking…") : qsTr("Unlock")
                        shortcut: backend.busy ? "" : "Enter"
                        Layout.fillWidth: true
                        enabled: !backend.busy && password.text.length > 0
                        onClicked: root.submit()
                    }
                }

                RowLayout {
                    // Só com uma alternativa à senha mestra para mostrar.
                    visible: backend.quickUnlockAvailable || backend.securityKey.enrolled === true
                    spacing: 12
                    Layout.fillWidth: true
                    Rectangle { implicitHeight: 1; color: Style.line; Layout.fillWidth: true }
                    Text { text: qsTr("or"); font.pixelSize: Style.size.small; color: Style.muted }
                    Rectangle { implicitHeight: 1; color: Style.line; Layout.fillWidth: true }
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
                    Text {
                        objectName: "securityKeyNotice"
                        visible: text !== ""
                        text: keyUnlock.key.password_required === true
                            ? qsTr("It's been 14 days since you last used your master password here. Unlock with it this time so you don't forget it.")
                            : keyUnlock.key.library === false
                                ? qsTr("libfido2 is missing, so security keys can't be used. Install the libfido2 package.")
                                : keyUnlock.key.connected === false ? qsTr("Connect your security key to unlock with it.") : ""
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        font.pixelSize: Style.size.small
                        color: Style.warn
                    }
                    GButton {
                        objectName: "showKeyUnlock"
                        visible: keyUnlock.usable && !root.showKey
                        large: true
                        iconName: "key-round"
                        text: qsTr("Use security key")
                        Layout.fillWidth: true
                        enabled: !backend.busy && keyUnlock.key.library !== false
                        onClicked: { root.showKey = true; keyPin.forceActiveFocus() }
                    }
                    ColumnLayout {
                        visible: keyUnlock.usable && root.showKey
                        Layout.fillWidth: true
                        spacing: 8
                        GTextField {
                            id: keyPin
                            objectName: "unlockKeyPin"
                            placeholderText: qsTr("Security key PIN")
                            echoMode: TextInput.Password
                            Layout.fillWidth: true
                            enabled: !backend.busy
                            onAccepted: keyButton.clicked()
                        }
                        GButton {
                            id: keyButton
                            objectName: "unlockWithKey"
                            large: true
                            iconName: "key-round"
                            text: backend.busy ? qsTr("Touch the key…") : qsTr("Unlock with security key")
                            Layout.fillWidth: true
                            enabled: !backend.busy && keyUnlock.key.library !== false
                            onClicked: { backend.unlockWithSecurityKey(keyPin.text); keyPin.text = "" }
                        }
                    }
                }

                // Com a digital pronta mas sem a chave efêmera (daemon recém-iniciado):
                // explica por que a senha mestra vem primeiro.
                Text {
                    objectName: "fingerprintHint"
                    visible: backend.fingerprint && !backend.quickUnlockAvailable
                    text: backend.quickUnlockEnabled
                        ? qsTr("Unlock with your master password once; after that, your fingerprint unlocks for 12 hours.")
                        : qsTr("To unlock with your fingerprint, turn on quick unlock in Settings.")
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                    font.pixelSize: Style.size.small
                    color: Style.muted
                    Layout.fillWidth: true
                }
                GButton {
                    objectName: "unlockQuick"
                    variant: "ghost"
                    iconName: "fingerprint"
                    text: backend.fingerprint ? qsTr("Unlock with fingerprint") : qsTr("Unlock with system sign-in")
                    // O daemon só guarda a chave do desbloqueio rápido depois de uma
                    // senha mestra; antes disso o botão só daria erro.
                    visible: backend.quickUnlockAvailable
                    Layout.fillWidth: true
                    Layout.bottomMargin: -6
                    enabled: !backend.busy
                    onClicked: backend.unlockQuick()
                }
            }
        }

        RowLayout {
            visible: !root.compact && !root.embedded
            spacing: 16
            Layout.alignment: Qt.AlignHCenter
            ShortcutHint { keys: "?"; text: qsTr("shortcuts") }
            ShortcutHint { keys: "Q"; text: qsTr("quit") }
        }
    }
}
