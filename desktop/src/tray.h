#pragma once

#include <QColor>
#include <QDBusConnection>
#include <QObject>

class Backend;
class QAction;
class QDBusServiceWatcher;
class QMenu;
class QSystemTrayIcon;

// Opens the quick access panel, in its own process like the global shortcut.
class QuickLauncher {
public:
    virtual ~QuickLauncher() = default;
    virtual void startQuick() = 0;
};

class ProcessQuickLauncher : public QuickLauncher {
public:
    void startQuick() override;
};

// The icon in the bar's tray (StatusNotifierItem): shows whether the vault is
// locked and offers the main actions. It is active while the "tray" setting is
// on and the session has a StatusNotifierWatcher (the Omarchy bar provides
// one); only then closing the main window hides it instead of quitting.
//
// Only one desktop app shows an icon: the daemon's status says which one owns
// the background, and whoever shows the icon holds the TrayName bus name.
class Tray : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool active READ active NOTIFY activeChanged)

public:
    static inline const QString WatcherService = QStringLiteral("org.kde.StatusNotifierWatcher");
    static inline const QString TrayName = QStringLiteral("dev.omapasswd.Tray");

    Tray(Backend *backend, QuickLauncher *launcher, const QDBusConnection &bus = QDBusConnection::sessionBus(),
         const QString &watcherService = WatcherService, QObject *parent = nullptr, const QString &trayName = TrayName);
    ~Tray() override;

    bool enabled() const { return m_enabled; }
    // From the daemon's settings; true until they arrive.
    void setEnabled(bool enabled);
    bool settingsKnown() const { return m_settingsKnown; }
    // A StatusNotifierWatcher is on the bus.
    bool available() const { return m_available; }
    // The background is this app's: chosen, or standing in for the new one.
    bool chosen() const { return m_chosen || m_fallback; }
    // `--fallback`: the new app failed to start, so this one shows the icon
    // until the choice changes.
    void setFallback();
    bool active() const { return wanted() && m_owned; }

    // The icon follows the Omarchy theme's foreground color.
    void setColor(const QColor &color);
    // The menu follows the Omarchy language.
    void retranslate();

    // For tests: the menu, the icon drawn ("locked" or "unlocked") and how many
    // times the icon was registered with the bar.
    QMenu *menu() const { return m_menu; }
    QString iconState() const { return m_iconState; }
    int registrations() const { return m_registrations; }
    bool iconShown() const { return m_shown; }

signals:
    void activeChanged();
    void availableChanged();
    void settingsArrived();
    void showWindowRequested();
    void toggleWindowRequested();
    void quitRequested();
    // The other app took over the background.
    void replaced();

private:
    bool wanted() const { return m_enabled && m_available && chosen(); }
    void setAvailable(bool available);
    void followChoice();
    void updateOwnership();
    void updateState();
    void updateIcon();
    void apply(bool wasActive);

    Backend *m_backend;
    QuickLauncher *m_launcher;
    QSystemTrayIcon *m_icon;
    QMenu *m_menu;
    QAction *m_open, *m_quick, *m_lock, *m_unlock, *m_sync, *m_quit;
    QDBusServiceWatcher *m_watcher;
    QColor m_color = QColor("#dad4e4");
    QString m_iconState;
    bool m_enabled = true;
    bool m_settingsKnown = false;
    bool m_available = false;
    QDBusConnection m_bus;
    QString m_trayName;
    bool m_chosen = true;
    bool m_fallback = false;
    bool m_requested = false; // the bus name, owned or waiting for it
    bool m_owned = false;
    bool m_shown = false;
    int m_registrations = 0;
};

// How `omapasswd-gui --tray` (the session start) decides whether to stay: it
// waits for the daemon's settings (the "tray" option) and then for the bar's
// StatusNotifierWatcher, which may come up after the app. `finished(false)`
// means "exit without a window": the option is off, the background belongs to
// the other app, or no tray showed up.
class TrayStartup : public QObject {
    Q_OBJECT

public:
    static constexpr int SettingsWaitMs = 10000;
    static constexpr int WatcherWaitMs = 30000;

    TrayStartup(Tray *tray, int settingsWaitMs = SettingsWaitMs, int watcherWaitMs = WatcherWaitMs,
                QObject *parent = nullptr);
    void start();

signals:
    void finished(bool stay);

private:
    void settingsReady();
    void finish(bool stay);

    Tray *m_tray;
    int m_settingsWaitMs, m_watcherWaitMs;
    bool m_settingsDone = false, m_done = false;
};
