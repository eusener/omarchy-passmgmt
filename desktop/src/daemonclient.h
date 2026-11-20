#pragma once

#include <QHash>
#include <QJsonValue>
#include <QLocalSocket>
#include <QObject>
#include <QTimer>
#include <functional>

// The daemon owns every key and every decrypted item; the app only asks it
// things over JSON-RPC. The interface is abstract so tests can inject a fake.
class DaemonClient : public QObject {
    Q_OBJECT

public:
    using Callback = std::function<void(const QJsonValue &result, const QString &error, int code)>;

    explicit DaemonClient(QObject *parent = nullptr) : QObject(parent) {}
    virtual void call(const QString &method, const QJsonValue &params, Callback callback) = 0;
    virtual bool isConnected() const = 0;

signals:
    void notification(const QString &method, const QJsonValue &params);
    void connectedChanged();
};

// JSON-RPC over the daemon's Unix socket, one message per line. Reconnects
// on its own, so the app survives a daemon restart.
class SocketDaemonClient : public DaemonClient {
    Q_OBJECT

public:
    explicit SocketDaemonClient(const QString &socketPath, QObject *parent = nullptr);
    ~SocketDaemonClient() override;
    void call(const QString &method, const QJsonValue &params, Callback callback) override;
    bool isConnected() const override { return m_ready; }

    static QString defaultSocketPath();

private:
    void connectNow();
    void onReadyRead();
    void send(qint64 id, const QString &method, const QJsonValue &params);

    QString m_path;
    QLocalSocket m_socket;
    QTimer m_retry;
    QByteArray m_buffer;
    qint64 m_nextId = 1;
    bool m_ready = false;
    QHash<qint64, Callback> m_pending;
    QList<std::tuple<qint64, QString, QJsonValue>> m_queue;
};
