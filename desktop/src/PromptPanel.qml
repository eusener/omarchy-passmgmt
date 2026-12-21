import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Pedidos do daemon: aprovar um terminal, uma assinatura SSH (com o host de
// destino), reverificar o usuário para uma passkey, ou destravar o cofre.
Rectangle {
    id: panel
    signal answered()
    // Sem conta neste dispositivo, destravar vira abrir o app para entrar numa.
    signal openApp()
    // No painel que desce da barra, o pedido não tem cartão próprio.
    property bool flat: false
    readonly property var p: backend.prompt
    readonly property var d: p.details || ({})
    readonly property bool needsPassword: p.kind === "passkey.verify"
    readonly property bool unlocking: p.kind === "unlock"
    readonly property bool noAccount: unlocking && backend.statusKnown && backend.accountCount === 0
    // Quem recusa um pedido próprio cancela; o de outro programa, nega.
    readonly property string denyText: unlocking && d.requested_by === "gui" ? qsTr("Cancel") : qsTr("Deny")
    readonly property var unlockTitles: ({
        "gui": qsTr("Vault locked"),
        "native-host": qsTr("The browser extension asked to unlock the vault"),
        "cli": qsTr("The terminal asked to unlock the vault"),
        "ssh": qsTr("An SSH connection asked to unlock the vault")
    })
    width: flat ? implicitWidth : Math.min(parent.width - 48, 460)
    implicitWidth: 460
    implicitHeight: column.implicitHeight + (flat ? 28 : 40)
    height: implicitHeight
    radius: Style.radius.dialog
    color: flat ? "transparent" : Style.withAlpha(Style.glass ? Style.tint : Style.detail, Style.glass ? 0.97 : 1)
    border.color: Style.accLine
    border.width: flat ? 0 : 1

    onPChanged: { password.text = ""; if (needsPassword) password.forceActiveFocus() }

    function answer(ok) {
        if (ok && needsPassword) backend.answerPromptWith({ approved: true, password: password.text })
        else backend.answerPrompt(ok)
        password.text = ""
        panel.answered()
    }

    ColumnLayout {
        id: column
        anchors.fill: parent
        anchors.margins: 20
        spacing: 12
        Label {
            objectName: "promptTitle"
            font.pixelSize: 18
            font.weight: Font.DemiBold
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            text: panel.p.kind === "cli.approve" ? qsTr("Allow the terminal “%1” to access omapasswd?").arg(panel.d.terminal || "")
                : panel.p.kind === "ssh.sign" ? qsTr("Allow an SSH signature with “%1” for %2?").arg(panel.d.key || "").arg(panel.d.host || qsTr("an unknown host"))
                : panel.p.kind === "passkey.verify" ? qsTr("Sign in to %1 with a passkey?").arg(panel.d.rp_id || "")
                : panel.noAccount ? qsTr("Sign in to an account to use omapasswd")
                : panel.unlocking ? panel.unlockTitles[panel.d.requested_by] || qsTr("A program asked to unlock the vault")
                : qsTr("omapasswd needs your confirmation")
        }
        Label {
            visible: panel.unlocking && !panel.noAccount && panel.d.requested_by !== "gui"
            text: qsTr("Unlock below to continue, or deny the request.")
            wrapMode: Text.Wrap
            opacity: 0.7
            Layout.fillWidth: true
        }
        Label {
            visible: panel.p.kind === "cli.approve"
            text: qsTr("The approval lasts for this terminal session, up to 10 minutes without use, and ends when the vault locks.")
            wrapMode: Text.Wrap
            opacity: 0.7
            Layout.fillWidth: true
        }
        Label {
            visible: panel.p.kind === "ssh.sign"
            text: panel.d.forwarded
                ? qsTr("Forwarded from %1 to %2 (agent forwarding). Confirm only if you started this.").arg(panel.d.via || qsTr("another machine")).arg(panel.d.host || qsTr("an unknown host"))
                : panel.d.namespace
                    ? qsTr("Signature for %1 (namespace “%2”), requested by %3.").arg(panel.d.namespace === "git" ? qsTr("a Git commit") : qsTr("data")).arg(panel.d.namespace).arg(panel.d.process || "?")
                    : qsTr("Requested by %1 (PID %2).").arg(panel.d.process || qsTr("a local program")).arg(panel.d.pid || "?")
            wrapMode: Text.Wrap
            opacity: 0.7
            Layout.fillWidth: true
        }
        Label {
            visible: panel.needsPassword
            text: qsTr("The site asked to confirm it's you. Account: %1").arg(panel.d.user_name || "")
            wrapMode: Text.Wrap
            opacity: 0.7
            Layout.fillWidth: true
        }
        GTextField {
            id: password
            objectName: "promptPassword"
            visible: panel.needsPassword
            placeholderText: qsTr("Master password")
            echoMode: TextInput.Password
            Layout.fillWidth: true
            onAccepted: if (text) panel.answer(true)
        }
        RowLayout {
            // O pedido de destravar nega ao lado do Destravar.
            visible: !panel.unlocking || panel.noAccount
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            GButton { objectName: "promptDeny"; text: panel.denyText; flat: true; onClicked: panel.answer(false) }
            // SSH: lembrar para esta chave, este host e este terminal, até o cofre travar.
            GButton {
                objectName: "promptRemember"
                visible: panel.p.kind === "ssh.sign" && panel.d.can_remember === true
                text: qsTr("Allow until lock")
                flat: true
                onClicked: { backend.answerPromptWith({ approved: true, remember: true }); panel.answered() }
            }
            GButton {
                objectName: "promptAllow"
                text: panel.needsPassword ? qsTr("Confirm") : panel.p.kind === "ssh.sign" ? qsTr("Allow once") : qsTr("Allow")
                highlighted: true
                visible: !panel.unlocking
                enabled: !panel.needsPassword || password.text !== ""
                onClicked: panel.answer(true)
            }
            GButton {
                objectName: "promptOpenApp"
                text: qsTr("Open omapasswd")
                highlighted: true
                visible: panel.noAccount
                onClicked: { panel.openApp(); panel.answer(false) }
            }
        }
    }
}
