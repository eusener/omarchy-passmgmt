#pragma once

#include <QJsonValue>
#include <QList>
#include <QPair>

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

    void call(const QString &method, const QJsonValue &params, Callback callback) override {
        calls.append({method, params});
        callback(results.value(method), errors.value(method), errors.contains(method) ? errorCodes.value(method, -32005) : 0);
    }
    bool isConnected() const override { return true; }
    void notify(const QString &method, const QJsonValue &params = {}) { emit notification(method, params); }
    bool called(const QString &method) const {
        for (const auto &c : calls)
            if (c.first == method)
                return true;
        return false;
    }
};

