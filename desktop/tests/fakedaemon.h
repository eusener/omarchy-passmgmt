#pragma once

#include <QJsonValue>
#include <QList>
#include <QPair>
#include <QSet>

#include "daemonclient.h"

// Responde na hora, com respostas configuradas por método, e registra as chamadas.
class FakeDaemon : public DaemonClient {
    Q_OBJECT

public:
    QHash<QString, QJsonValue> results;
    QHash<QString, QString> errors;
    // Error code per method; the default is -32005 (UNLOCK_FAILED).
    QHash<QString, int> errorCodes;
    QList<QPair<QString, QJsonValue>> calls;
    // Methods that only answer on release(), like a slow daemon.
    QSet<QString> held;
    bool connected = true;

    void call(const QString &method, const QJsonValue &params, Callback callback) override {
        calls.append({method, params});
        if (held.contains(method)) {
            m_waiting.append({method, callback});
            return;
        }
        answer(method, callback);
    }
    void release(const QString &method) {
        held.remove(method);
        const auto waiting = m_waiting;
        m_waiting.clear();
        for (const auto &w : waiting)
            if (w.first == method)
                answer(w.first, w.second);
            else
                m_waiting.append(w);
    }
    void answer(const QString &method, const Callback &callback) {
        callback(results.value(method), errors.value(method), errors.contains(method) ? errorCodes.value(method, -32005) : 0);
    }
    bool isConnected() const override { return connected; }
    void notify(const QString &method, const QJsonValue &params = {}) { emit notification(method, params); }
    bool called(const QString &method) const {
        for (const auto &c : calls)
            if (c.first == method)
                return true;
        return false;
    }

private:
    QList<QPair<QString, Callback>> m_waiting;
};

