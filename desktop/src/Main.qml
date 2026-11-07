import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts

ApplicationWindow {
    id: win
    width: quickMode ? 640 : 1100
    height: quickMode ? 420 : 720
    minimumWidth: quickMode ? 480 : 760
    minimumHeight: quickMode ? 300 : 500
    visible: true
    title: quickMode ? "omapasswd — " + qsTr("Quick access") : "omapasswd"
    color: "#0e0e10"

    Material.theme: Material.Dark
    Material.accent: theme.accent
    Material.roundedScale: theme.radius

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
    Item {
        anchors.fill: parent
        LayoutMirroring.enabled: Qt.application.layoutDirection === Qt.RightToLeft
        LayoutMirroring.childrenInherit: true

        StackLayout {
            anchors.fill: parent
            currentIndex: !backend.connected ? 0
                        : promptOnly !== "" ? 4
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
            color: "#99000000"
            visible: Object.keys(backend.prompt).length > 0
            MouseArea { anchors.fill: parent }
        }

        PromptPanel {
            objectName: "promptPanel"
            anchors.centerIn: parent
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
    }
}
