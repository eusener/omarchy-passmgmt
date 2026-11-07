#pragma once

#include <QObject>

// Placeholder for the daemon client. Task 8.1 replaces this with the JSON-RPC
// client that talks to the omapasswd daemon over its Unix socket.
class Backend : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool locked READ locked NOTIFY lockedChanged)

public:
    explicit Backend(QObject *parent = nullptr) : QObject(parent) {}

    bool locked() const { return m_locked; }

signals:
    void lockedChanged();

private:
    bool m_locked = true;
};
