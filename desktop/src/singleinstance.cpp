#include "singleinstance.h"

#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDebug>

namespace {
const QString objectPath = QStringLiteral("/dev/omapasswd/Gui");
const QString interfaceName = QStringLiteral("dev.omapasswd.Gui");
}

SingleInstance::SingleInstance(const QDBusConnection &bus, const QString &service, QObject *parent)
    : QObject(parent), m_bus(bus), m_service(service) {}

SingleInstance::~SingleInstance() {
    if (m_owner) {
        m_bus.unregisterObject(objectPath);
        m_bus.unregisterService(m_service);
    }
}

SingleInstance::Result SingleInstance::claim(int timeoutMs) {
    if (!m_bus.isConnected()) {
        qWarning() << "omapasswd: no session bus; running without the single instance check";
        return Primary;
    }
    // The object goes up before the name, so a caller that sees the name
    // always finds Show().
    m_bus.registerObject(objectPath, this, QDBusConnection::ExportScriptableSlots);
    if (m_bus.registerService(m_service)) {
        m_owner = true;
        return Primary;
    }
    m_bus.unregisterObject(objectPath);

    QDBusMessage call = QDBusMessage::createMethodCall(m_service, objectPath, interfaceName, QStringLiteral("Show"));
    const QDBusMessage reply = m_bus.call(call, QDBus::Block, timeoutMs);
    if (reply.type() == QDBusMessage::ReplyMessage)
        return Forwarded;
    qWarning().noquote() << "omapasswd: the running instance did not answer (" + reply.errorMessage()
                                + "); opening a window without the tray icon";
    return Unresponsive;
}

void SingleInstance::Show() { emit showRequested(); }
