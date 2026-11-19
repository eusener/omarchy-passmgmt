import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

ApplicationWindow {
    id: win
    width: quickMode ? 680 : 1168
    height: quickMode ? 420 : 720
    minimumWidth: quickMode ? 480 : 760
    minimumHeight: quickMode ? 300 : 500
    visible: true
    title: quickMode ? "omapasswd — " + qsTr("Quick access") : "omapasswd"
    // Transparente: o fundo abaixo pinta a tinta do tema com a opacidade do
    // vidro (o Hyprland desfoca o que está atrás) ou, no recuo, opaca.
    color: "transparent"

    // Outro programa (extensão, terminal) pediu para destravar: a tela de
    // desbloqueio fica à mostra, e destravar por ela responde o pedido.
    readonly property bool unlockRequested: backend.prompt.kind === "unlock" && backend.locked
    // No modo --prompt, a janela fecha quando o pedido some (respondido aqui ou destravado).
    property bool promptSeen: false
    // O pedido pode ter chegado antes de a janela existir.
    Component.onCompleted: {
        if (Object.keys(backend.prompt).length > 0)
            promptSeen = true
        else if (promptOnly !== "" && backend.promptGone)
            Qt.quit()
    }

    // Paleta dos controles padrão que sobrarem (Label, ToolTip…), no tema.
    palette.window: Style.detail
    palette.windowText: Style.text
    palette.text: Style.text
    palette.base: Style.raised
    palette.alternateBase: Style.list
    palette.button: Style.raised
    palette.buttonText: Style.text
    palette.highlight: Style.accent
    palette.highlightedText: Style.accentFg
    palette.placeholderText: Style.faint
    palette.toolTipBase: Style.side
    palette.toolTipText: Style.text
    palette.mid: Style.line
    palette.dark: Style.side
    palette.light: Style.raised
    palette.brightText: Style.text
    palette.link: Style.accent

    property bool helpVisible: false
    // Um campo de texto com foco recebe as teclas; atalhos de uma tecla só
    // (?, Q) ficam de fora enquanto o usuário digita.
    readonly property bool typing: activeFocusItem && activeFocusItem.hasOwnProperty("cursorPosition")

    Shortcut {
        sequence: "?"
        context: Qt.ApplicationShortcut
        enabled: !win.typing
        onActivated: win.helpVisible = !win.helpVisible
    }
    Shortcut {
        sequence: "Esc"
        context: Qt.ApplicationShortcut
        enabled: win.helpVisible || quickMode
        onActivated: win.helpVisible ? win.helpVisible = false : Qt.quit()
    }
    Shortcut {
        sequence: "Q"
        context: Qt.ApplicationShortcut
        enabled: !win.typing && !quickMode
        onActivated: vault.item ? vault.item.requestQuit() : Qt.quit()
    }
    Shortcut {
        sequence: "Ctrl+L"
        context: Qt.ApplicationShortcut
        onActivated: backend.lock()
    }

    // Idiomas da direita para a esquerda espelham a janela; o Translator
    // define a direção do aplicativo.
    Rectangle {
        id: windowBg
        objectName: "windowBackground"
        anchors.fill: parent
        color: Style.glass ? Style.withAlpha(Style.tint, Style.glassAlpha) : Style.detail
        // No acesso rápido, a tinta escurece um pouco de cima para baixo, como no mockup.
        readonly property real quickAlpha: Math.max(Style.glassAlpha, 0.7)
        gradient: quickMode && Style.glass ? quickGradient : null
        Gradient {
            id: quickGradient
            GradientStop { position: 0; color: Style.withAlpha(Style.tint, windowBg.quickAlpha - 0.08) }
            GradientStop { position: 1; color: Style.withAlpha(Style.tint, Math.min(1, windowBg.quickAlpha + 0.06)) }
        }
        // Luz de 1 px no topo do vidro; o Hyprland arredonda os cantos e desenha a borda.
        Rectangle {
            visible: Style.glass
            width: parent.width
            height: 1
            color: Qt.rgba(1, 1, 1, 0.16)
        }
    }

    Item {
        anchors.fill: parent
        LayoutMirroring.enabled: Qt.application.layoutDirection === Qt.RightToLeft
        LayoutMirroring.childrenInherit: true

        StackLayout {
            anchors.fill: parent
            currentIndex: !backend.connected ? 0
                        : promptOnly !== "" && !win.unlockRequested ? 4
                        : backend.accountCount === 0 ? 1
                        : backend.locked ? 2 : 3

            ServiceMissing {}
            OnboardingView {}
            UnlockView {}
            Loader {
                id: vault
                active: backend.connected && !backend.locked
                sourceComponent: quickMode ? quickComponent : vaultComponent
            }
            Item {}
        }

        Component {
            id: vaultComponent
            VaultView {}
        }
        Component {
            id: quickComponent
            QuickAccess {}
        }

        // O Emergency Kit fica por cima de tudo enquanto estiver aberto.
        KitView {
            anchors.fill: parent
            visible: Object.keys(backend.kit).length > 0
        }

        // Escurece a janela enquanto um pedido espera resposta.
        Rectangle {
            anchors.fill: parent
            color: Style.shade(0.6)
            visible: Object.keys(backend.prompt).length > 0 && backend.prompt.kind !== "unlock"
            MouseArea { anchors.fill: parent }
        }

        // O pedido de destravar fica no topo, sem cobrir a tela de desbloqueio.
        PromptPanel {
            objectName: "promptPanel"
            anchors.horizontalCenter: parent.horizontalCenter
            y: backend.prompt.kind === "unlock" ? 24 : (parent.height - height) / 2
            visible: Object.keys(backend.prompt).length > 0
            onAnswered: if (promptOnly !== "") Qt.quit()
        }

        Toast {
            id: toast
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 24
        }

        ShortcutsOverlay {
            objectName: "shortcutsOverlay"
            anchors.fill: parent
            visible: win.helpVisible
            onClosed: win.helpVisible = false
        }
    }

    Connections {
        target: backend
        function onErrorChanged() {
            if (backend.error !== "")
                toast.show(backend.error, true)
        }
        function onCopied(field, seconds) {
            const names = { password: qsTr("Password"), username: qsTr("Username"), totp: qsTr("2FA code") }
            toast.show(qsTr("%1 copied. The clipboard clears in %2 s.").arg(names[field] || field).arg(seconds), false)
            if (quickMode)
                Qt.quit()
        }
        function onPromptChanged() {
            if (promptOnly === "")
                return
            if (backend.promptGone)
                Qt.quit() // the request was answered elsewhere or timed out
            else if (Object.keys(backend.prompt).length > 0)
                win.promptSeen = true
            else if (win.promptSeen)
                Qt.quit()
        }
    }
}
