import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import "ui"

// Primeiro acesso neste dispositivo, por um de três caminhos: entrar com o
// Emergency Kit, criar a conta com um convite ou receber a conta de outro
// dispositivo pelo QR. Nos dois primeiros, o usuário confere a impressão
// digital do servidor antes de enviar qualquer credencial.
Item {
    id: root
    property string mode: "signin"
    property string fingerprint: ""
    // Pareamento: id da carga recebida, e-mail e servidor para mostrar.
    property string pairingId: ""
    property string pairedEmail: ""
    property string pairedServer: ""
    // Para onde vai o texto do próximo QR lido.
    property string scanTarget: ""

    function reset() {
        fingerprint = ""; pairingId = ""; password.text = ""; secretKey.text = ""; invite.text = ""; pairCode.text = ""
        backend.clearError()
    }
    function submit() {
        const fp = fingerprint
        if (mode === "register")
            backend.registerAccount(server.text, invite.text, email.text, password.text, fp)
        else if (mode === "pair")
            backend.addAccountPaired(pairingId, password.text, keyPin.text)
        else
            backend.addAccount(server.text.trim(), email.text.trim(), password.text, secretKey.text.trim(), fp, keyPin.text)
    }
    function scan(target, source) { scanTarget = target; backend.scanQr(source) }

    Connections {
        target: backend
        function onNeedsFingerprint(fp) { root.fingerprint = fp }
        function onAccountAdded() { root.reset() }
        function onPairingJoined(id, mail, srv) { root.pairingId = id; root.pairedEmail = mail; root.pairedServer = srv }
        function onQrScanned(text) {
            if (root.scanTarget === "kit") {
                const kit = backend.parseKitQr(text)
                if (!kit.secret_key) { toast.show(qsTr("This QR code is not from an omapasswd Emergency Kit."), true); return }
                server.text = kit.server_url; email.text = kit.email; secretKey.text = kit.secret_key
                password.forceActiveFocus()
            } else if (root.scanTarget === "pair") {
                pairCode.text = text
                backend.joinPairing(text)
            }
        }
    }

    Flickable {
        id: pageFlick
        anchors.fill: parent
        contentHeight: column.implicitHeight + 128
        clip: true
        SmoothWheel { flickable: pageFlick }

        // A camada do formulário, a mesma do cartão de desbloqueio.
        RectangularShadow {
            anchors.fill: sheet
            radius: sheet.radius
            blur: 64
            offset.y: 24
            color: Qt.rgba(0, 0, 0, 0.35)
        }
        GlassPanel {
            id: sheet
            x: column.x - 32
            y: column.y - 32
            width: column.width + 64
            height: column.height + 64
            radius: Style.radius.dialog
            topColor: Style.veil(0.10)
            bottomColor: Style.veil(0.04)
            lineColor: Style.veil(0.12)
            highlight: 0.22
            opaqueColor: Style.dark ? Style.list : Style.raised
        }
        ColumnLayout {
            id: column
            anchors.horizontalCenter: parent.horizontalCenter
            // No meio da janela quando cabe; senão, rola a partir do topo.
            y: Math.max(64, (pageFlick.height - height) / 2)
            width: Math.min(root.width - 96, 480)
            spacing: 16

            Text { text: qsTr("Welcome to omapasswd"); font.pixelSize: Style.size.page; font.weight: Font.DemiBold; color: Style.text }

            GTabBar {
                id: tabs
                Layout.fillWidth: true
                enabled: root.fingerprint === "" && root.pairingId === "" && !backend.busy
                currentIndex: root.mode === "signin" ? 0 : root.mode === "register" ? 1 : 2
                onCurrentIndexChanged: { root.mode = ["signin", "register", "pair"][currentIndex]; root.reset() }
                GTabButton { text: qsTr("Sign in") }
                GTabButton { text: qsTr("Create account") }
                GTabButton { text: qsTr("Use another device") }
            }

            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                opacity: 0.8
                text: root.mode === "register"
                    ? qsTr("You need an invite from whoever runs your server. Your keys are created on this device; the server only gets what it can't read.")
                    : root.mode === "pair"
                    ? qsTr("On a device that is already signed in, open Settings › Devices › Add device and scan its QR code here. Then you only need your master password.")
                    : qsTr("Sign in with the details from your Emergency Kit. The Secret Key stays on this device; the server never sees it.")
            }

            // Pareamento: ler o QR do outro dispositivo.
            ColumnLayout {
                visible: root.mode === "pair" && root.pairingId === ""
                Layout.fillWidth: true
                spacing: 8
                RowLayout {
                    Layout.fillWidth: true
                    GButton { text: qsTr("Scan with camera"); enabled: !backend.busy; onClicked: root.scan("pair", "camera") }
                    GButton { text: qsTr("Select on screen"); enabled: !backend.busy; flat: true; onClicked: root.scan("pair", "screen") }
                }
                GTextField {
                    id: pairCode
                    placeholderText: qsTr("Or paste the pairing code")
                    font.family: Style.mono
                    Layout.fillWidth: true
                    onAccepted: if (text) backend.joinPairing(text)
                }
            }
            Label {
                visible: root.mode === "pair" && root.pairingId !== ""
                text: qsTr("Signing in as %1 on %2").arg(root.pairedEmail).arg(root.pairedServer)
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                color: Style.accent
            }

            GTextField {
                id: server
                visible: root.mode !== "pair"
                placeholderText: qsTr("Server address (https://…)")
                inputMethodHints: Qt.ImhUrlCharactersOnly
                Layout.fillWidth: true
                enabled: root.fingerprint === ""
            }
            GTextField {
                id: invite
                visible: root.mode === "register"
                placeholderText: qsTr("Invite code")
                font.family: Style.mono
                Layout.fillWidth: true
                enabled: root.fingerprint === ""
            }
            GTextField {
                id: email
                visible: root.mode !== "pair"
                placeholderText: qsTr("Email")
                inputMethodHints: Qt.ImhEmailCharactersOnly
                Layout.fillWidth: true
                enabled: root.fingerprint === ""
            }
            GTextField {
                id: password
                visible: root.mode !== "pair" || root.pairingId !== ""
                placeholderText: root.mode === "register" ? qsTr("New master password") : qsTr("Master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
                onAccepted: if (submitButton.enabled) root.submit()
            }
            GTextField {
                id: confirmPassword
                visible: root.mode === "register"
                placeholderText: qsTr("Repeat the master password")
                echoMode: TextInput.Password
                Layout.fillWidth: true
            }
            Label {
                visible: root.mode === "register" && password.text.length > 0 && password.text.length < 10
                text: qsTr("Use at least 10 characters. A passphrase of four or more words is easier to remember.")
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                font.pixelSize: Style.size.small
                color: Style.warn
            }
            RowLayout {
                visible: root.mode === "signin"
                Layout.fillWidth: true
                GTextField {
                    id: secretKey
                    placeholderText: qsTr("Secret Key (OP1-…)")
                    echoMode: TextInput.Password
                    font.family: Style.mono
                    Layout.fillWidth: true
                }
                GButton {
                    text: qsTr("Scan Kit")
                    flat: true
                    enabled: !backend.busy && root.fingerprint === ""
                    onClicked: kitScanMenu.open()
                    GMenu {
                        id: kitScanMenu
                        GMenuItem { text: qsTr("With the camera"); onTriggered: root.scan("kit", "camera") }
                        GMenuItem { text: qsTr("Select on screen"); onTriggered: root.scan("kit", "screen") }
                    }
                }
            }

            // Confirmação da identidade do servidor, como o known_hosts do SSH.
            Rectangle {
                visible: root.fingerprint !== ""
                Layout.fillWidth: true
                implicitHeight: fpColumn.implicitHeight + 24
                radius: Style.radius.row
                color: Style.surface
                border.color: Style.accent
                ColumnLayout {
                    id: fpColumn
                    anchors.fill: parent
                    anchors.margins: 12
                    Label { text: qsTr("Check the server fingerprint"); font.bold: true }
                    Label {
                        text: qsTr("Compare it with the output of `omapasswd-server admin identity show` on your server. Continue only if they match.")
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        opacity: 0.8
                    }
                    Label {
                        text: root.fingerprint
                        font.family: Style.mono
                        font.pixelSize: Style.size.strong
                        color: Style.accent
                        wrapMode: Text.WrapAnywhere
                        Layout.fillWidth: true
                    }
                }
            }

            // A conta exige a chave de segurança para registrar este dispositivo.
            Rectangle {
                objectName: "secondFactorBox"
                visible: backend.secondFactorNeeded && root.mode !== "register"
                Layout.fillWidth: true
                implicitHeight: keyColumn.implicitHeight + 24
                radius: Style.radius.row
                color: Style.surface
                border.color: Style.accent
                ColumnLayout {
                    id: keyColumn
                    anchors.fill: parent
                    anchors.margins: 12
                    Label { text: qsTr("Security key required"); font.bold: true }
                    Label {
                        text: qsTr("This account asks for its security key to sign in on a new device. Connect the key, type its PIN and touch it when it blinks.")
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                        opacity: 0.8
                    }
                    GTextField {
                        id: keyPin
                        objectName: "secondFactorPin"
                        placeholderText: qsTr("Security key PIN (empty for fingerprint keys)")
                        echoMode: TextInput.Password
                        Layout.fillWidth: true
                        onAccepted: if (submitButton.enabled) root.submit()
                        onVisibleChanged: if (visible) forceActiveFocus()
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                GButton {
                    visible: root.fingerprint !== "" || root.pairingId !== ""
                    text: qsTr("Cancel")
                    flat: true
                    onClicked: { root.fingerprint = ""; root.pairingId = "" }
                }
                GBusyIndicator { running: backend.busy; visible: running; implicitWidth: 32; implicitHeight: 32 }
                Item { Layout.fillWidth: true }
                GButton {
                    id: submitButton
                    visible: root.mode !== "pair" || root.pairingId !== ""
                    highlighted: true
                    text: backend.busy ? (backend.secondFactorNeeded ? qsTr("Touch your security key…") : qsTr("Connecting…"))
                        : root.fingerprint !== "" ? (root.mode === "register" ? qsTr("They match, create account") : qsTr("They match, sign in"))
                        : root.mode === "pair" ? qsTr("Sign in") : qsTr("Continue")
                    enabled: {
                        if (backend.busy || !password.text) return false
                        if (root.mode === "pair") return root.pairingId !== ""
                        if (!server.text || !email.text) return false
                        if (root.mode === "register") return invite.text !== "" && password.text.length >= 10 && password.text === confirmPassword.text
                        return secretKey.text !== ""
                    }
                    onClicked: root.submit()
                }
            }
        }
    }
}
