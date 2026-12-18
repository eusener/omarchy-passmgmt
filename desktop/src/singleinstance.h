#pragma once

#include <QDBusConnection>
#include <QObject>

// One main window per session. The first process owns dev.omapasswd.Gui on
// the session bus; a later one (the launcher, `omapasswd-gui`) asks it to
// show its window and exits. The quick panel and daemon prompts never claim.
class SingleInstance : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "dev.omapasswd.Gui")

public:
    enum Result {
        // This process owns the name and serves Show().
        Primary,
        // Another instance answered Show(): this process should exit.
        Forwarded,
        // Another instance owns the name but did not answer in time: this
        // process opens its own window, without the tray icon.
        Unresponsive,
    };

    static constexpr int DefaultTimeoutMs = 5000;

    explicit SingleInstance(const QDBusConnection &bus = QDBusConnection::sessionBus(),
                            const QString &service = QStringLiteral("dev.omapasswd.Gui"), QObject *parent = nullptr);
    ~SingleInstance() override;

    Result claim(int timeoutMs = DefaultTimeoutMs);

public slots:
    // Called over D-Bus by the next instance.
    Q_SCRIPTABLE void Show();

signals:
    void showRequested();

private:
    QDBusConnection m_bus;
    QString m_service;
    bool m_owner = false;
};
