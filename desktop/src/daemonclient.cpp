#include "daemonclient.h"

#include <QDir>
#include <QJsonDocument>
#include <QJsonObject>
#include <unistd.h>

SocketDaemonClient::SocketDaemonClient(const QString &socketPath, QObject *parent)
    : DaemonClient(parent), m_path(socketPath) {
    m_retry.setInterval(1000);
    m_retry.setSingleShot(true);
    connect(&m_retry, &QTimer::timeout, this, &SocketDaemonClient::connectNow);
    connect(&m_socket, &QLocalSocket::connected, this, [this] {
        // The first message declares the role; everything waits until it is answered.
        const qint64 id = m_nextId++;
        m_pending.insert(id, [this](const QJsonValue &, const QString &error, int) {
            if (!error.isEmpty())
                return;
            m_ready = true;
            emit connectedChanged();
            const auto queued = m_queue;
            m_queue.clear();
            for (const auto &[qid, method, params] : queued)
                send(qid, method, params);
        });
        send(id, "hello", QJsonObject{{"role", "gui"}, {"client", "omapasswd-gui"}});
    });
    connect(&m_socket, &QLocalSocket::disconnected, this, [this] {
        const bool was = m_ready;
        m_ready = false;
        for (auto it = m_pending.begin(); it != m_pending.end(); ++it)
            it.value()({}, tr("Connection to the omapasswd service was lost"), -1);
        m_pending.clear();
        if (was)
            emit connectedChanged();
        m_retry.start();
    });
    connect(&m_socket, &QLocalSocket::errorOccurred, this, [this] {
        if (m_socket.state() == QLocalSocket::UnconnectedState)
            m_retry.start();
    });
    connect(&m_socket, &QLocalSocket::readyRead, this, &SocketDaemonClient::onReadyRead);
    connectNow();
}

SocketDaemonClient::~SocketDaemonClient() {
    // Members die in reverse order, so m_socket outlives m_pending and m_retry;
    // its destructor closes the connection and would emit disconnected into a
    // lambda that touches them. Pending callbacks may also capture QML objects
    // already gone at shutdown, so they are dropped without being called.
    disconnect(&m_socket, nullptr, this, nullptr);
    m_socket.abort();
}

QString SocketDaemonClient::defaultSocketPath() {
    const QString custom = qEnvironmentVariable("OMAPASSWD_RUNTIME_DIR");
    if (!custom.isEmpty())
        return custom + "/daemon.sock";
    QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtime.isEmpty())
        runtime = QString("/tmp/omapasswd-%1").arg(getuid());
    return runtime + "/omapasswd/daemon.sock";
}

void SocketDaemonClient::connectNow() {
    if (m_socket.state() != QLocalSocket::UnconnectedState)
        return;
    m_socket.connectToServer(m_path);
}

void SocketDaemonClient::send(qint64 id, const QString &method, const QJsonValue &params) {
    QJsonObject request{{"jsonrpc", "2.0"}, {"id", id}, {"method", method}, {"params", params}};
    m_socket.write(QJsonDocument(request).toJson(QJsonDocument::Compact) + '\n');
    // The answer to a request is often the last thing sent before quitting.
    m_socket.flush();
}

void SocketDaemonClient::call(const QString &method, const QJsonValue &params, Callback callback) {
    const qint64 id = m_nextId++;
    m_pending.insert(id, std::move(callback));
    if (m_ready)
        send(id, method, params);
    else
        m_queue.append({id, method, params});
}

void SocketDaemonClient::onReadyRead() {
    m_buffer += m_socket.readAll();
    int newline;
    while ((newline = m_buffer.indexOf('\n')) >= 0) {
        const QByteArray line = m_buffer.left(newline);
        m_buffer.remove(0, newline + 1);
        const QJsonObject message = QJsonDocument::fromJson(line).object();
        if (!message.contains("id")) {
            emit notification(message.value("method").toString(), message.value("params"));
            continue;
        }
        const qint64 id = message.value("id").toInteger();
        const auto callback = m_pending.take(id);
        if (!callback)
            continue;
        const QJsonObject error = message.value("error").toObject();
        callback(message.value("result"), error.value("message").toString(), error.value("code").toInt());
    }
}
