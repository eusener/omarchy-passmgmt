// omapasswd-gui — janela do gerenciador de senhas omapasswd para o Omarchy.

#include <QGuiApplication>
#include <QQuickWindow>
#include <QTimer>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QUrl>

#include "appearance.h"

#ifndef OMAPASSWD_VERSION
#define OMAPASSWD_VERSION "0.0.0"
#endif
#include "backend.h"
#include "daemonclient.h"
#include "portalfilepicker.h"
#include "theme.h"
#include "translator.h"

int main(int argc, char *argv[]) {
    QGuiApplication app(argc, argv);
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
    // pedido do daemon (aprovar terminal, SSH, passkey).
    const QStringList args = app.arguments();
    const bool quick = args.contains("--quick");
    const int promptIndex = args.indexOf("--prompt");
    const QString promptId = promptIndex >= 0 && promptIndex + 1 < args.size() ? args.at(promptIndex + 1) : QString();
    if (quick)
        app.setDesktopFileName("omapasswd-quick");

    Theme theme;
    SocketDaemonClient daemon(SocketDaemonClient::defaultSocketPath());
    Backend backend(&daemon, nullptr, promptId);
    PortalFilePicker picker;
    backend.setFilePicker(&picker);

    QQmlApplicationEngine engine;
    QObject::connect(&translator, &Translator::changed, &engine, &QQmlEngine::retranslate);
    engine.rootContext()->setContextProperty("translator", &translator);
    engine.rootContext()->setContextProperty("theme", &theme);
    engine.rootContext()->setContextProperty("backend", &backend);
    engine.rootContext()->setContextProperty("quickMode", quick);
    engine.rootContext()->setContextProperty("promptOnly", promptId);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty())
        return 1;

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
