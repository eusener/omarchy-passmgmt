import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ui"

ApplicationWindow {
    id: win
    // Painel: o acesso rápido e os pedidos (--prompt) descem da barra do
    // Omarchy como uma superfície layer-shell (main.cpp a configura e mostra).
    readonly property bool panel: typeof panelMode !== "undefined" && panelMode
    // Um pedido (--prompt): só o cartão dele, no painel ou, onde o compositor
    // não aceita um, num modal do tamanho do conteúdo.
    readonly property bool promptCard: promptOnly !== ""
    readonly property bool modal: promptCard && !panel
    // O cartão do pedido surge da borda da barra e para 8 px abaixo dela.
    readonly property int panelGap: promptCard && panel ? 8 : 0
    readonly property int cardHeight: Math.max(120, Math.ceil(promptColumn.implicitHeight)) + panelGap
    width: promptCard ? 480 : quickMode ? 680 : 1168
    // No painel, a altura acompanha o conteúdo (o desbloqueio é menor que a busca).
    height: promptCard ? cardHeight
          : panel && quickMode && backend.locked ? quickUnlock.implicitHeight
          : quickMode ? 420 : 720
    // O modal tem tamanho fixo: até os compositores em mosaico o deixam flutuar.
    minimumWidth: modal ? 480 : panel ? 0 : quickMode ? 480 : 760
    minimumHeight: modal ? cardHeight : panel ? 0 : quickMode ? 300 : 500
    maximumWidth: modal ? 480 : 16777215
    maximumHeight: modal ? cardHeight : 16777215
    flags: modal ? Qt.Dialog | Qt.WindowStaysOnTopHint : Qt.Window
    // No início com a sessão (--tray), a janela carrega escondida, atrás do ícone.
    // Um pedido só aparece quando os detalhes chegam (main.cpp mostra o painel).
    visible: modal ? promptSeen : !panel && !(typeof startHidden !== "undefined" && startHidden)
    title: quickMode ? "omapasswd — " + qsTr("Quick access") : "omapasswd"
    // Transparente: o fundo abaixo pinta a tinta do tema com a opacidade do
    // vidro (o Hyprland desfoca o que está atrás) ou, no recuo, opaca.
    color: "transparent"

    // Pedido de destravar com uma conta para destravar: o desbloqueio fica à
    // mostra, e destravar por ele responde o pedido.
    readonly property bool unlockRequested: backend.prompt.kind === "unlock" && backend.locked
                                            && !(backend.statusKnown && backend.accountCount === 0)
    // O pedido não serve sem conta: main.cpp abre o app.
    signal openAppRequested()
    // No modo --prompt, a janela fecha quando o pedido some (respondido aqui ou destravado).
    property bool promptSeen: false
    // O pedido pode ter chegado antes de a janela existir.
    Component.onCompleted: {
        if (Object.keys(backend.prompt).length > 0)
            promptSeen = true
        else if (promptCard && backend.promptGone)
            Qt.quit()
        if (modal) {
            x = Screen.virtualX + (Screen.width - width) / 2
            y = Screen.virtualY + (Screen.height - height) / 2
        }
    }

    // Com o ícone na bandeja ativo, fechar só esconde a janela: o app segue na
    // barra, e o clique no ícone (ou o lançador) a traz de volta como estava.
    readonly property bool hidesOnClose: !panel && typeof tray !== "undefined" && tray !== null && tray.active
    onClosing: (close) => {
        // Fechar o modal pela moldura recusa o pedido.
        if (promptCard && Object.keys(backend.prompt).length > 0)
            backend.answerPrompt(false)
        if (hidesOnClose) {
            close.accepted = false
            win.hide()
        }
    }

    // O painel desliza, a menos que as animações do Omarchy estejam desligadas.
    readonly property bool animated: panel && theme.animations
    readonly property real frameOffset: frameShift.y
    // Fecha o app; no painel, ele sobe de volta para a barra antes.
    function finish() {
        if (!animated) {
            Qt.quit()
            return
        }
        slideIn.stop()
        slideOut.start()
    }
    // Chamado pelo main.cpp quando a superfície aparece.
    function revealPanel() {
        if (animated)
            slideIn.start()
    }

    ParallelAnimation {
        id: slideIn
        NumberAnimation { target: frameShift; property: "y"; from: -win.height; to: 0; duration: 240; easing.type: Easing.OutCubic }
        NumberAnimation { target: frame; property: "opacity"; from: 0; to: 1; duration: 160; easing.type: Easing.OutQuad }
    }
    SequentialAnimation {
        id: slideOut
        ParallelAnimation {
            NumberAnimation { target: frameShift; property: "y"; to: -win.height; duration: 170; easing.type: Easing.InCubic }
            NumberAnimation { target: frame; property: "opacity"; to: 0; duration: 170; easing.type: Easing.InQuad }
        }
        ScriptAction { script: Qt.quit() }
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
        enabled: !win.typing && !win.promptCard
        onActivated: win.helpVisible = !win.helpVisible
    }
    Shortcut {
        sequence: "Esc"
        context: Qt.ApplicationShortcut
        enabled: win.helpVisible || quickMode || win.promptCard
        onActivated: {
            if (win.helpVisible) {
                win.helpVisible = false
                return
            }
            // Num pedido, sair é recusar.
            if (win.promptCard)
                backend.answerPrompt(false)
            win.finish()
        }
    }
    Shortcut {
        sequence: "Q"
        context: Qt.ApplicationShortcut
        enabled: !win.typing && !quickMode && !win.promptCard
        onActivated: vault.item ? vault.item.requestQuit() : Qt.quit()
    }
    Shortcut {
        sequence: "Ctrl+L"
        context: Qt.ApplicationShortcut
        onActivated: backend.lock()
    }

    // No painel, tudo fica num cartão que desce da barra: cantos no raio do
    // Hyprland e borda de 2 px no tom do destaque, como as janelas do Omarchy.
    Item {
        id: frame
        objectName: "frame"
        anchors.fill: parent
        anchors.topMargin: win.panelGap
        transform: Translate { id: frameShift; y: 0 }

    // Idiomas da direita para a esquerda espelham a janela; o Translator
    // define a direção do aplicativo.
    Rectangle {
        id: windowBg
        objectName: "windowBackground"
        anchors.fill: parent
        // No painel, o blur depende de uma regra de layer no Hyprland: sem
        // ela, a tinta mais forte mantém o texto legível.
        readonly property real alpha: win.panel ? Math.max(Style.glassAlpha, 0.86) : Style.glassAlpha
        radius: win.panel ? Style.windowRadius : 0
        border.width: win.panel ? 2 : 0
        border.color: Style.withAlpha(Style.accent, 0.5)
        color: Style.glass ? Style.withAlpha(Style.tint, alpha) : Style.detail
        // No acesso rápido, a tinta escurece um pouco de cima para baixo, como no mockup.
        readonly property real quickAlpha: Math.max(alpha, 0.7)
        gradient: quickMode && Style.glass && !win.panel ? quickGradient : null
        Gradient {
            id: quickGradient
            GradientStop { position: 0; color: Style.withAlpha(Style.tint, windowBg.quickAlpha - 0.08) }
            GradientStop { position: 1; color: Style.withAlpha(Style.tint, Math.min(1, windowBg.quickAlpha + 0.06)) }
        }
        // A porta de cofre, só na janela: os painéis que descem da barra são
        // pequenos e abrem mais rápido sem ela. Travado, o volante fica atrás do
        // cartão; destravado, ele recua para trás do detalhe e quase some.
        Backdrop {
            objectName: "backdrop"
            readonly property bool open: backend.connected && backend.accountCount !== 0 && !backend.locked
            anchors.fill: parent
            visible: !win.panel && !win.promptCard && !quickMode
            animated: theme.animations
            focusX: open ? 0.76 : 0.5
            focusY: open ? 0.62 : 0.5
            relief: open ? 0.5 : 1
        }
        // Luz de 1 px no topo do vidro; o Hyprland arredonda os cantos e desenha a borda.
        Rectangle {
            visible: Style.glass && !win.panel
            width: parent.width
            height: 1
            color: Qt.rgba(1, 1, 1, 0.16)
        }
    }

    // Pedido no painel ou no modal: o pedido e, se for de destravar, o desbloqueio compacto.
    Loader {
        id: promptColumn
        objectName: "promptCard"
        active: win.promptCard
        width: parent.width
        sourceComponent: ColumnLayout {
            spacing: 0
            property alias unlock: promptUnlock
            PromptPanel {
                id: request
                objectName: "promptPanel"
                visible: Object.keys(backend.prompt).length > 0
                Layout.fillWidth: true
                onAnswered: win.finish()
                onOpenApp: win.openAppRequested()
            }
            UnlockView {
                id: promptUnlock
                embedded: true
                denyText: request.denyText
                visible: win.unlockRequested
                Layout.fillWidth: true
            }
        }
    }

    Item {
        anchors.fill: parent
        visible: !win.promptCard
        LayoutMirroring.enabled: Qt.application.layoutDirection === Qt.RightToLeft
        LayoutMirroring.childrenInherit: true

        StackLayout {
            anchors.fill: parent
            currentIndex: !backend.connected ? 0
                        : backend.accountCount === 0 ? 1
                        : backend.locked ? 2 : 3

            ServiceMissing {}
            OnboardingView {}
            UnlockView {
                id: quickUnlock
                embedded: win.panel
                showTitle: true
            }
            Loader {
                id: vault
                active: backend.connected && !backend.locked && !win.promptCard
                sourceComponent: quickMode ? quickComponent : vaultComponent
            }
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
    }

    Connections {
        target: backend
        function onErrorChanged() {
            if (backend.error !== "")
                toast.show(backend.error, true)
        }
        function onLegacyExtensionConnected() {
            if (!panel)
                toast.show(qsTr("An old copy of the browser extension is still installed. Settings shows how to remove it."), true)
        }
        function onCopied(field, seconds) {
            const names = { password: qsTr("Password"), username: qsTr("Username"), totp: qsTr("2FA code") }
            toast.show(qsTr("%1 copied. The clipboard clears in %2 s.").arg(names[field] || field).arg(seconds), false)
            if (quickMode)
                win.finish()
        }
        function onPromptFocusRequested() {
            if (win.modal) {
                win.raise()
                win.requestActivate()
            }
            if (promptColumn.item && win.unlockRequested)
                promptColumn.item.unlock.takeFocus()
        }
        function onPromptChanged() {
            if (!win.promptCard)
                return
            if (backend.promptGone)
                win.finish() // the request was answered elsewhere or timed out
            else if (Object.keys(backend.prompt).length > 0)
                win.promptSeen = true
            else if (win.promptSeen)
                win.finish()
        }
    }
}
