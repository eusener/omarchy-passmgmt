#pragma once

#include <QDBusObjectPath>
#include <QVariantMap>

#include "filepicker.h"

// org.freedesktop.portal.FileChooser over D-Bus. The portal answers on a
// Request object; its path is predictable from our bus name and a token, so
// we subscribe before calling and can't miss a fast answer.
class PortalFilePicker : public FilePicker {
    Q_OBJECT

public:
    explicit PortalFilePicker(QObject *parent = nullptr);
    void saveFile(const QString &title, const QString &suggestedName, const QString &filterName,
                  const QString &filterPattern, Callback callback) override;
    void openFile(const QString &title, const QString &filterName, const QStringList &filterPatterns,
                  Callback callback) override;
    void openFolder(const QString &title, Callback callback) override;

private slots:
    void onResponse(uint response, const QVariantMap &results);

private:
    void request(const QString &method, const QString &title, QVariantMap options, Callback callback);

    Callback m_pending;
    QString m_requestPath;
    int m_counter = 0;
};
