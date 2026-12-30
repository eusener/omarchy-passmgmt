// omapasswd-gui — janela do gerenciador de senhas omapasswd para o Omarchy.

#include <QApplication>
#include <QAction>
#include <QProcess>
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
#include "surface.h"
#include "theme.h"
#include "translator.h"
#include "tray.h"

#include <memory>

// Quanto um `--prompt <id>` espera pelos detalhes do pedido.
static constexpr int PROMPT_WAIT_MS = 10000;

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
    // pedido do daemon (destravar, aprovar um terminal ou uma assinatura SSH). `--tray` é o início
    // com a sessão: a janela principal carregada, mas escondida, e o ícone. Com
    // `--fallback`, ele fica mesmo que o app escolhido seja o novo, que falhou.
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
        if (args.contains("--fallback"))
            tray->setFallback();
        backend.loadSettings();
    }

    // O painel roda numa unit própria, que leva os filhos junto ao terminar:
    // o app aberto por ele precisa de outra.
    QAction openApp;
    QObject::connect(&openApp, &QAction::triggered, &app, [&app] {
        const QString program = app.applicationFilePath();
        if (QProcess::execute("systemd-run", {"--user", "--collect", "--quiet", program}) != 0)
            QProcess::startDetached(program, {});
    });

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
    // onde o compositor aceita uma. Sem isso, ou com OMAPASSWD_NO_PANEL=1, o
    // pedido vira um modal, e o acesso rápido, uma janela comum.
    const bool panel = !mainWindow
                    && chooseSurface(QGuiApplication::platformName(), layerShellAvailable(),
                                     qEnvironmentVariable("OMAPASSWD_NO_PANEL") == QLatin1String("1"), !quick) == Surface::Panel;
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
            layer->setKeyboardInteractivity(quick ? LayerShellQt::Window::KeyboardInteractivityOnDemand
                                                  : LayerShellQt::Window::KeyboardInteractivityExclusive);
            layer->setActivateOnShow(true);
            auto show = [window] {
                window->show();
                QMetaObject::invokeMethod(window, "revealPanel");
            };
            if (quick) {
                layer->setMargins(QMargins(0, 8, 0, 0));
                show();
            } else {
                // No monitor em uso, encostado na barra: o cartão surge da borda
                // dela (o espaço de 8 px fica dentro da superfície, no Main.qml).
                layer->setWantsToBeOnActiveScreen(true);
                auto *keyboard = new KeyboardCycle(window);
                QObject::connect(keyboard, &KeyboardCycle::exclusiveChanged, window, [layer, keyboard, window] {
                    layer->setKeyboardInteractivity(keyboard->exclusive() ? LayerShellQt::Window::KeyboardInteractivityExclusive
                                                                          : LayerShellQt::Window::KeyboardInteractivityOnDemand);
                    window->requestUpdate(); // o modo só vale no próximo commit
                });
                QObject::connect(window, &QWindow::activeChanged, keyboard, [window, keyboard] {
                    if (window->isActive())
                        keyboard->activated();
                });
                // O Hyprland dá o foco a uma superfície sob demanda quando ela
                // aparece, mas o tira, se o ponteiro está em outra janela, quando
                // ela deixa de ser exclusiva: ali o painel já nasce sob demanda, e
                // para voltar a ter o foco ele reaparece. Nos outros, vale o ciclo.
                const bool focusOnMap = theme.hyprland();
                QObject::connect(&backend, &Backend::promptFocusRequested, window, [window, keyboard, focusOnMap] {
                    if (!focusOnMap) {
                        keyboard->begin(window->isActive());
                    } else if (!window->isActive() && window->isVisible()) {
                        window->hide();
                        window->show();
                    }
                });
                // Aparece com o pedido em mãos e sabendo se as animações estão ligadas.
                auto showWhenReady = [&backend, &theme, keyboard, layer, focusOnMap, window, show] {
                    if (window->isVisible() || !theme.ready() || backend.prompt().isEmpty())
                        return;
                    if (focusOnMap)
                        layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityOnDemand);
                    show();
                    if (!focusOnMap)
                        keyboard->begin(false);
                };
                QObject::connect(&backend, &Backend::promptChanged, window, showWhenReady);
                QObject::connect(&theme, &Theme::becameReady, window, showWhenReady);
                showWhenReady();
            }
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

    if (!promptId.isEmpty()) {
        QObject::connect(engine.rootObjects().first(), SIGNAL(openAppRequested()), &openApp, SLOT(trigger()));
        // Sem o pedido em mãos, não há o que mostrar nem por que continuar.
        QTimer::singleShot(PROMPT_WAIT_MS, &app, [&backend] {
            if (backend.prompt().isEmpty())
                QCoreApplication::quit();
        });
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
            // Sem ícone nem janela, não haveria como ver nem fechar este app.
            QObject::connect(tray.get(), &Tray::replaced, window, [window] {
                if (!window->isVisible())
                    QCoreApplication::quit();
            });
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
