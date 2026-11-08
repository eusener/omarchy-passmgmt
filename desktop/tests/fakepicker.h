#pragma once

#include <QStringList>

#include "filepicker.h"

// Answers every dialog at once with the configured path, and records what
// was asked, so tests can drive the import, export and backup flows.
class FakePicker : public FilePicker {
    Q_OBJECT

public:
    QString path;
    QString folder;
    QStringList asked;

    void saveFile(const QString &, const QString &suggestedName, const QString &, const QString &pattern,
                  Callback cb) override {
        asked << "save:" + suggestedName + ":" + pattern;
        cb(path);
    }
    void openFile(const QString &, const QString &, const QStringList &patterns, Callback cb) override {
        asked << "open:" + patterns.join(" ");
        cb(path);
    }
    void openFolder(const QString &, Callback cb) override {
        asked << "folder";
        cb(folder);
    }
};
