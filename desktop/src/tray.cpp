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
    // The command opens whichever app owns the background.
    if (!QProcess::startDetached(QStringLiteral("omapasswd"), {QStringLiteral("quick")}))
        QProcess::startDetached(QCoreApplication::applicationFilePath(), {QStringLiteral("--quick")});
}

Tray::Tray(Backend *backend, QuickLauncher *launcher, const QDBusConnection &bus, const QString &watcherService,
           QObject *parent, const QString &trayName)
    : QObject(parent), m_backend(backend), m_launcher(launcher), m_bus(bus), m_trayName(trayName) {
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
    connect(m_backend, &Backend::stateChanged, this, &Tray::followChoice);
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

    if (m_bus.interface())
        connect(m_bus.interface(), &QDBusConnectionInterface::serviceRegistered, this, [this](const QString &name) {
            // The other app let go of the name this one was waiting for.
            if (name != m_trayName || !m_requested || m_owned)
                return;
            const bool wasActive = active();
            m_owned = true;
            apply(wasActive);
        });

    m_chosen = m_backend->ownsBackground();
    updateState();
    apply(false);
}

Tray::~Tray() {
    m_enabled = false;
    updateOwnership();
    delete m_menu;
}

void Tray::setFallback() {
    const bool wasActive = active();
    m_fallback = true;
    apply(wasActive);
}

void Tray::followChoice() {
    const bool wasActive = active(), wasChosen = chosen();
    m_chosen = m_backend->ownsBackground();
    // Chosen again: standing in is over, and the next change is obeyed.
    if (m_chosen && m_backend->statusKnown())
        m_fallback = false;
    apply(wasActive);
    if (wasChosen && !chosen())
        emit replaced();
}

void Tray::updateOwnership() {
    if (wanted() == m_requested || !m_bus.interface())
        return;
    m_requested = wanted();
    if (m_requested) {
        const auto reply = m_bus.interface()->registerService(m_trayName, QDBusConnectionInterface::QueueService,
                                                              QDBusConnectionInterface::DontAllowReplacement);
        m_owned = reply.value() == QDBusConnectionInterface::ServiceRegistered;
    } else {
        m_owned = false;
        m_bus.interface()->unregisterService(m_trayName);
    }
}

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
    updateOwnership();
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
    if (!m_tray->chosen()) {
        qInfo("omapasswd: the other app owns the background; not staying");
        finish(false);
        return;
    }
    if (m_tray->active()) {
        finish(true);
        return;
    }
    connect(m_tray, &Tray::activeChanged, this, [this] {
        if (m_tray->active())
            finish(true);
    });
    QTimer::singleShot(m_watcherWaitMs, this, [this] {
        if (!m_tray->active()) {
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
