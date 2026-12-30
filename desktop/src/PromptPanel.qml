import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

// Um pedido do daemon, no painel que desce da barra ou no modal: aprovar um
// terminal, uma assinatura SSH (com o host de destino) ou destravar o cofre.
Item {
    id: panel
    signal answered()
    // Sem conta neste dispositivo, destravar vira abrir o app para entrar numa.
    signal openApp()
    readonly property var p: backend.prompt
    readonly property var d: p.details || ({})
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
    implicitWidth: 460
    implicitHeight: column.implicitHeight + 28

    // O painel toma o teclado ao aparecer, e surge onde o ponteiro pode estar:
    // aprovar só vale depois de meio segundo à vista, e nenhum botão nasce
    // escolhido. Negar vale desde o início.
    property bool armed: false
    property int armDelay: 500
    readonly property bool onScreen: Window.window !== null && Window.window.visible && Object.keys(p).length > 0
    onOnScreenChanged: rearm()
    onPChanged: rearm()
    Component.onCompleted: rearm()
    function rearm() {
        armed = false
        if (onScreen)
            arming.restart()
        else
            arming.stop()
    }
    Timer { id: arming; interval: panel.armDelay; onTriggered: panel.armed = true }

    function answer(ok) {
        backend.answerPrompt(ok)
        panel.answered()
    }

    // Enter responde como o espaço, com um botão escolhido pelo Tab.
    component AnswerButton: GButton {
        Keys.onReturnPressed: clicked()
        Keys.onEnterPressed: clicked()
    }

    ColumnLayout {
        id: column
        anchors.fill: parent
        anchors.margins: 20
        spacing: 12
        Label {
            objectName: "promptTitle"
            font.pixelSize: Style.size.heading
            font.weight: Font.DemiBold
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            text: panel.p.kind === "cli.approve" ? qsTr("Allow the terminal “%1” to access omapasswd?").arg(panel.d.terminal || "")
                : panel.p.kind === "ssh.sign" ? qsTr("Allow an SSH signature with “%1” for %2?").arg(panel.d.key || "").arg(panel.d.host || qsTr("an unknown host"))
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
                    : qsTr("Requested by %1 (PID %2).").arg(panel.d.process || qsTr("a local program")).arg(String(panel.d.pid || "?"))
            wrapMode: Text.Wrap
            opacity: 0.7
            Layout.fillWidth: true
        }
        RowLayout {
            // O pedido de destravar nega ao lado do Destravar.
            visible: !panel.unlocking || panel.noAccount
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            AnswerButton { objectName: "promptDeny"; text: panel.denyText; flat: true; onClicked: panel.answer(false) }
            // SSH: lembrar para esta chave, este host e este terminal, até o cofre travar.
            AnswerButton {
                objectName: "promptRemember"
                visible: panel.p.kind === "ssh.sign" && panel.d.can_remember === true
                text: qsTr("Allow until lock")
                flat: true
                enabled: panel.armed
                onClicked: { backend.answerPromptWith({ approved: true, remember: true }); panel.answered() }
            }
            AnswerButton {
                objectName: "promptAllow"
                text: panel.p.kind === "ssh.sign" ? qsTr("Allow once") : qsTr("Allow")
                highlighted: true
                visible: !panel.unlocking
                enabled: panel.armed
                onClicked: panel.answer(true)
            }
            AnswerButton {
                objectName: "promptOpenApp"
                text: qsTr("Open omapasswd")
                highlighted: true
                visible: panel.noAccount
                onClicked: { panel.openApp(); panel.answer(false) }
            }
        }
    }
}
