#pragma once

#include <QObject>
#include <QString>
#include <functional>

// Save dialogs go through the xdg-desktop-portal, never QFileDialog. The
// interface is abstract so tests can answer with a path of their own.
class FilePicker : public QObject {
    Q_OBJECT

public:
    using Callback = std::function<void(const QString &path)>;

    explicit FilePicker(QObject *parent = nullptr) : QObject(parent) {}
    // Calls back with an empty path when the user cancels.
    virtual void saveFile(const QString &title, const QString &suggestedName, const QString &filterName,
                          const QString &filterPattern, Callback callback) = 0;
};
