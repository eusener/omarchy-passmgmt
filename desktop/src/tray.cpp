#include "tray.h"

#include <QAction>
#include <QCoreApplication>
#include <QDBusConnectionInterface>
#include <QDBusServiceWatcher>
#include <QFile>
#include <QIcon>
#include <QMenu>
#include <QPainter>
#include <QPixmap>
#include <QProcess>
#include <QSvgRenderer>
#include <QSystemTrayIcon>
#include <QTimer>

#include "backend.h"

void ProcessQuickLauncher::startQuick() {
    QProcess::startDetached(QCoreApplication::applicationFilePath(), {QStringLiteral("--quick")});
}

Tray::Tray(Backend *backend, QuickLauncher *launcher, const QDBusConnection &bus, const QString &watcherService,
           QObject *parent)
    : QObject(parent), m_backend(backend), m_launcher(launcher) {
    m_menu = new QMenu();
    auto add = [this](const char *name) {
        auto *a = m_menu->addAction(QString());
        a->setObjectName(QString::fromLatin1(name));
        return a;
    };
    m_open = add("trayOpen");
    m_quick = add("trayQuick");
    m_lock = add("trayLock");
    m_unlock = add("trayUnlock");
    m_sync = add("traySync");
    m_menu->addSeparator();
    m_quit = add("trayQuit");
    connect(m_open, &QAction::triggered, this, &Tray::showWindowRequested);
    connect(m_unlock, &QAction::triggered, m_backend, &Backend::showUnlock);
    connect(m_backend, &Backend::unlockNeedsWindow, this, &Tray::showWindowRequested);
    connect(m_quick, &QAction::triggered, this, [this] { m_launcher->startQuick(); });
    connect(m_lock, &QAction::triggered, m_backend, &Backend::lock);
    connect(m_sync, &QAction::triggered, m_backend, &Backend::sync);
    connect(m_quit, &QAction::triggered, this, &Tray::quitRequested);

    m_icon = new QSystemTrayIcon(this);
    m_icon->setToolTip(QStringLiteral("omapasswd"));
    m_icon->setContextMenu(m_menu);
    retranslate();
    connect(m_icon, &QSystemTrayIcon::activated, this, [this](QSystemTrayIcon::ActivationReason reason) {
        if (reason == QSystemTrayIcon::Trigger)
            emit toggleWindowRequested();
    });

    // The state changes in the same turn as the daemon's event: no timer.
    connect(m_backend, &Backend::stateChanged, this, &Tray::updateState);
    connect(m_backend, &Backend::settingsChanged, this, [this] {
        const QVariantMap s = m_backend->settings();
        if (s.isEmpty())
            return;
        const bool first = !m_settingsKnown;
        m_settingsKnown = true;
        setEnabled(s.value(QStringLiteral("tray"), true).toBool());
        if (first)
            emit settingsArrived();
    });

    // The bar can start after the app, or restart: follow the watcher.
    m_watcher = new QDBusServiceWatcher(watcherService, bus,
                                        QDBusServiceWatcher::WatchForRegistration | QDBusServiceWatcher::WatchForUnregistration,
                                        this);
    connect(m_watcher, &QDBusServiceWatcher::serviceRegistered, this, [this] {
        if (m_available && m_shown) {
            // A new watcher (the bar restarted) knows nothing about us.
            m_icon->hide();
            m_icon->show();
            ++m_registrations;
        }
        setAvailable(true);
    });
    connect(m_watcher, &QDBusServiceWatcher::serviceUnregistered, this, [this] { setAvailable(false); });
    m_available = bus.isConnected() && bus.interface() && bus.interface()->isServiceRegistered(watcherService).value();

    updateState();
    apply(false);
}

Tray::~Tray() { delete m_menu; }

void Tray::retranslate() {
    m_open->setText(tr("Open omapasswd"));
    m_quick->setText(tr("Quick access"));
    m_lock->setText(tr("Lock"));
    m_unlock->setText(tr("Unlock"));
    m_sync->setText(tr("Sync now"));
    m_quit->setText(tr("Quit"));
    m_icon->setToolTip(m_iconState == QLatin1String("locked") ? tr("omapasswd: locked") : tr("omapasswd: unlocked"));
}

void Tray::setEnabled(bool enabled) {
    if (enabled == m_enabled)
        return;
    const bool wasActive = active();
    m_enabled = enabled;
    // Turning the icon off with the window hidden would leave the app with no
    // way to be seen or closed: the window comes back first.
    if (wasActive && !enabled)
        emit showWindowRequested();
    apply(wasActive);
}

void Tray::setAvailable(bool available) {
    if (available == m_available)
        return;
    const bool wasActive = active();
    m_available = available;
    emit availableChanged();
    apply(wasActive);
}

void Tray::setColor(const QColor &color) {
    if (!color.isValid() || color == m_color)
        return;
    m_color = color;
    m_iconState.clear();
    updateState();
}

void Tray::apply(bool wasActive) {
    if (active() && !m_shown) {
        m_icon->show();
        m_shown = true;
        ++m_registrations;
    } else if (!active() && m_shown) {
        m_icon->hide();
        m_shown = false;
    }
    if (wasActive != active())
        emit activeChanged();
}

void Tray::updateState() {
    const bool locked = m_backend->locked();
    m_lock->setVisible(!locked);
    m_unlock->setVisible(locked);
    m_sync->setEnabled(!locked);
    const QString state = locked ? QStringLiteral("locked") : QStringLiteral("unlocked");
    if (state != m_iconState) {
        m_iconState = state;
        updateIcon();
    }
}

void Tray::updateIcon() {
    QFile file(QStringLiteral(":/icons/omapasswd-tray-%1.svg").arg(m_iconState));
    if (!file.open(QIODevice::ReadOnly))
        return;
    QByteArray svg = file.readAll();
    svg.replace("currentColor", m_color.name().toLatin1());
    QSvgRenderer renderer(svg);
    QIcon icon;
    for (int size : {16, 22, 24, 32, 48, 64}) {
        QPixmap pixmap(size, size);
        pixmap.fill(Qt::transparent);
        QPainter painter(&pixmap);
        renderer.render(&painter);
        icon.addPixmap(pixmap);
    }
    m_icon->setIcon(icon);
    retranslate();
}

TrayStartup::TrayStartup(Tray *tray, int settingsWaitMs, int watcherWaitMs, QObject *parent)
    : QObject(parent), m_tray(tray), m_settingsWaitMs(settingsWaitMs), m_watcherWaitMs(watcherWaitMs) {}

void TrayStartup::start() {
    if (m_tray->settingsKnown()) {
        settingsReady();
        return;
    }
    connect(m_tray, &Tray::settingsArrived, this, &TrayStartup::settingsReady);
    // The daemon starts on the socket's first connection; without an answer,
    // the default (on) holds.
    QTimer::singleShot(m_settingsWaitMs, this, &TrayStartup::settingsReady);
}

void TrayStartup::settingsReady() {
    if (m_settingsDone || m_done)
        return;
    m_settingsDone = true;
    if (!m_tray->enabled()) {
        qInfo("omapasswd: tray icon is off; not staying in the background");
        finish(false);
        return;
    }
    if (m_tray->available()) {
        finish(true);
        return;
    }
    connect(m_tray, &Tray::availableChanged, this, [this] {
        if (m_tray->available())
            finish(true);
    });
    QTimer::singleShot(m_watcherWaitMs, this, [this] {
        if (!m_tray->available()) {
            qInfo("omapasswd: no tray in this session; not staying in the background");
            finish(false);
        }
    });
}

void TrayStartup::finish(bool stay) {
    if (m_done)
        return;
    m_done = true;
    emit finished(stay);
}
