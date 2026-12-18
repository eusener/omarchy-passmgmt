// omapasswd-gui — janela do gerenciador de senhas omapasswd para o Omarchy.

#include <QApplication>
#include <QQuickWindow>
#include <QTimer>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QUrl>

#include <LayerShellQt/Window>

#include "appearance.h"

#ifndef OMAPASSWD_VERSION
#define OMAPASSWD_VERSION "0.0.0"
#endif
#include "backend.h"
#include "daemonclient.h"
#include "portalfilepicker.h"
#include "singleinstance.h"
#include "theme.h"
#include "translator.h"
#include "tray.h"

#include <memory>

int main(int argc, char *argv[]) {
    QApplication app(argc, argv);
    app.setApplicationName("omapasswd");
    app.setApplicationVersion(QStringLiteral(OMAPASSWD_VERSION));

    // The binary is omapasswd-gui, but the window must match omapasswd.desktop
    // so the compositor (Wayland app_id) and the launcher pick up the icon.
    app.setDesktopFileName("omapasswd");
    app.setWindowIcon(QIcon::fromTheme("omapasswd"));

    Appearance::setup();

    // Installed before anything is translated, and every qsTr() binding is
    // re-evaluated when the Omarchy language changes.
    Translator translator;
    app.installTranslator(&translator);

    // `omapasswd quick` abre só a busca flutuante; `--prompt <id>` abre só um
    // pedido do daemon (aprovar terminal, SSH, passkey). `--tray` é o início
    // com a sessão: a janela principal carregada, mas escondida, e o ícone.
    const QStringList args = app.arguments();
    const bool quick = args.contains("--quick");
    const int promptIndex = args.indexOf("--prompt");
    const QString promptId = promptIndex >= 0 && promptIndex + 1 < args.size() ? args.at(promptIndex + 1) : QString();
    const bool mainWindow = !quick && promptId.isEmpty();
    if (quick)
        app.setDesktopFileName("omapasswd-quick");

    // Uma janela principal por sessão: com outra rodando, ela aparece e este
    // processo sai. Se a outra não responder, esta abre sem ícone na bandeja.
    SingleInstance instance;
    bool trayAllowed = mainWindow;
    if (mainWindow) {
        switch (instance.claim()) {
        case SingleInstance::Forwarded:
            return 0;
        case SingleInstance::Unresponsive:
            trayAllowed = false;
            break;
        case SingleInstance::Primary:
            break;
        }
    }
    const bool startHidden = args.contains("--tray") && trayAllowed;

    Theme theme;
    SocketDaemonClient daemon(SocketDaemonClient::defaultSocketPath());
    Backend backend(&daemon, nullptr, promptId);
    PortalFilePicker picker;
    backend.setFilePicker(&picker);

    ProcessQuickLauncher launcher;
    std::unique_ptr<Tray> tray;
    if (trayAllowed) {
        tray = std::make_unique<Tray>(&backend, &launcher);
        auto themeColor = [&theme, &tray] { tray->setColor(QColor(theme.palette().value("foreground").toString())); };
        themeColor();
        QObject::connect(&theme, &Theme::changed, tray.get(), themeColor);
        // Com a bandeja ativa, fechar a janela só a esconde (Main.qml).
        app.setQuitOnLastWindowClosed(!tray->active());
        QObject::connect(tray.get(), &Tray::activeChanged, &app, [&app, &tray] { app.setQuitOnLastWindowClosed(!tray->active()); });
        QObject::connect(tray.get(), &Tray::quitRequested, &app, &QCoreApplication::quit);
        QObject::connect(&translator, &Translator::changed, tray.get(), &Tray::retranslate);
        backend.loadSettings();
    }

    QQmlApplicationEngine engine;
    QObject::connect(&translator, &Translator::changed, &engine, &QQmlEngine::retranslate);
    engine.rootContext()->setContextProperty("translator", &translator);
    engine.rootContext()->setContextProperty("theme", &theme);
    engine.rootContext()->setContextProperty("backend", &backend);
    engine.rootContext()->setContextProperty("quickMode", quick);
    engine.rootContext()->setContextProperty("promptOnly", promptId);
    engine.rootContext()->setContextProperty("tray", tray.get());
    engine.rootContext()->setContextProperty("startHidden", startHidden);
    // O acesso rápido e os pedidos descem da barra como superfície layer-shell
    // (no Wayland); OMAPASSWD_NO_PANEL=1 volta à janela comum.
    const bool panel = (quick || !promptId.isEmpty()) && QGuiApplication::platformName() == QLatin1String("wayland")
                    && qEnvironmentVariable("OMAPASSWD_NO_PANEL") != QLatin1String("1");
    engine.rootContext()->setContextProperty("panelMode", panel);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty())
        return 1;
    if (panel) {
        if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first())) {
            auto *layer = LayerShellQt::Window::get(window);
            layer->setScope(QStringLiteral("omapasswd"));
            layer->setLayer(LayerShellQt::Window::LayerOverlay);
            // Só o topo: centrado na horizontal e abaixo da barra (a zona
            // exclusiva dela empurra a superfície para baixo).
            layer->setAnchors(LayerShellQt::Window::AnchorTop);
            layer->setExclusiveZone(0);
            layer->setMargins(QMargins(0, 8, 0, 0));
            layer->setKeyboardInteractivity(quick ? LayerShellQt::Window::KeyboardInteractivityOnDemand
                                                  : LayerShellQt::Window::KeyboardInteractivityExclusive);
            layer->setActivateOnShow(true);
            window->show();
            QMetaObject::invokeMethod(window, "revealPanel");
            // O acesso rápido fecha ao perder o foco, como os menus do Omarchy.
            if (quick)
                QObject::connect(window, &QWindow::activeChanged, window, [window] {
                    static bool wasActive = false;
                    if (window->isActive())
                        wasActive = true;
                    else if (wasActive)
                        QMetaObject::invokeMethod(window, "finish");
                });
        }
    }

    if (mainWindow) {
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        auto showWindow = [window] {
            window->show();
            window->raise();
            window->requestActivate();
        };
        QObject::connect(&instance, &SingleInstance::showRequested, window, showWindow);
        if (tray) {
            QObject::connect(tray.get(), &Tray::showWindowRequested, window, showWindow);
            QObject::connect(tray.get(), &Tray::toggleWindowRequested, window, [window, showWindow] {
                if (window->isVisible())
                    window->hide();
                else
                    showWindow();
            });
        }
        if (startHidden) {
            auto *startup = new TrayStartup(tray.get(), qEnvironmentVariableIntValue("OMAPASSWD_TRAY_SETTINGS_WAIT_MS") > 0
                                                            ? qEnvironmentVariableIntValue("OMAPASSWD_TRAY_SETTINGS_WAIT_MS")
                                                            : TrayStartup::SettingsWaitMs,
                                            qEnvironmentVariableIntValue("OMAPASSWD_TRAY_WAIT_MS") > 0
                                                ? qEnvironmentVariableIntValue("OMAPASSWD_TRAY_WAIT_MS")
                                                : TrayStartup::WatcherWaitMs,
                                            &app);
            QObject::connect(startup, &TrayStartup::finished, &app, [](bool stay) {
                if (!stay)
                    QCoreApplication::exit(0);
            });
            startup->start();
        }
    }

    // Para capturas de tela (README, revisão visual): OMAPASSWD_GRAB=arquivo.png
    // salva a janela depois de OMAPASSWD_GRAB_DELAY ms e sai.
    const QString grabPath = qEnvironmentVariable("OMAPASSWD_GRAB");
    if (!grabPath.isEmpty()) {
        const int delay = qEnvironmentVariableIntValue("OMAPASSWD_GRAB_DELAY") > 0 ? qEnvironmentVariableIntValue("OMAPASSWD_GRAB_DELAY") : 1500;
        QTimer::singleShot(delay, &app, [&engine, grabPath] {
            if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first()))
                window->grabWindow().save(grabPath);
            QCoreApplication::quit();
        });
    }

    return app.exec();
}
