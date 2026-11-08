#include "portalfilepicker.h"

#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QUrl>

namespace {
// a(sa(us)): filter name and a list of (type, pattern), type 0 = glob.
struct FilterRule {
    uint type;
    QString pattern;
};
struct Filter {
    QString name;
    QList<FilterRule> rules;
};
}  // namespace

Q_DECLARE_METATYPE(FilterRule)
Q_DECLARE_METATYPE(Filter)
Q_DECLARE_METATYPE(QList<Filter>)

QDBusArgument &operator<<(QDBusArgument &a, const FilterRule &r) {
    a.beginStructure();
    a << r.type << r.pattern;
    a.endStructure();
    return a;
}
const QDBusArgument &operator>>(const QDBusArgument &a, FilterRule &r) {
    a.beginStructure();
    a >> r.type >> r.pattern;
    a.endStructure();
    return a;
}
QDBusArgument &operator<<(QDBusArgument &a, const Filter &f) {
    a.beginStructure();
    a << f.name << f.rules;
    a.endStructure();
    return a;
}
const QDBusArgument &operator>>(const QDBusArgument &a, Filter &f) {
    a.beginStructure();
    a >> f.name >> f.rules;
    a.endStructure();
    return a;
}

PortalFilePicker::PortalFilePicker(QObject *parent) : FilePicker(parent) {
    qDBusRegisterMetaType<FilterRule>();
    qDBusRegisterMetaType<QList<FilterRule>>();
    qDBusRegisterMetaType<Filter>();
    qDBusRegisterMetaType<QList<Filter>>();
}

void PortalFilePicker::saveFile(const QString &title, const QString &suggestedName, const QString &filterName,
                                const QString &filterPattern, Callback callback) {
    QVariantMap options;
    options.insert("current_name", suggestedName);
    const QList<Filter> filters{Filter{filterName, {FilterRule{0, filterPattern}}}};
    options.insert("filters", QVariant::fromValue(filters));
    request("SaveFile", title, options, std::move(callback));
}

void PortalFilePicker::openFile(const QString &title, const QString &filterName, const QStringList &filterPatterns,
                                Callback callback) {
    QList<FilterRule> rules;
    for (const QString &pattern : filterPatterns)
        rules.append(FilterRule{0, pattern});
    QVariantMap options;
    options.insert("filters", QVariant::fromValue(QList<Filter>{Filter{filterName, rules}}));
    request("OpenFile", title, options, std::move(callback));
}

void PortalFilePicker::openFolder(const QString &title, Callback callback) {
    QVariantMap options;
    options.insert("directory", true);
    request("OpenFile", title, options, std::move(callback));
}

void PortalFilePicker::request(const QString &method, const QString &title, QVariantMap options, Callback callback) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        callback({});
        return;
    }
    const QString token = QStringLiteral("omapasswd%1").arg(++m_counter);
    QString sender = bus.baseService().mid(1);
    sender.replace('.', '_');
    if (!m_requestPath.isEmpty())
        bus.disconnect("org.freedesktop.portal.Desktop", m_requestPath, "org.freedesktop.portal.Request", "Response",
                       this, SLOT(onResponse(uint, QVariantMap)));
    m_requestPath = QStringLiteral("/org/freedesktop/portal/desktop/request/%1/%2").arg(sender, token);
    m_pending = std::move(callback);
    bus.connect("org.freedesktop.portal.Desktop", m_requestPath, "org.freedesktop.portal.Request", "Response", this,
                SLOT(onResponse(uint, QVariantMap)));

    options.insert("handle_token", token);
    options.insert("modal", true);
    QDBusMessage call = QDBusMessage::createMethodCall("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop",
                                                       "org.freedesktop.portal.FileChooser", method);
    call << QString() << title << options;
    const QDBusMessage reply = bus.call(call);
    if (reply.type() == QDBusMessage::ErrorMessage && m_pending) {
        auto cb = std::move(m_pending);
        m_pending = nullptr;
        cb({});
    }
}

void PortalFilePicker::onResponse(uint response, const QVariantMap &results) {
    if (!m_pending)
        return;
    auto cb = std::move(m_pending);
    m_pending = nullptr;
    const QStringList uris = results.value("uris").toStringList();
    cb(response == 0 && !uris.isEmpty() ? QUrl(uris.first()).toLocalFile() : QString());
}
