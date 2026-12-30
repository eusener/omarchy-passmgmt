// Drives the real QML offscreen against a fake daemon: keyboard navigation,
// shortcuts, approvals and the visible failure states. With OMAPASSWD_SHOTS=<dir>
// it also saves a screenshot of every state it reaches.

#include <QClipboard>
#include <QDateTime>
#include <QDir>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSettings>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QtTest>

#include <algorithm>
#include <cmath>
#include <cstdio>

#include "appearance.h"
#include "backend.h"
#include "fakedaemon.h"
#include "fakepicker.h"
#include "theme.h"
#include "translator.h"
#include "tray.h"

#include <QDBusConnection>

namespace {

QJsonObject summary(const char *id, const char *title, const char *user, bool pending = false) {
    return {{"vault_id", "v1"}, {"vault", "Pessoal"}, {"id", id}, {"title", title}, {"kind", "login"},
            {"username", user}, {"favorite", false}, {"pending", pending}};
}

void unlocked(FakeDaemon &d) {
    d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}, {"wayland", true}, {"screen_lock_integration", true}};
    d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}}};
    d.results["list"] = QJsonArray{summary("i1", "Banco Exemplo", "maria"), summary("i2", "GitHub", "maria.dev", true),
                                   summary("i3", "Streaming", "familia@exemplo.com")};
    d.results["get"] = QJsonObject{
        {"vault_id", "v1"},
        {"pending", true},
        {"item", QJsonObject{{"id", "i2"}, {"title", "GitHub"}, {"favorite", true}, {"notes", "Conta principal."},
                             {"tags", QJsonArray{"trabalho"}},
                             {"data", QJsonObject{{"type", "login"}, {"username", "maria.dev"}, {"password", "••••••"},
                                                  {"urls", QJsonArray{QJsonObject{{"url", "https://github.com"}}}}}}}}};
    d.results["copy"] = QJsonObject{{"copied", "password"}, {"clear_after_secs", 90}};
    d.results["search"] = QJsonArray{summary("i2", "GitHub", "maria.dev", true)};
    d.results["integrity"] = QJsonArray{};
}

// Ana, dona do cofre Família, compartilhado com a Bia.
void anaWithFamily(FakeDaemon &d) {
    unlocked(d);
    d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}},
                                     QJsonObject{{"vault_id", "v2"}, {"name", "Família"}, {"permission", "manage"}, {"shared", true}}};
    d.results["vault.members"] = QJsonObject{
        {"vault_id", "v2"}, {"can_manage", true}, {"promotions", QJsonArray{}},
        {"members", QJsonArray{QJsonObject{{"account_id", "a1"}, {"email", "ana@exemplo.com"}, {"permission", "manage"},
                                           {"you", true}, {"creator", true}},
                               QJsonObject{{"account_id", "a2"}, {"email", "bia@exemplo.com"}, {"permission", "write"},
                                           {"you", false}, {"creator", false}}}}};
}

// Bia, que recebeu o cofre Família só para leitura e tem outro cofre à espera.
void biaReadOnly(FakeDaemon &d) {
    unlocked(d);
    d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}},
                                     QJsonObject{{"vault_id", "v2"}, {"name", "Família"}, {"permission", "read"}, {"shared", true}}};
    QJsonObject familyItem{{"vault_id", "v2"}, {"vault", "Família"}, {"id", "f1"}, {"title", "Streaming da família"},
                           {"kind", "login"}, {"username", "familia@exemplo.com"}, {"favorite", false}};
    d.results["list"] = QJsonArray{summary("i1", "Banco Exemplo", "maria"), familyItem};
    d.results["get"] = QJsonObject{
        {"vault_id", "v2"},
        {"item", QJsonObject{{"id", "f1"}, {"title", "Streaming da família"},
                             {"data", QJsonObject{{"type", "login"}, {"username", "familia@exemplo.com"}, {"password", "••••••"}}}}}};
    d.results["shares.pending"] = QJsonArray{QJsonObject{{"vault_id", "v3"}, {"email", "caio@exemplo.com"},
                                                         {"fingerprint", "SHA256:9f2c 41ab 77d0 e3c1 05aa 6b19 c8e4 2d70"},
                                                         {"key_changed", false}}};
    QJsonObject status = d.results["status"].toObject();
    status["promotions"] = QJsonArray{QJsonObject{{"vault_id", "v2"}, {"vault", "Família"}, {"seq", 7},
                                                  {"email", "caio@exemplo.com"}, {"you", false}}};
    d.results["status"] = status;
}

}  // namespace


// O cofre dos mockups (docs/mockups/liquid-glass): 128 itens, os 9 primeiros
// como na tela. Os ids foram escolhidos para os avatares saírem nas mesmas
// cores do mockup (a cor vem do hash do id).
void mockupVault(FakeDaemon &d) {
    d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}, {"wayland", true}, {"screen_lock_integration", true}};
    d.results["vaults"] = QJsonArray{
        QJsonObject{{"vault_id", "pessoal-0"}, {"name", "Pessoal"}, {"permission", "manage"}, {"items", 94}},
        QJsonObject{{"vault_id", "familia-2"}, {"name", "Família"}, {"permission", "manage"}, {"shared", true}, {"items", 34}}};
    auto item = [](const char *id, const char *title, const char *kind, const char *detail, bool favorite = false) {
        return QJsonObject{{"vault_id", "pessoal-0"}, {"vault", "Pessoal"}, {"id", id}, {"title", title}, {"kind", kind},
                           {"detail", detail}, {"favorite", favorite}, {"pending", false}};
    };
    QJsonArray list{
        item("github-6", "GitHub", "login", "voce@exemplo.com"),
        item("inter-2", "Banco Inter", "login", "agência 0001 · conta corrente"),
        item("nubank-3", "Cartão Nubank", "card", "Mastercard •••• 4821"),
        item("wifi-3", "Wi-Fi Casa", "wifi_network", "WPA2 · 5 GHz"),
        item("vps-0", "servidor-vps", "ssh_key", "ed25519 · SHA256:9f2c…"),
        item("gmail-1", "Gmail", "login", "voce@exemplo.com"),
        item("receita-3", "Receita Federal", "login", "gov.br"),
        item("codigos-5", "Códigos de recuperação", "secure_note", "nota segura"),
        item("docker-0", "Docker Hub", "login", "voce")};
    // Até as contagens do mockup: 71 logins, 6 cartões, 18 notas, 3 identidades,
    // 9 redes, 4 chaves e o resto em passkeys; 12 favoritos.
    const QList<QPair<const char *, int>> rest{{"login", 71 - 5}, {"card", 6 - 1}, {"secure_note", 18 - 1}, {"identity", 3},
                                               {"wifi_network", 9 - 1}, {"ssh_key", 4 - 1}, {"passkey", 17}};
    int n = 0;
    for (const auto &[kind, count] : rest)
        for (int i = 0; i < count; ++i, ++n) {
            const QByteArray id = "extra-" + QByteArray::number(n);
            list.append(item(id.constData(), "Item", kind, "", n < 12));
        }
    d.results["list"] = list;
    d.results["get"] = QJsonObject{{"vault_id", "pessoal-0"}, {"pending", false}, {"strength", 4}, {"password_length", 20},
        {"item", QJsonObject{{"id", "github-6"}, {"title", "GitHub"}, {"favorite", true}, {"tags", QJsonArray{"dev", "trabalho"}},
                             {"updated_at", double(QDateTime::currentMSecsSinceEpoch() - 2 * 86400000LL)},
                             {"data", QJsonObject{{"type", "login"}, {"username", "voce@exemplo.com"}, {"password", "••••••"}, {"totp", "••••••"},
                                                  {"urls", QJsonArray{QJsonObject{{"url", "https://github.com"}}}}}}}}};
    d.results["totp"] = QJsonObject{{"code", "482913"}, {"remaining", 18}, {"period", 30}};
    QJsonObject breached{{"vault_id", "pessoal-0"}, {"id", "extra-90"}, {"count", 3}};
    d.results["watchtower"] = QJsonObject{
        {"breached", QJsonArray{breached, QJsonObject{{"vault_id", "pessoal-0"}, {"id", "extra-91"}}, QJsonObject{{"vault_id", "pessoal-0"}, {"id", "extra-92"}}}},
        {"reused", QJsonArray{QJsonObject{{"total", 2}, {"items", QJsonArray{QJsonObject{{"vault_id", "pessoal-0"}, {"id", "gmail-1"}},
                                                                              QJsonObject{{"vault_id", "pessoal-0"}, {"id", "docker-0"}}}}}}},
        {"weak", QJsonArray{}}, {"no_2fa", QJsonArray{}}, {"ignored", QJsonArray{}}};
    d.results["sync"] = QJsonObject{};
}

class GuiTests : public QObject {
    Q_OBJECT

    QTemporaryDir m_lang;
    FakeDaemon *m_daemon = nullptr;
    FakePicker *m_picker = nullptr;
    Backend *m_backend = nullptr;
    Theme *m_theme = nullptr;
    Translator *m_translator = nullptr;
    QQmlApplicationEngine *m_engine = nullptr;
    bool m_quit = false;
    // With a watcher name, open() also makes a Tray watching it, wired to the
    // window like main.cpp does; m_startHidden loads it as `--tray` does.
    QString m_trayWatcher;
    bool m_startHidden = false;
    Tray *m_tray = nullptr;
    struct NoLauncher : QuickLauncher {
        void startQuick() override {}
    } m_launcher;
    // Omarchy's current-theme directory: `theme` is a symlink a theme switch replaces.
    QString m_themeDir;
    // hyprctl used by the Theme; a fake one can report blur on.
    QString m_hyprctl = "/nonexistent/hyprctl";

    QQuickWindow *window() const { return qobject_cast<QQuickWindow *>(m_engine->rootObjects().first()); }

    // Looks through the QObject tree and then the visual tree: Repeater
    // delegates are only reachable through the latter. A visible item wins over
    // a hidden one with the same name.
    template <typename T = QQuickItem> T *find(const QString &name) const {
        const auto all = window()->findChildren<T *>(name);
        if constexpr (std::is_base_of_v<QQuickItem, T>)
            for (T *o : all)
                if (o->isVisible())
                    return o;
        if (!all.isEmpty())
            return all.first();
        std::function<QQuickItem *(QQuickItem *)> walk = [&](QQuickItem *item) -> QQuickItem * {
            for (QQuickItem *child : item->childItems()) {
                if (child->objectName() == name)
                    return child;
                if (QQuickItem *found = walk(child))
                    return found;
            }
            return nullptr;
        };
        return qobject_cast<T *>(walk(window()->contentItem()));
    }

    // Joins the `text` of every visible item under `root`, to assert on what is on screen.
    QString visibleText(QQuickItem *root) const {
        QStringList parts;
        std::function<void(QQuickItem *)> walk = [&](QQuickItem *item) {
            if (!item->isVisible())
                return;
            const QVariant t = item->property("text");
            if (t.typeId() == QMetaType::QString && !t.toString().isEmpty())
                parts << t.toString();
            for (QQuickItem *child : item->childItems()) walk(child);
        };
        walk(root);
        return parts.join('\n');
    }

    // Loads Main.qml with a fresh fake daemon prepared by `setup`.
    void open(std::function<void(FakeDaemon &)> setup, bool quick = false, const QString &promptOnly = {}, bool panel = false) {
        close();
        m_daemon = new FakeDaemon;
        setup(*m_daemon);
        m_backend = new Backend(m_daemon, nullptr, promptOnly);
        m_picker = new FakePicker;
        m_backend->setFilePicker(m_picker);
        m_theme = new Theme(m_themeDir.isEmpty() ? m_lang.path() + "/no-theme" : m_themeDir, nullptr, m_hyprctl);
        m_translator = new Translator(m_lang.path() + "/language");
        QCoreApplication::installTranslator(m_translator);
        if (!m_trayWatcher.isEmpty())
            m_tray = new Tray(m_backend, &m_launcher, QDBusConnection::sessionBus(), m_trayWatcher);
        m_engine = new QQmlApplicationEngine;
        m_quit = false;
        connect(m_engine, &QQmlEngine::quit, this, [this] { m_quit = true; });
        auto *ctx = m_engine->rootContext();
        ctx->setContextProperty("translator", m_translator);
        ctx->setContextProperty("theme", m_theme);
        ctx->setContextProperty("backend", m_backend);
        ctx->setContextProperty("quickMode", quick);
        ctx->setContextProperty("promptOnly", promptOnly);
        ctx->setContextProperty("panelMode", panel);
        ctx->setContextProperty("tray", m_tray);
        ctx->setContextProperty("startHidden", m_startHidden);
        m_engine->load(QUrl("qrc:/Main.qml"));
        QVERIFY(!m_engine->rootObjects().isEmpty());
        if (m_tray) {
            connect(m_tray, &Tray::showWindowRequested, window(), [this] { window()->show(); });
            m_backend->loadSettings();
        }
        if (m_startHidden)
            return;
        window()->show();
        QVERIFY(QTest::qWaitForWindowExposed(window()));
        window()->requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(window()));
        QTest::qWait(50);
    }

    void close() {
        if (m_translator)
            QCoreApplication::removeTranslator(m_translator);
        delete m_engine;
        delete m_tray;
        m_tray = nullptr;
        delete m_backend;
        delete m_picker;
        delete m_daemon;
        delete m_theme;
        delete m_translator;
        m_engine = nullptr;
        m_backend = nullptr;
        m_picker = nullptr;
        m_daemon = nullptr;
        m_theme = nullptr;
        m_translator = nullptr;
    }

    void key(int k, Qt::KeyboardModifiers mods = Qt::NoModifier) {
        QTest::keyClick(window(), Qt::Key(k), mods);
        QTest::qWait(20);
    }

    void type(const QString &text) {
        for (const QChar c : text) QTest::keyClick(window(), c.toLatin1());
        QTest::qWait(20);
    }

    void shot(const QString &name) {
        const QString dir = qEnvironmentVariable("OMAPASSWD_SHOTS");
        if (dir.isEmpty())
            return;
        QDir().mkpath(dir);
        QTest::qWait(150);
        window()->grabWindow().save(dir + "/" + name + ".png");
    }

    // Vidro ligado: um hyprctl falso com o blur ligado e um papel de parede
    // escuro (a opacidade do vidro fica na do mockup, 0,60).
    void useGlass(const QTemporaryDir &dir) {
        const QString command = dir.filePath("hyprctl");
        QFile script(command);
        QVERIFY(script.open(QIODevice::WriteOnly));
        script.write("#!/bin/sh\necho '{\"option\": \"decoration:rounding\", \"int\": 14}'\necho\n"
                     "echo '{\"option\": \"decoration:blur:enabled\", \"bool\": true}'\n");
        script.close();
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        QImage wallpaper(64, 36, QImage::Format_RGB32);
        wallpaper.fill(QColor("#130114"));
        QVERIFY(wallpaper.save(dir.filePath("background.png")));
        QVERIFY(QFile::link(dir.filePath("background.png"), dir.filePath("background")));
        m_hyprctl = command;
        m_themeDir = dir.path();
    }

    // Redimensiona e espera o quadro novo (offscreen, a captura viria antes).
    // Redimensiona e espera o quadro novo. Offscreen, só diminuir funciona:
    // aumentar deixa a cena no tamanho antigo, então as cenas usam o padrão.
    void resizeWindow(int w, int h) {
        window()->resize(w, h);
        QTRY_COMPARE(window()->width(), w);
        QTest::qWait(150);
    }

    void noGlass() {
        m_hyprctl = "/nonexistent/hyprctl";
        m_themeDir.clear();
    }

    QJsonValue lastParams(const QString &method) const {
        for (auto it = m_daemon->calls.crbegin(); it != m_daemon->calls.crend(); ++it)
            if (it->first == method)
                return it->second;
        return {};
    }

    int count(const QString &method) const {
        int n = 0;
        for (const auto &c : m_daemon->calls)
            n += c.first == method;
        return n;
    }

private slots:
    void initTestCase() {
        // Local app preferences (Settings) go to a test location, not ~/.config.
        QStandardPaths::setTestModeEnabled(true);
        QSettings().remove("appearance");
        Appearance::setup();
        QCOMPARE(Appearance::embeddedFamilies().contains("Outfit"), true);
        QCOMPARE(Appearance::embeddedFamilies().contains("JetBrains Mono"), true);
        QFile f(m_lang.path() + "/language");
        QVERIFY(f.open(QIODevice::WriteOnly));
        f.write(qgetenv("OMAPASSWD_TEST_LANGUAGE").isEmpty() ? "en\n" : qgetenv("OMAPASSWD_TEST_LANGUAGE") + "\n");
        f.close();
        // The catalogs live in the binary; the translator reads them from qrc.
        QDir().mkpath(m_lang.path());
    }

    void cleanup() {
        close();
        m_trayWatcher.clear();
        m_startHidden = false;
    }

    void closingHidesWithTheTrayAndQuitsWithout() {
        if (!QDBusConnection::sessionBus().isConnected())
            QSKIP("sem barramento de sessão (bin/test usa dbus-run-session)");
        const QString name = QStringLiteral("dev.omapasswd.TestGuiWatcher.p%1").arg(QCoreApplication::applicationPid());
        QDBusConnection watcher = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "gui-watcher");
        QVERIFY(watcher.registerService(name));
        m_trayWatcher = name;
        auto withTray = [](FakeDaemon &d) {
            unlocked(d);
            d.results["settings"] = QJsonObject{{"tray", true}};
        };
        open(withTray);
        QTRY_VERIFY(m_tray->active());
        QVERIFY(window()->property("hidesOnClose").toBool());

        // Ícone ativo: fechar só esconde, e a janela volta como estava.
        key(Qt::Key_F, Qt::ControlModifier);
        type("Git");
        // close() diz se o fechamento foi aceito: recusado, a janela só some.
        QVERIFY(!window()->close());
        QTRY_VERIFY(!window()->isVisible());
        QVERIFY(!m_quit);
        window()->show();
        QVERIFY(QTest::qWaitForWindowExposed(window()));
        QCOMPARE(find("search")->property("text").toString(), QString("Git"));

        // Desligar o ícone com a janela escondida: ela aparece antes de o ícone sumir.
        QVERIFY(!window()->close());
        QTRY_VERIFY(!window()->isVisible());
        m_daemon->results["settings.set"] = QJsonObject{{"tray", false}};
        m_backend->saveSettings(QVariantMap{{"tray", false}});
        QVERIFY(!m_tray->active());
        QTRY_VERIFY(window()->isVisible());
        QVERIFY(!window()->property("hidesOnClose").toBool());

        // Ícone desligado: o fechamento é aceito, e com ele o app encerra.
        QVERIFY(window()->close());

        m_trayWatcher.clear();
        watcher.unregisterService(name);
        QDBusConnection::disconnectFromBus("gui-watcher");
    }

    // Configurações: o ícone na bandeja vai para o daemon; o início com a sessão,
    // para o arquivo do usuário em autostart (no modo de teste do Qt, fora do ~/.config).
    void barAndSessionSwitches() {
        QFile::remove(Backend::autostartOverridePath());
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["settings"] = QJsonObject{{"auto_lock_minutes", 10}, {"clipboard_clear_secs", 90}, {"tray", true}};
            d.results["settings.set"] = QJsonObject{{"auto_lock_minutes", 10}, {"clipboard_clear_secs", 90}, {"tray", false}};
        });
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        auto click = [this](QQuickItem *item) {
            QTest::mouseClick(window(), Qt::LeftButton, {}, item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint());
        };
        auto *traySwitch = find("traySwitch");
        auto *autostartSwitch = find("autostartSwitch");
        QVERIFY(traySwitch && autostartSwitch);
        QVERIFY(traySwitch->property("checked").toBool());
        QVERIFY(autostartSwitch->property("checked").toBool());
        shot("settings-bar-session");

        click(traySwitch);
        QTRY_VERIFY(m_daemon->called("settings.set"));
        QCOMPARE(lastParams("settings.set").toObject().value("tray").toBool(), false);
        QCOMPARE(lastParams("settings.set").toObject().value("auto_lock_minutes").toInt(), 10);
        QTRY_VERIFY(!traySwitch->property("checked").toBool());

        click(autostartSwitch);
        QTRY_VERIFY(!m_backend->autostart());
        QVERIFY(QFile::exists(Backend::autostartOverridePath()));
        QVERIFY(!autostartSwitch->property("checked").toBool());
        click(autostartSwitch);
        QTRY_VERIFY(m_backend->autostart());
        QVERIFY(!QFile::exists(Backend::autostartOverridePath()));
    }

    // A extensão com o ID antigo: aviso na hora e o passo para removê-la em Configurações.
    void legacyExtensionIsReported() {
        open(unlocked);
        m_daemon->results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}, {"legacy_extension", true}};
        m_daemon->notify("legacy_extension");
        QTRY_VERIFY(visibleText(window()->contentItem()).contains("old copy of the browser extension"));
        shot("legacy-extension-toast");
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        auto *row = find("legacyExtensionRow");
        QVERIFY(row && row->isVisible());
        QVERIFY(visibleText(row).contains("jplaacjndnnlppcdgafkfepeccmhibof"));

        open(unlocked);
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        QVERIFY(!find("legacyExtensionRow")->isVisible());
    }

    void trayStartLoadsTheWindowHidden() {
        m_startHidden = true;
        open(unlocked);
        m_startHidden = false;
        QTest::qWait(100);
        QVERIFY(!window()->isVisible());
        QVERIFY(!window()->property("hidesOnClose").toBool());
    }

    void keyboardOnlyNavigationOpensItems() {
        open(unlocked);
        key(Qt::Key_F, Qt::ControlModifier);
        QVERIFY(find("search")->hasActiveFocus());
        key(Qt::Key_Down);
        auto *list = find("itemList");
        QVERIFY(list->hasActiveFocus());
        QCOMPARE(list->property("currentIndex").toInt(), 0);
        key(Qt::Key_Down);
        QCOMPARE(list->property("currentIndex").toInt(), 1);
        key(Qt::Key_Return);
        QCOMPARE(lastParams("get").toObject().value("item").toString(), QString("i2"));
        shot("main-item");
        // Up from the first row goes back to the search field.
        key(Qt::Key_Up);
        key(Qt::Key_Up);
        QVERIFY(find("search")->hasActiveFocus());
    }

    void ctrlCCopiesThePasswordUnlessTextIsSelected() {
        open(unlocked);
        m_backend->selectItem("v1", "i2");
        QTest::qWait(50);
        find("itemList")->forceActiveFocus();
        key(Qt::Key_C, Qt::ControlModifier);
        QCOMPARE(count("copy"), 1);
        QCOMPARE(lastParams("copy").toObject().value("field").toString(), QString("password"));

        // Select the username: Ctrl+C now copies the selection, not the password.
        auto *username = find("value_username");
        QVERIFY(username);
        username->forceActiveFocus();
        QMetaObject::invokeMethod(username, "selectAll");
        QTest::qWait(20);
        key(Qt::Key_C, Qt::ControlModifier);
        QCOMPARE(count("copy"), 1);
        QCOMPARE(QGuiApplication::clipboard()->text(), QString("maria.dev"));

        key(Qt::Key_C, Qt::ControlModifier | Qt::ShiftModifier);
        QCOMPARE(lastParams("copy").toObject().value("field").toString(), QString("username"));
    }

    void editingUndoesAndRedoes() {
        open(unlocked);
        m_backend->selectItem("v1", "i2");
        QTest::qWait(50);
        // O cabeçalho se alinha por uma linha só: avatar e botões no centro do
        // título, lendo e editando.
        auto centerY = [this](const char *name) {
            QQuickItem *i = find(name);
            return qRound(i->mapToScene(QPointF(0, i->height() / 2)).y());
        };
        QTRY_COMPARE(centerY("editButton"), centerY("detailAvatar"));
        find("itemList")->forceActiveFocus();
        key(Qt::Key_E, Qt::ControlModifier);
        auto *title = find("titleField");
        QTRY_COMPARE(centerY("saveEdit"), centerY("titleField"));
        QCOMPARE(centerY("cancelEdit"), centerY("titleField"));
        QCOMPARE(centerY("favoriteToggle"), centerY("titleField"));
        QCOMPARE(centerY("detailAvatar"), centerY("titleField"));
        QVERIFY(title->isVisible());
        title->forceActiveFocus();
        key(Qt::Key_End);
        type("X");
        QCOMPARE(title->property("text").toString(), QString("GitHubX"));
        key(Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(title->property("text").toString(), QString("GitHub"));
        key(Qt::Key_Z, Qt::ControlModifier | Qt::ShiftModifier);
        QCOMPARE(title->property("text").toString(), QString("GitHubX"));
        shot("main-editing");

        // Q outside a text field asks before throwing the edit away.
        find("itemList")->forceActiveFocus();
        key(Qt::Key_Q);
        QVERIFY(find<QObject>("quitDialog")->property("visible").toBool());
        QVERIFY(!m_quit);
        shot("quit-confirm");
    }

    void questionMarkShowsShortcutsAndEscCloses() {
        open(unlocked);
        find("itemList")->forceActiveFocus();
        QTest::keyClick(window(), '?');
        QVERIFY(find("shortcutsOverlay")->isVisible());
        shot("shortcuts");
        key(Qt::Key_Escape);
        QVERIFY(!find("shortcutsOverlay")->isVisible());
        // While typing, ? is just a character.
        find("search")->forceActiveFocus();
        QTest::keyClick(window(), '?');
        QVERIFY(!find("shortcutsOverlay")->isVisible());
    }

    // Uma aprovação aberta como `--prompt p1`, no painel ou no modal.
    void openApproval(const QString &kind, const QJsonObject &details, bool panel) {
        open([&](FakeDaemon &d) {
            unlocked(d);
            d.results["prompt.get"] = QJsonObject{{"id", "p1"}, {"kind", kind}, {"details", details}};
        }, false, "p1", panel);
    }
    // Recomeça a espera dos botões de permitir com outro prazo.
    void rearm(int delay) {
        QVERIFY(find("promptPanel")->setProperty("armDelay", delay));
        QVERIFY(QMetaObject::invokeMethod(find("promptPanel"), "rearm"));
    }
    QJsonObject lastAnswer() const { return lastParams("prompt.answer").toObject().value("answer").toObject(); }
    static QJsonObject sshDetails() {
        return {{"key", "Notebook"}, {"host", "vps.exemplo.com"}, {"process", "ssh"}, {"pid", 3387790},
                {"forwarded", false}, {"can_remember", true}};
    }

    void approvalsAreShownAndAnswered_data() {
        QTest::addColumn<QString>("kind");
        QTest::addColumn<QString>("title");
        QTest::addColumn<bool>("panel");
        for (const bool panel : {true, false}) {
            const char *where = panel ? "panel" : "modal";
            QTest::addRow("terminal-%s", where) << "cli.approve" << "Allow the terminal “kitty” to access omapasswd?" << panel;
            QTest::addRow("ssh-%s", where) << "ssh.sign" << "Allow an SSH signature with “Notebook” for vps.exemplo.com?" << panel;
            QTest::addRow("unknown-%s", where) << "passkey" << "omapasswd needs your confirmation" << panel;
        }
    }

    void approvalsAreShownAndAnswered() {
        QFETCH(QString, kind);
        QFETCH(QString, title);
        QFETCH(bool, panel);
        QJsonObject details = sshDetails();
        details["terminal"] = "kitty";
        openApproval(kind, details, panel);
        QCOMPARE(find("promptTitle")->property("text").toString(), title);
        QTRY_VERIFY(find("promptAllow")->isEnabled());
        shot("prompt-" + QString(QTest::currentDataTag()));
        QTest::mouseClick(window(), Qt::LeftButton, {}, find("promptAllow")->mapToScene(QPointF(8, 8)).toPoint());
        QCOMPARE(lastAnswer(), (QJsonObject{{"approved", true}}));
        QCOMPARE(count("prompt.answer"), 1);
        QTRY_VERIFY(m_quit);
    }

    // As teclas de quem já estava digitando, ou o segundo clique de um clique
    // duplo, caem no painel que acabou de aparecer.
    void nothingIsApprovedByAccident_data() {
        QTest::addColumn<bool>("panel");
        QTest::newRow("panel") << true;
        QTest::newRow("modal") << false;
    }

    void nothingIsApprovedByAccident() {
        QFETCH(bool, panel);
        openApproval("ssh.sign", sshDetails(), panel);
        rearm(60000);
        const auto keys = [this] {
            for (const Qt::Key k : {Qt::Key_Space, Qt::Key_Return, Qt::Key_Enter, Qt::Key_A})
                key(k);
        };
        keys();
        for (const char *button : {"promptAllow", "promptRemember"})
            QTest::mouseClick(window(), Qt::LeftButton, {}, find(button)->mapToScene(QPointF(8, 8)).toPoint());
        QCOMPARE(count("prompt.answer"), 0);
        rearm(50);
        QTRY_VERIFY(find("promptAllow")->isEnabled());
        keys(); // já ativos, mas nenhum escolhido
        QCOMPARE(count("prompt.answer"), 0);
        QVERIFY(!m_quit);

        // A espera de verdade é de meio segundo.
        openApproval("ssh.sign", sshDetails(), panel);
        QCOMPARE(find("promptPanel")->property("armDelay").toInt(), 500);
    }

    void approvalsAreAnsweredFromTheKeyboard_data() {
        QTest::addColumn<int>("tabs");
        QTest::addColumn<int>("answerKey");
        QTest::addColumn<QJsonObject>("answer");
        const QJsonObject once{{"approved", true}}, always{{"approved", true}, {"remember", true}}, no{{"approved", false}};
        QTest::newRow("deny") << 1 << int(Qt::Key_Return) << no;
        QTest::newRow("remember") << 2 << int(Qt::Key_Return) << always;
        QTest::newRow("remember-space") << 2 << int(Qt::Key_Space) << always;
        QTest::newRow("once") << 3 << int(Qt::Key_Return) << once;
        QTest::newRow("once-keypad") << 3 << int(Qt::Key_Enter) << once;
        QTest::newRow("once-space") << 3 << int(Qt::Key_Space) << once;
        QTest::newRow("esc") << 0 << int(Qt::Key_Escape) << no;
    }

    void approvalsAreAnsweredFromTheKeyboard() {
        QFETCH(int, tabs);
        QFETCH(int, answerKey);
        QFETCH(QJsonObject, answer);
        for (const bool panel : {true, false}) {
            openApproval("ssh.sign", sshDetails(), panel);
            QTRY_VERIFY(find("promptAllow")->isEnabled());
            for (int i = 0; i < tabs; ++i)
                key(Qt::Key_Tab);
            key(answerKey);
            QCOMPARE(lastAnswer(), answer);
            QCOMPARE(count("prompt.answer"), 1);
            QTRY_VERIFY(m_quit);
        }
    }

    // Recusar vale desde o início.
    void denyingDoesNotWait() {
        for (const bool panel : {true, false}) {
            for (const bool esc : {true, false}) {
                openApproval("cli.approve", {{"terminal", "kitty"}}, panel);
                rearm(60000);
                if (esc)
                    key(Qt::Key_Escape);
                else
                    QTest::mouseClick(window(), Qt::LeftButton, {}, find("promptDeny")->mapToScene(QPointF(8, 8)).toPoint());
                QCOMPARE(lastAnswer(), (QJsonObject{{"approved", false}}));
                QTRY_VERIFY(m_quit);
            }
        }
    }

    // O cofre travou, quem pediu desistiu ou o prazo passou: o painel fecha sem responder.
    void approvalClosesWithTheRequest() {
        openApproval("ssh.sign", sshDetails(), true);
        m_daemon->notify("prompt_closed", QJsonObject{{"id", "p1"}});
        QTRY_VERIFY(m_quit);
        QCOMPARE(count("prompt.answer"), 0);
    }

    // Pedidos são do painel: a janela principal, à vista ou na bandeja, e o
    // acesso rápido não os mostram.
    void otherWindowsIgnoreRequests() {
        for (const bool quick : {false, true}) {
            for (const char *kind : {"cli.approve", "ssh.sign", "unlock"}) {
                open(unlocked, quick);
                m_daemon->notify("prompt", QJsonObject{{"id", "p1"}, {"kind", kind}, {"details", sshDetails()}});
                m_daemon->notify("prompt_focus", QJsonObject{{"id", "p1"}});
                m_daemon->notify("prompt_closed", QJsonObject{{"id", "p1"}});
                QTest::qWait(50);
                QVERIFY(m_backend->prompt().isEmpty());
                QVERIFY(!find("promptPanel"));
                QVERIFY(!m_daemon->called("prompt.pending"));
                QVERIFY(window()->isVisible());
                QVERIFY(!m_quit);
            }
        }
    }

    void promptOnlyWindowQuitsAfterAnswering() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["prompt.get"] = QJsonObject{{"id", "p1"}, {"kind", "cli.approve"}, {"details", QJsonObject{}}};
        }, false, "p1");
        QMetaObject::invokeMethod(find("promptDeny"), "clicked");
        QCOMPARE(lastParams("prompt.answer").toObject().value("answer").toObject().value("approved").toBool(), false);
        QVERIFY(m_quit);
    }

    // A extensão pediu para destravar: a janela do pedido mostra a tela de
    // desbloqueio, e destravar por ela responde o pedido e fecha a janela.
    void promptOnlyUnlockRequestShowsTheUnlockScreen() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
            d.results["prompt.get"] = QJsonObject{
                {"id", "p1"}, {"kind", "unlock"}, {"details", QJsonObject{{"requested_by", "native-host"}}}};
        }, false, "p1");
        QTRY_VERIFY(find("promptPanel")->isVisible());
        QVERIFY(find("unlockPassword")->isVisible());
        QVERIFY(find("unlockDeny")->isVisible());
        QVERIFY(!find("promptDeny")->isVisible());
        QVERIFY(!find("promptAllow")->isVisible());
        shot("prompt-unlock");
        QVERIFY(find("unlockPassword")->hasActiveFocus());
        type("senha");
        key(Qt::Key_Return);
        QTRY_VERIFY(m_daemon->called("unlock"));
        QCOMPARE(lastParams("unlock").toObject().value("password").toString(), QString("senha"));
        QCOMPARE(lastParams("prompt.answer").toObject().value("id").toString(), QString("p1"));
        QCOMPARE(lastParams("prompt.answer").toObject().value("answer").toObject().value("approved").toBool(), true);
        QTRY_VERIFY(m_quit);

        // Negar também fecha, sem destravar.
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
            d.results["prompt.get"] = QJsonObject{{"id", "p2"}, {"kind", "unlock"}, {"details", QJsonObject{}}};
        }, false, "p2");
        QTRY_VERIFY(find("unlockDeny")->isVisible());
        QMetaObject::invokeMethod(find("unlockDeny"), "clicked");
        QCOMPARE(lastParams("prompt.answer").toObject().value("answer").toObject().value("approved").toBool(), false);
        QVERIFY(!m_daemon->called("unlock"));
        QVERIFY(m_quit);
    }

    // A janela aberta por `--prompt <id>` busca e mostra o próprio pedido.
    void promptOnlyWindowShowsItsOwnRequest() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["prompt.get"] = QJsonObject{{"id", "p2"}, {"kind", "ssh.sign"}, {"details", QJsonObject{{"key", "Notebook"}}}};
        }, false, "p2");
        QCOMPARE(lastParams("prompt.get").toObject().value("id").toString(), QString("p2"));
        QCOMPARE(m_backend->prompt().value("id").toString(), QString("p2"));
        QVERIFY(find("promptPanel")->isVisible());
    }

    // O pedido já foi respondido em outra janela ou expirou: a janela fecha.
    void promptOnlyWindowQuitsWhenTheRequestIsGone() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.errors["prompt.get"] = "pedido não existe mais";
            d.errorCodes["prompt.get"] = -32006;
        }, false, "p9");
        QVERIFY(m_backend->promptGone());
        QTRY_VERIFY(m_quit);
    }

    static void lockedPrompt(FakeDaemon &d, const QString &requestedBy, int accounts = 1) {
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", accounts}};
        d.results["prompt.get"] = QJsonObject{
            {"id", "p1"}, {"kind", "unlock"}, {"details", QJsonObject{{"requested_by", requestedBy}}}};
    }
    bool denied() const {
        const QJsonObject p = lastParams("prompt.answer").toObject();
        return p.value("id").toString() == "p1" && p.value("answer").toObject().value("approved") == QJsonValue(false);
    }

    // A janela escondida na bandeja segue escondida e não guarda o pedido.
    void hiddenWindowIgnoresRequests() {
        m_startHidden = true;
        open([](FakeDaemon &d) { d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}}; });
        m_startHidden = false;
        for (const char *kind : {"unlock", "cli.approve", "ssh.sign"})
            m_daemon->notify("prompt", QJsonObject{{"id", kind}, {"kind", kind}, {"details", QJsonObject{}}});
        QTest::qWait(50);
        QVERIFY(!window()->isVisible());
        QVERIFY(m_backend->prompt().isEmpty());
        QVERIFY(!m_quit);
    }

    void unlockRequestSaysWhoAsked_data() {
        QTest::addColumn<QString>("title");
        QTest::addColumn<QString>("deny");
        QTest::newRow("gui") << "Vault locked" << "Cancel";
        QTest::newRow("native-host") << "The browser extension asked to unlock the vault" << "Deny";
        QTest::newRow("cli") << "The terminal asked to unlock the vault" << "Deny";
        QTest::newRow("ssh") << "An SSH connection asked to unlock the vault" << "Deny";
        QTest::newRow("outro") << "A program asked to unlock the vault" << "Deny";
    }

    void unlockRequestSaysWhoAsked() {
        QFETCH(QString, title);
        QFETCH(QString, deny);
        const QString requestedBy = QTest::currentDataTag();
        open([&](FakeDaemon &d) { lockedPrompt(d, requestedBy); }, false, "p1", true);
        QCOMPARE(find("promptTitle")->property("text").toString(), title);
        QCOMPARE(find("unlockDeny")->property("text").toString(), deny);
        QVERIFY(find("unlockButton")->isVisible());
        shot("panel-unlock-" + requestedBy);
        // Esc recusa sem destravar.
        key(Qt::Key_Escape);
        QVERIFY(denied());
        QVERIFY(!m_daemon->called("unlock"));
        QTRY_VERIFY(m_quit);
    }

    // O campo abre com o foco; a senha errada deixa o painel aberto, com o
    // erro, e dá para tentar de novo sem o mouse.
    void unlockPanelSurvivesAWrongPassword() {
        open([](FakeDaemon &d) {
            lockedPrompt(d, "native-host");
            d.errors["unlock"] = "senha incorreta";
        }, false, "p1", true);
        type("errada");
        key(Qt::Key_Return);
        QCOMPARE(lastParams("unlock").toObject().value("password").toString(), QString("errada"));
        QTRY_VERIFY(find("unlockError")->isVisible());
        QVERIFY(!m_daemon->called("prompt.answer"));
        QVERIFY(!m_quit);
        m_daemon->errors.clear();
        type("certa");
        key(Qt::Key_Return);
        QCOMPARE(lastParams("unlock").toObject().value("password").toString(), QString("certa"));
        QTRY_VERIFY(m_quit);
    }

    // O painel aparece com a senha mestra antes do status, que pode demorar;
    // os outros métodos entram quando ele chega, e só se ele os oferece.
    void unlockPanelShowsBeforeTheStatus() {
        open([](FakeDaemon &d) {
            lockedPrompt(d, "gui");
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"quick_unlock", true},
                                              {"security_key", QJsonObject{{"enrolled", true}}}};
            d.held.insert("status");
        }, false, "p1", true);
        QCOMPARE(m_daemon->calls.first().first, QString("prompt.get"));
        QVERIFY(find("unlockPassword")->isVisible());
        QVERIFY(!find("unlockQuick")->isVisible());
        QVERIFY(!find("showKeyUnlock")->isVisible());
        m_daemon->release("status");
        QTRY_VERIFY(find("unlockQuick")->isVisible());
        QVERIFY(find("showKeyUnlock")->isVisible());
    }

    // Sem conta, não há senha para pedir: o painel oferece abrir o app.
    void unlockPanelWithoutAnAccount() {
        open([](FakeDaemon &d) { lockedPrompt(d, "native-host", 0); }, false, "p1", true);
        QCOMPARE(find("promptTitle")->property("text").toString(), QString("Sign in to an account to use omapasswd"));
        QVERIFY(!find("unlockPassword")->isVisible());
        QVERIFY(find("promptDeny")->isVisible());
        shot("panel-unlock-no-account");
        QSignalSpy openApp(window(), SIGNAL(openAppRequested()));
        QMetaObject::invokeMethod(find("promptOpenApp"), "clicked");
        QCOMPARE(openApp.count(), 1);
        QVERIFY(denied());
        QTRY_VERIFY(m_quit);
    }

    // O pedido acabou em outro lugar (destravado pela janela, prazo): o painel
    // fecha, mas espera um desbloqueio em andamento.
    void unlockPanelClosesWithTheRequest() {
        open([](FakeDaemon &d) { lockedPrompt(d, "cli"); }, false, "p1", true);
        m_daemon->notify("prompt_closed", QJsonObject{{"id", "outro"}});
        QTest::qWait(300);
        QVERIFY(!m_quit);
        m_daemon->notify("prompt_closed", QJsonObject{{"id", "p1"}});
        QTRY_VERIFY(m_quit);
        QVERIFY(!m_daemon->called("prompt.answer"));

        open([](FakeDaemon &d) {
            lockedPrompt(d, "cli");
            d.held.insert("unlock.quick");
        }, false, "p1", true);
        m_backend->unlockQuick();
        m_daemon->notify("prompt_closed", QJsonObject{{"id", "p1"}});
        QTest::qWait(300);
        QVERIFY(!m_quit);
        m_daemon->release("unlock.quick");
        QTRY_VERIFY(m_quit);
    }

    void unlockPanelTakesTheFocusBack() {
        open([](FakeDaemon &d) { lockedPrompt(d, "native-host"); }, false, "p1", true);
        find("unlockButton")->forceActiveFocus();
        QVERIFY(!find("unlockPassword")->hasActiveFocus());
        m_daemon->notify("prompt_focus", QJsonObject{{"id", "p1"}});
        QVERIFY(find("unlockPassword")->hasActiveFocus());
    }

    // Animações do Omarchy desligadas: o painel aparece e some na hora.
    void panelFollowsTheAnimationSetting() {
        QTemporaryDir dir;
        auto hyprctl = [&](const char *enabled) {
            QFile script(dir.filePath("hyprctl"));
            QVERIFY(script.open(QIODevice::WriteOnly));
            script.write(QByteArray("#!/bin/sh\necho '{\"option\": \"animations:enabled\", \"bool\": ") + enabled + "}'\n");
            script.close();
            QVERIFY(script.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
            m_hyprctl = dir.filePath("hyprctl");
        };
        hyprctl("true");
        open([](FakeDaemon &d) { lockedPrompt(d, "gui"); }, false, "p1", true);
        QTRY_VERIFY(m_theme->ready());
        QMetaObject::invokeMethod(window(), "revealPanel");
        QVERIFY(window()->property("frameOffset").toReal() < 0);
        QTRY_COMPARE(window()->property("frameOffset").toReal(), 0.0);
        QMetaObject::invokeMethod(window(), "finish");
        QVERIFY(!m_quit);
        QTRY_VERIFY(m_quit);

        hyprctl("false");
        open([](FakeDaemon &d) { lockedPrompt(d, "gui"); }, false, "p1", true);
        QTRY_VERIFY(!m_theme->animations());
        QMetaObject::invokeMethod(window(), "revealPanel");
        QCOMPARE(window()->property("frameOffset").toReal(), 0.0);
        QCOMPARE(find("frame")->opacity(), 1.0);
        QMetaObject::invokeMethod(window(), "finish");
        QVERIFY(m_quit);
        noGlass();
    }

    // Onde o compositor não aceita o painel, o mesmo cartão vem num modal do
    // tamanho do conteúdo.
    void unlockModal() {
        open([](FakeDaemon &d) { lockedPrompt(d, "native-host"); }, false, "p1");
        QCOMPARE(window()->width(), 480);
        QTRY_COMPARE(window()->height(), qCeil(find("promptCard")->implicitHeight()));
        QVERIFY(window()->height() < 420);
        QCOMPARE(window()->maximumHeight(), window()->height());
        QCOMPARE(window()->flags() & Qt::WindowType_Mask, Qt::Dialog);
        QVERIFY(window()->flags() & Qt::WindowStaysOnTopHint);
        QVERIFY(find("unlockPassword")->hasActiveFocus());
        shot("modal-unlock");
        type("senha");
        key(Qt::Key_Return);
        QVERIFY(m_quit);

        open([](FakeDaemon &d) { lockedPrompt(d, "native-host"); }, false, "p1");
        QMetaObject::invokeMethod(find("unlockDeny"), "clicked");
        QVERIFY(denied());
        QVERIFY(m_quit);

        open([](FakeDaemon &d) { lockedPrompt(d, "native-host"); }, false, "p1");
        key(Qt::Key_Escape);
        QVERIFY(denied());
        QVERIFY(m_quit);

        // Fechar pela moldura também recusa.
        open([](FakeDaemon &d) { lockedPrompt(d, "native-host"); }, false, "p1");
        window()->close();
        QVERIFY(denied());

        // O acesso rápido sem painel continua uma janela comum.
        open(unlocked, true);
        QCOMPARE(window()->flags() & Qt::WindowType_Mask, Qt::Window);
        QVERIFY(!(window()->flags() & Qt::WindowStaysOnTopHint));
        QCOMPARE(window()->width(), 680);
    }

    void quickAccessCopiesAndCloses() {
        open(unlocked, true);
        QVERIFY2(find("quickQuery")->hasActiveFocus(), qPrintable(QString("focus: %1").arg(window()->activeFocusItem() ? window()->activeFocusItem()->metaObject()->className() : "none")));
        shot("quick");
        type("git");
        QCOMPARE(lastParams("search").toObject().value("query").toString(), QString("git"));
        key(Qt::Key_C, Qt::ControlModifier);
        QCOMPARE(lastParams("copy").toObject().value("field").toString(), QString("password"));
        QVERIFY(m_quit);
    }

    void quickAccessAsksToUnlockFirst() {
        open([](FakeDaemon &d) { d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}}; }, true);
        QVERIFY(window()->findChild<QQuickItem *>("search") == nullptr);
        shot("quick-locked");
    }

    void syncStatesAndFailuresAreVisible_data() {
        QTest::addColumn<QJsonArray>("synced");
        QTest::addColumn<QString>("state");
        QTest::newRow("synced") << QJsonArray{QJsonObject{{"account_id", "a1"}}} << "idle";
        QTest::newRow("offline") << QJsonArray{QJsonObject{{"account_id", "a1"}, {"error", "rede"}, {"offline", true}}} << "offline";
        QTest::newRow("error") << QJsonArray{QJsonObject{{"account_id", "a1"}, {"error", "falhou"}}} << "error";
        QTest::newRow("outdated") << QJsonArray{QJsonObject{{"account_id", "a1"}, {"error", "versão"}, {"outdated", "0.3.0"}}}
                                  << "outdated";
    }

    void syncStatesAndFailuresAreVisible() {
        QFETCH(QJsonArray, synced);
        QFETCH(QString, state);
        open(unlocked);
        m_daemon->notify("synced", synced);
        QCOMPARE(m_backend->syncState(), state);
        shot("sync-" + QString(QTest::currentDataTag()));
    }

    void missingPiecesAreReported() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}, {"wayland", false},
                                              {"missing_tools", QJsonArray{"wl-copy", "hyprctl"}},
                                              {"screen_lock_integration", false}, {"extension_connected", false}};
            d.results["settings"] = QJsonObject{{"auto_lock_minutes", 10}, {"clipboard_clear_secs", 90},
                                                {"quick_unlock", false}, {"breach_check", true}, {"backups", true},
                                                {"lan_compare", true}};
            d.results["devices"] = QJsonArray{
                QJsonObject{{"device_id", "d1"}, {"name", "desktop"}, {"current", true}, {"last_seen_at", qint64(1730000000000)}},
                QJsonObject{{"device_id", "d2"}, {"name", "notebook"}, {"current", false}, {"last_seen_at", qint64(1729000000000)}}};
        });
        shot("errors-banner");
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        QVERIFY(m_daemon->called("settings"));
        QVERIFY(m_daemon->called("devices"));
        shot("settings");
    }

    // Barra lateral: filtros por categoria e favoritos, com contagens; a busca
    // vale dentro do filtro; categoria vazia oferece criar.
    // Cliques de mouse de verdade na barra lateral trocam a visualização.
    void sidebarMouseClicksSwitchTheView() {
        open(mockupVault);
        auto *list = find("itemList");
        QTRY_COMPARE(list->property("count").toInt(), 128);
        auto click = [this](const char *name) {
            QQuickItem *i = find(name);
            QVERIFY2(i && i->isVisible(), name);
            QTest::mouseClick(window(), Qt::LeftButton, {}, i->mapToScene(QPointF(i->width() / 2, i->height() / 2)).toPoint());
        };
        click("filter_card");
        QTRY_COMPARE(list->property("count").toInt(), 6);
        click("navWatchtower");
        QTRY_VERIFY(find("watchtowerPage") && find("watchtowerPage")->isVisible());
        click("filter_login");
        QTRY_COMPARE(list->property("count").toInt(), 71);
        QTRY_VERIFY(list->isVisible());
        click("navIntegrity");
        QTRY_VERIFY(!list->isVisible());
        click("navAll");
        QTRY_COMPARE(list->property("count").toInt(), 128);
        QTRY_VERIFY(list->isVisible());
        // Clicar num cofre com uma categoria escolhida volta a mostrar tudo dele.
        click("filter_card");
        QTRY_COMPARE(list->property("count").toInt(), 6);
        click("vault_Pessoal");
        QTRY_COMPARE(m_backend->property("filter").toString(), QString("all"));
        QVERIFY(!find("filter_card")->property("active").toBool());
    }

    // Aberta depois de uma sync em segundo plano, a GUI mostra a hora dela.
    void syncStatusComesFromTheDaemon() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1},
                                              {"last_sync_at", double(QDateTime::currentMSecsSinceEpoch() - 60000)}};
        });
        QTRY_VERIFY(find("syncStatus")->property("text").toString().startsWith("Synced at"));
    }

    // Cartão novo: número agrupado, bandeira detectada, prévia, CVV pela
    // bandeira e aviso de número inválido que não impede salvar.
    void cardFormGuidesTheInput() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
            d.results["item.save"] = QJsonObject{{"vault_id", "v1"}, {"id", "c1"}};
        });
        QMetaObject::invokeMethod(find("itemDetail"), "startNew", Q_ARG(QVariant, QString("card")));
        QTRY_VERIFY(find("cardFields") && find("cardFields")->isVisible());
        auto input = [this](const char *name) { return find(name)->property("field").value<QQuickItem *>(); };
        find("titleField")->forceActiveFocus();
        type("Meu Visa");
        input("edit_number")->forceActiveFocus();
        type("4111111111111111");
        QCOMPARE(input("edit_number")->property("text").toString(), QString("4111 1111 1111 1111"));
        QCOMPARE(find("choice_brand")->property("displayText").toString(), QString("Visa"));
        QCOMPARE(find("previewBrand")->property("text").toString(), QString("Visa"));
        QVERIFY(find("previewNumber")->property("text").toString().endsWith("1111"));
        input("edit_expiry")->forceActiveFocus();
        type("0830");
        QCOMPARE(input("edit_expiry")->property("text").toString(), QString("08/30"));
        input("edit_holder")->forceActiveFocus();
        type("Ana Souza");
        shot("card-edit");

        // Amex: grupos 4-6-5 e código de 4 dígitos.
        input("edit_number")->setProperty("text", "");
        input("edit_number")->forceActiveFocus();
        input("edit_number")->setProperty("text", "");
        type("378282246310005");
        QCOMPARE(input("edit_number")->property("text").toString(), QString("3782 822463 10005"));
        QCOMPARE(find("choice_brand")->property("displayText").toString(), QString("Amex"));
        input("edit_cvv")->forceActiveFocus();
        type("12345");
        QCOMPARE(input("edit_cvv")->property("text").toString(), QString("1234"));

        // Bandeira escolhida à mão não é sobrescrita pelo número.
        const QVariantList brandPath{QString("data"), QString("brand")};
        QMetaObject::invokeMethod(find("itemDetail"), "change", Q_ARG(QVariant, QVariant(brandPath)), Q_ARG(QVariant, QString("elo")));
        input("edit_number")->forceActiveFocus();
        input("edit_number")->setProperty("text", "");
        type("4111111111111112");
        QCOMPARE(find("choice_brand")->property("displayText").toString(), QString("Elo"));
        // Número inválido: aviso, e salvar continua possível.
        QTRY_VERIFY(find("edit_numberWarning") && find("edit_numberWarning")->isVisible());
        key(Qt::Key_S, Qt::ControlModifier);
        QTRY_VERIFY(m_daemon->called("item.save"));
        const QJsonObject saved = lastParams("item.save").toObject().value("item").toObject().value("data").toObject();
        QCOMPARE(saved.value("number").toString(), QString("4111111111111112"));
        QCOMPARE(saved.value("expiry").toString(), QString("08/2030"));
        QCOMPARE(saved.value("cvv").toString(), QString("1234"));
    }

    // Lendo um cartão: a prévia vem do daemon sem o número; vencido aparece.
    void cardDetailShowsThePreview() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
            d.results["list"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "c1"}, {"title", "Cartão antigo"}, {"kind", "card"}, {"detail", "Mastercard •••• 4444"}}};
            d.results["get"] = QJsonObject{
                {"vault_id", "v1"},
                {"card", QJsonObject{{"brand", "mastercard"}, {"last4", "4444"}, {"expired", true}}},
                {"item", QJsonObject{{"id", "c1"}, {"title", "Cartão antigo"},
                                     {"data", QJsonObject{{"type", "card"}, {"holder", "ANA SOUZA"}, {"number", "••••••"},
                                                          {"expiry", "01/2020"}, {"cvv", "••••••"}, {"pin", ""}, {"brand", ""},
                                                          {"kind", "debit"}, {"issuer", "Nubank"}}}}}};
        });
        m_backend->selectItem("v1", "c1");
        QTRY_VERIFY(find("cardPreview") && find("cardPreview")->isVisible());
        QCOMPARE(find("previewBrand")->property("text").toString(), QString("Mastercard"));
        QVERIFY(find("previewNumber")->property("text").toString().endsWith("4444"));
        QVERIFY(find("previewExpired")->isVisible());
        QVERIFY(find("badge_expiry")->isVisible());
        QCOMPARE(find("value_issuer")->property("text").toString(), QString("Nubank"));
        QCOMPARE(find("value_kind")->property("text").toString(), QString("Debit"));
        // Campos vazios não aparecem na leitura.
        QVERIFY(!find("field_pin")->isVisible());
        QVERIFY(!find("field_valid_from")->isVisible());
        shot("card-read");
    }

    // Identidade nova: CPF com máscara e dígito verificador, datas e CEP.
    void identityFormGuidesTheInput() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
            d.results["item.save"] = QJsonObject{{"vault_id", "v1"}, {"id", "p1"}};
        });
        QMetaObject::invokeMethod(find("itemDetail"), "startNew", Q_ARG(QVariant, QString("identity")));
        QTRY_VERIFY(find("identityFields") && find("identityFields")->isVisible());
        auto input = [this](const char *name) { return find(name)->property("field").value<QQuickItem *>(); };
        QVERIFY(find("sectionPersonal")->isVisible());
        QVERIFY(find("sectionDocuments")->isVisible());
        QVERIFY(find("sectionAddress")->isVisible());
        find("titleField")->forceActiveFocus();
        type("Eu");
        input("edit_cpf")->forceActiveFocus();
        type("52998224725");
        QCOMPARE(input("edit_cpf")->property("text").toString(), QString("529.982.247-25"));
        QVERIFY(!find("edit_cpfWarning")->isVisible());
        input("edit_birth_date")->forceActiveFocus();
        type("31011990");
        QCOMPARE(input("edit_birth_date")->property("text").toString(), QString("31/01/1990"));
        input("edit_phone")->forceActiveFocus();
        type("11912345678");
        QCOMPARE(input("edit_phone")->property("text").toString(), QString("(11) 91234-5678"));
        input("edit_postal_code")->forceActiveFocus();
        type("01310100");
        QCOMPARE(input("edit_postal_code")->property("text").toString(), QString("01310-100"));
        input("edit_cnh_expiry")->forceActiveFocus();
        type("01012020");
        shot("identity-edit");
        // CPF com dígito errado: aviso, e salva assim mesmo.
        input("edit_cpf")->forceActiveFocus();
        input("edit_cpf")->setProperty("text", "");
        type("52998224724");
        QTRY_VERIFY(find("edit_cpfWarning")->isVisible());
        key(Qt::Key_S, Qt::ControlModifier);
        QTRY_VERIFY(m_daemon->called("item.save"));
        const QJsonObject saved = lastParams("item.save").toObject().value("item").toObject().value("data").toObject();
        QCOMPARE(saved.value("cpf").toString(), QString("529.982.247-24"));
        QCOMPARE(saved.value("birth_date").toString(), QString("1990-01-31"));
        QCOMPARE(saved.value("postal_code").toString(), QString("01310-100"));
        QCOMPARE(saved.value("cnh_expiry").toString(), QString("2020-01-01"));
    }

    // Lendo: só as seções com dados; CNH vencida marcada.
    void identityDetailHidesEmptySections() {
        auto withData = [](QJsonObject data) {
            return [data](FakeDaemon &d) {
                d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
                d.results["list"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "p1"}, {"title", "Eu"}, {"kind", "identity"}}};
                QJsonObject full = data;
                full["type"] = "identity";
                d.results["get"] = QJsonObject{{"vault_id", "v1"}, {"item", QJsonObject{{"id", "p1"}, {"title", "Eu"}, {"data", full}}}};
            };
        };
        open(withData(QJsonObject{{"full_name", "Ana Souza"}, {"email", "ana@exemplo.com"}}));
        m_backend->selectItem("v1", "p1");
        QTRY_VERIFY(find("sectionPersonal") && find("sectionPersonal")->isVisible());
        QVERIFY(!find("sectionDocuments")->isVisible());
        QVERIFY(!find("sectionAddress")->isVisible());
        QVERIFY(!find("field_phone")->isVisible());
        QVERIFY(find("field_email")->isVisible());

        open(withData(QJsonObject{{"full_name", "Ana Souza"}, {"cpf", "529.982.247-25"}, {"cnh_number", "01234567890"},
                                  {"cnh_category", "AB"}, {"cnh_expiry", "2020-01-01"}, {"birth_date", "1990-01-31"},
                                  {"address_line1", "Av. Paulista"}, {"address_number", "1000"}, {"neighborhood", "Bela Vista"},
                                  {"city", "São Paulo"}, {"state", "SP"}, {"postal_code", "01310-100"}}));
        m_backend->selectItem("v1", "p1");
        QTRY_VERIFY(find("sectionDocuments") && find("sectionDocuments")->isVisible());
        QVERIFY(find("badge_cnh_expiry")->isVisible());
        QCOMPARE(find("value_birth_date")->property("text").toString(), QString("31/01/1990"));
        QVERIFY(find("sectionAddress")->isVisible());
        QVERIFY(find("copy_cpf")->isVisible());
        shot("identity-read");
    }

    // Cartão e identidade cheios, lendo e editando, no vidro e no opaco, em
    // 1168×720: nada se sobrepõe nem sai do painel (revisão visual pelas capturas).
    void cardAndIdentityScenes_data() {
        QTest::addColumn<bool>("glass");
        QTest::newRow("glass") << true;
        QTest::newRow("opaque") << false;
    }

    void cardAndIdentityScenes() {
        QFETCH(bool, glass);
        QTemporaryDir dir;
        if (glass)
            useGlass(dir);
        else
            noGlass();
        const QJsonObject card{{"type", "card"}, {"holder", "ANA SOUZA"}, {"number", "5555555555554444"}, {"expiry", "08/2030"},
                               {"valid_from", "08/2024"}, {"cvv", "123"}, {"pin", "1234"}, {"brand", "mastercard"},
                               {"kind", "credit"}, {"issuer", "Banco Inter"}};
        const QJsonObject person{{"type", "identity"}, {"full_name", "Ana Souza"}, {"email", "ana@exemplo.com"},
                                 {"phone", "(11) 91234-5678"}, {"birth_date", "1990-01-31"}, {"cpf", "529.982.247-25"},
                                 {"rg", "12.345.678-9"}, {"rg_issuer", "SSP"}, {"rg_state", "SP"}, {"cnh_number", "01234567890"},
                                 {"cnh_category", "AB"}, {"cnh_expiry", "2031-05-10"}, {"passport_number", "FX123456"},
                                 {"passport_expiry", "2020-03-01"}, {"address_line1", "Av. Paulista"}, {"address_number", "1000"},
                                 {"address_line2", "apto 12"}, {"neighborhood", "Bela Vista"}, {"city", "São Paulo"},
                                 {"state", "SP"}, {"postal_code", "01310-100"}, {"country", "Brasil"}};
        for (const auto &[id, title, data] : {std::tuple{QString("c1"), QString("Cartão Inter"), card},
                                              std::tuple{QString("p1"), QString("Ana Souza"), person}}) {
            open([id, title, data](FakeDaemon &d) {
                d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
                d.results["list"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", id}, {"title", title}, {"kind", data.value("type")}}};
                d.results["get"] = QJsonObject{{"vault_id", "v1"},
                                               {"card", QJsonObject{{"brand", "mastercard"}, {"last4", "4444"}, {"expired", false}}},
                                               {"item", QJsonObject{{"id", id}, {"title", title}, {"data", data}}}};
                d.results["reveal"] = QJsonObject{{"vault_id", "v1"}, {"item", QJsonObject{{"id", id}, {"title", title}, {"data", data}}}};
            });
            m_backend->selectItem("v1", id);
            const QString kind = data.value("type").toString();
            QTRY_VERIFY(find(kind == "card" ? "cardFields" : "identityFields") && find(kind == "card" ? "cardFields" : "identityFields")->isVisible());
            shot(QString("%1-%2-read").arg(glass ? "glass" : "opaque", kind));
            QMetaObject::invokeMethod(find("itemDetail"), "startEdit");
            QTRY_VERIFY(find("saveEdit")->isVisible());
            shot(QString("%1-%2-edit").arg(glass ? "glass" : "opaque", kind));
            // Nada passa da borda direita do painel.
            QQuickItem *detail = find("itemDetail");
            const qreal right = detail->mapToScene(QPointF(detail->width(), 0)).x();
            for (const char *name : {"edit_holder", "edit_cpf", "state_state", "edit_country", "edit_issuer"}) {
                QQuickItem *f = find(name);
                if (f && f->isVisible())
                    QVERIFY2(f->mapToScene(QPointF(f->width(), 0)).x() <= right, name);
            }
        }
        noGlass();
    }

    // Rolagem direta: um clique da roda anda 96 px em pouco tempo (sem o
    // arremesso com desaceleração do Qt), e o touchpad segue o gesto. Como no
    // Wayland, o touchpad manda angleDelta com cerca de 12x a resolução do
    // pixelDelta (que chega arredondado); o passo vem de angleDelta / 12.
    void wheelScrollsDirectly() {
        QJsonObject person{{"type", "identity"}, {"full_name", "Ana Souza"}, {"email", "ana@exemplo.com"}, {"phone", "(11) 91234-5678"},
                           {"cpf", "529.982.247-25"}, {"rg", "12.345.678-9"}, {"cnh_number", "01234567890"}, {"passport_number", "FX1"},
                           {"other_document", "x"}, {"address_line1", "Av. Paulista"}, {"address_number", "1000"},
                           {"neighborhood", "Bela Vista"}, {"city", "São Paulo"}, {"state", "SP"}, {"postal_code", "01310-100"}};
        open([person](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
            d.results["list"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "p1"}, {"title", "Eu"}, {"kind", "identity"}}};
            d.results["get"] = QJsonObject{{"vault_id", "v1"}, {"item", QJsonObject{{"id", "p1"}, {"title", "Eu"}, {"notes", "linha\nlinha\nlinha"}, {"data", person}}}};
        });
        m_backend->selectItem("v1", "p1");
        auto *flick = find("detailScroll");
        QTRY_VERIFY(flick && flick->isVisible() && flick->property("contentHeight").toReal() > flick->height() + 200);
        const QPointF at = flick->mapToScene(QPointF(flick->width() / 2, flick->height() / 2));
        auto wheel = [this, at](QPoint pixel, QPoint angle, Qt::ScrollPhase phase = Qt::NoScrollPhase) {
            QWheelEvent e(at, window()->mapToGlobal(at), pixel, angle, Qt::NoButton, Qt::NoModifier, phase, false);
            QCoreApplication::sendEvent(window(), &e);
        };
        QCOMPARE(flick->property("contentY").toReal(), 0.0);
        wheel(QPoint(), QPoint(0, -120));
        QTest::qWait(200);
        QCOMPARE(qRound(flick->property("contentY").toReal()), 96);
        // Dois cliques seguidos somam.
        wheel(QPoint(), QPoint(0, -120));
        wheel(QPoint(), QPoint(0, -120));
        QTest::qWait(200);
        QCOMPARE(qRound(flick->property("contentY").toReal()), 288);
        // Touchpad: o gesto com ganho de 2,5 (compensa o scroll_factor 0,4
        // do Omarchy), na hora.
        wheel(QPoint(0, 20), QPoint(0, 240));
        QCOMPARE(qRound(flick->property("contentY").toReal()), 238);
        // Não passa do topo.
        wheel(QPoint(0, 5000), QPoint(0, 60000));
        QCOMPARE(qRound(flick->property("contentY").toReal()), 0);
        // Soltar os dedos no meio de um gesto rápido: continua deslizando.
        wheel(QPoint(0, -8), QPoint(0, -96), Qt::ScrollBegin);
        for (int i = 0; i < 4; ++i) {
            QTest::qWait(16);
            wheel(QPoint(0, -8), QPoint(0, -96), Qt::ScrollUpdate);
        }
        const qreal released = flick->property("contentY").toReal();
        QCOMPARE(qRound(released), 100);
        wheel(QPoint(), QPoint(), Qt::ScrollEnd);
        QTRY_VERIFY(flick->property("contentY").toReal() > released + 40);
        // A precisão do angleDelta: um gesto lento com pixelDelta arredondado
        // para 0 ainda anda (o antigo pixelDelta * ganho ficava parado).
        const qreal before = flick->property("contentY").toReal();
        QTest::qWait(400);
        const qreal settled = flick->property("contentY").toReal();
        QVERIFY(settled >= before);
        wheel(QPoint(0, 0), QPoint(0, -6), Qt::ScrollBegin);
        QVERIFY(flick->property("contentY").toReal() > settled);
    }

    void sidebarFiltersTheList() {
        open(mockupVault);
        auto *list = find("itemList");
        QTRY_COMPARE(list->property("count").toInt(), 128);
        QCOMPARE(find("navAll")->property("count").toString(), QString("128"));
        QCOMPARE(find("filter_card")->property("count").toString(), QString("6"));
        QCOMPARE(find("filter_login")->property("count").toString(), QString("71"));
        QCOMPARE(find("navFavorites")->property("count").toString(), QString("12"));
        QCOMPARE(find("vault_Pessoal")->property("count").toString(), QString("94"));

        QMetaObject::invokeMethod(find("filter_card"), "clicked");
        QTRY_COMPARE(list->property("count").toInt(), 6);
        QVERIFY(find("filter_card")->property("active").toBool());
        QCOMPARE(find("listCaption")->property("text").toString(), QString("Cards"));

        QMetaObject::invokeMethod(find("navFavorites"), "clicked");
        QTRY_COMPARE(list->property("count").toInt(), 12);

        // Busca dentro do filtro "Logins".
        m_daemon->results["search"] = QJsonArray{m_daemon->results["list"].toArray()[1], m_daemon->results["list"].toArray()[2]};
        QMetaObject::invokeMethod(find("filter_login"), "clicked");
        key(Qt::Key_F, Qt::ControlModifier);
        type("banco");
        QTRY_COMPARE(list->property("count").toInt(), 1);
        QCOMPARE(m_backend->items().first().toMap().value("title").toString(), QString("Banco Inter"));
        find("search")->setProperty("text", "");

        // Categoria vazia: contagem 0, lista vazia e a ação de criar.
        QJsonArray noKeys;
        for (const auto &v : m_daemon->results["list"].toArray())
            if (v.toObject().value("kind").toString() != "ssh_key")
                noKeys.append(v);
        m_daemon->results["list"] = noKeys;
        m_backend->selectVault("");
        QMetaObject::invokeMethod(find("filter_ssh_key"), "clicked");
        QTRY_COMPARE(list->property("count").toInt(), 0);
        QCOMPARE(find("filter_ssh_key")->property("count").toString(), QString("0"));
        QVERIFY(find("emptyListCreate")->isVisible());
        QMetaObject::invokeMethod(find("emptyListCreate"), "clicked");
        QTRY_VERIFY(find<QObject>("sshKeyDialog")->property("opened").toBool());
    }

    // Detalhe em leitura: atalho ao lado de copiar, força da senha e o que a
    // Watchtower achou, com "Corrigir" abrindo a edição; dispensado, sem faixa.
    void itemDetailShowsStrengthShortcutsAndWatchtower() {
        open(mockupVault);
        QTRY_COMPARE(find("itemList")->property("count").toInt(), 128);
        auto fieldOf = [](QQuickItem *item) {
            while (item && !item->property("shortcut").isValid())
                item = item->parentItem();
            return item;
        };
        m_backend->selectItem("pessoal-0", "github-6");
        QTRY_VERIFY(find("value_password"));
        QCOMPARE(fieldOf(find("value_password"))->property("shortcut").toString(), QString("Ctrl C"));
        QCOMPARE(fieldOf(find("value_username"))->property("shortcut").toString(), QString::fromUtf8("Ctrl \u21e7 C"));
        QTRY_VERIFY(find("strengthMeter")->isVisible());
        QCOMPARE(find("strengthMeter")->property("label").toString(), QString("Strong · 20 characters"));
        QTRY_VERIFY(find("watchtowerBanner")->isVisible());
        QCOMPARE(find("watchtowerBanner")->property("text").toString(), QString("No problems found by Watchtower."));
        QCOMPARE(find("modifiedAt")->property("text").toString(), QString("Modified 2 days ago"));

        // Senha reutilizada: a faixa diz em quantos outros itens, e Corrigir edita.
        auto get = m_daemon->results["get"].toObject();
        auto item = get["item"].toObject();
        item["id"] = "gmail-1";
        item["title"] = "Gmail";
        get["item"] = item;
        m_daemon->results["get"] = get;
        m_backend->selectItem("pessoal-0", "gmail-1");
        QTRY_COMPARE(find("watchtowerBanner")->property("kind").toString(), QString("warn"));
        QCOMPARE(find("watchtowerBanner")->property("text").toString(), QString("This password is also used in 1 other item."));
        QMetaObject::invokeMethod(find("watchtowerBannerFix"), "clicked");
        QTRY_VERIFY(find("titleField") && find("titleField")->isVisible());
        QMetaObject::invokeMethod(find("cancelEdit"), "clicked");
        QTRY_VERIFY(!find("titleField")->isVisible());

        // Dispensado na Watchtower: sem faixa.
        auto w = m_daemon->results["watchtower"].toObject();
        w["ignored"] = QJsonArray{QJsonObject{{"vault_id", "pessoal-0"}, {"id", "gmail-1"}}};
        m_daemon->results["watchtower"] = w;
        m_backend->loadWatchtower();
        QTRY_VERIFY(!find("watchtowerBanner")->isVisible());
    }

    // Edição: o medidor acompanha a senha digitada (o daemon estima), e a
    // senha gerada entra no campo.
    void editingUpdatesTheStrengthWhileTyping() {
        open(mockupVault);
        QTRY_COMPARE(find("itemList")->property("count").toInt(), 128);
        m_backend->selectItem("pessoal-0", "github-6");
        QTRY_VERIFY(find("editButton"));
        key(Qt::Key_E, Qt::ControlModifier);
        auto *password = find("edit_password");
        QTRY_VERIFY(password && password->isVisible());

        m_daemon->results["strength"] = QJsonObject{{"score", 1}, {"length", 6}};
        password->setProperty("text", "");
        password->forceActiveFocus();
        type("abc123");
        QTRY_COMPARE(find("strengthMeter")->property("score").toInt(), 1);
        QVERIFY(find("strengthMeter")->property("label").toString().contains(" 6 "));
        QCOMPARE(lastParams("strength").toObject().value("password").toString(), QString("abc123"));

        m_daemon->results["strength"] = QJsonObject{{"score", 4}, {"length", 12}};
        type("!Zq#9x");
        QTRY_COMPARE(find("strengthMeter")->property("score").toInt(), 4);
        QVERIFY(find("strengthMeter")->property("label").toString().contains(" 12 "));
        shot("main-editing-strength");

        // O gerador preenche o campo.
        m_daemon->results["generate"] = QJsonValue("Gerada-Pelo-Daemon-42");
        QObject *generator = find<QObject>("generatorPopup");
        auto *generate = find("generate_password");
        generate->forceActiveFocus(); // como no clique, o foco sai do campo
        QMetaObject::invokeMethod(generate, "clicked");
        QTRY_VERIFY(generator->property("opened").toBool());
        shot("generator");
        QMetaObject::invokeMethod(find("useGenerated"), "clicked");
        QTRY_COMPARE(password->property("text").toString(), QString("Gerada-Pelo-Daemon-42"));
    }

    // Desbloqueio: a conta aparece, o Enter destrava, e a senha errada mostra
    // o erro na própria tela até o usuário voltar a digitar.
    void unlockScreenShowsTheAccountAndErrors() {
        auto locked = [](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"quick_unlock", true}};
            d.results["accounts"] = QJsonArray{QJsonObject{{"account_id", "a1"}, {"email", "voce@exemplo.com"},
                                                           {"server_url", "https://cofre.exemplo.com"}, {"unlocked", false}}};
            d.errors["unlock"] = "senha incorreta";
        };
        QTemporaryDir dir;
        useGlass(dir);
        open(locked);
        QTRY_VERIFY(find("unlockAccount") && find("unlockAccount")->isVisible());
        QVERIFY(visibleText(find("unlockAccount")).contains("voce@exemplo.com"));
        QVERIFY(visibleText(find("unlockAccount")).contains("cofre.exemplo.com"));
        QVERIFY(find("unlockPassword")->hasActiveFocus());
        QVERIFY(!find("unlockError")->isVisible());
        QVERIFY(find("unlockQuick")->isVisible());
        type("errada");
        shot("glass-unlock");
        key(Qt::Key_Return);
        QTRY_VERIFY(m_daemon->called("unlock"));
        QCOMPARE(lastParams("unlock").toObject().value("password").toString(), QString("errada"));
        QTRY_VERIFY(find("unlockError")->isVisible());
        QCOMPARE(find("unlockError")->property("text").toString(), QString("senha incorreta"));
        QVERIFY(find("unlockPassword")->property("invalid").toBool());
        shot("unlock-error");
        type("x");
        QTRY_VERIFY(!find("unlockError")->isVisible());
        noGlass();
    }

    // Sem a chave efêmera no daemon (reiniciado, ou nunca destravado com a senha
    // mestra), o botão do login do sistema só daria erro: não aparece.
    void unlockHidesSystemSignInWhenUnavailable() {
        open([](FakeDaemon &d) { d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"quick_unlock", false}}; });
        QTRY_VERIFY(find("unlockPassword") && find("unlockPassword")->isVisible());
        QVERIFY(!find("unlockQuick")->isVisible());
    }

    // Digital cadastrada e pronta no polkit: o botão fala da digital, e antes da
    // primeira senha mestra uma dica explica a ordem.
    void unlockOffersTheFingerprint() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"fingerprint", true}, {"quick_unlock", false}};
        });
        QTRY_VERIFY(find("fingerprintHint") && find("fingerprintHint")->isVisible());
        QVERIFY(find("fingerprintHint")->property("text").toString().contains("Settings"));
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"fingerprint", true}, {"quick_unlock", false},
                                              {"quick_unlock_enabled", true}};
        });
        QTRY_VERIFY(find("fingerprintHint") && find("fingerprintHint")->property("text").toString().contains("master password once"));
        QVERIFY(!find("unlockQuick")->isVisible());
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"fingerprint", true}, {"quick_unlock", true}};
        });
        QTRY_VERIFY(find("unlockQuick") && find("unlockQuick")->isVisible());
        QCOMPARE(find("unlockQuick")->property("text").toString(), QString("Unlock with fingerprint"));
        QVERIFY(!find("fingerprintHint")->isVisible());
    }

    // O desbloqueio do mockup no recuo opaco (o com vidro sai no teste acima).
    void mockupUnlockOpaqueScene() {
        noGlass();
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"quick_unlock", true}};
            d.results["accounts"] = QJsonArray{QJsonObject{{"account_id", "a1"}, {"email", "voce@exemplo.com"},
                                                           {"server_url", "https://cofre.exemplo.com"}, {"unlocked", false}}};
        });
        QTRY_VERIFY(find("unlockAccount") && find("unlockAccount")->isVisible());
        type("senha-de-exemplo");
        QTest::qWait(100);
        shot("opaque-unlock");
        // No recuo, nada fica translúcido.
        QCOMPARE(find("windowBackground")->property("color").value<QColor>().alphaF(), 1.0);
    }

    // A tela do mockup GlassWatchtower: 1 vazada, 3 reutilizadas, 2 fracas e 5 sem 2FA.
    void mockupWatchtowerScene_data() {
        QTest::addColumn<bool>("glass");
        QTest::newRow("glass") << true;
        QTest::newRow("opaque") << false;
    }

    void mockupWatchtowerScene() {
        QFETCH(bool, glass);
        QTemporaryDir dir;
        if (glass)
            useGlass(dir);
        else
            noGlass();
        open([](FakeDaemon &d) {
            mockupVault(d);
            auto ref = [](const char *id, const char *title, const char *user, const char *vault = "Pessoal") {
                return QJsonObject{{"vault_id", "pessoal-0"}, {"id", id}, {"title", title}, {"username", user}, {"vault", vault}};
            };
            QJsonObject leaked = ref("linkedin-3", "LinkedIn", "voce@exemplo.com");
            leaked["count"] = 4;
            QJsonObject weak1 = ref("w1", "Roteador", "admin"), weak2 = ref("w2", "Fórum", "voce");
            weak1["strength"] = 0;
            weak2["strength"] = 1;
            QJsonArray no2fa;
            for (const char *t : {"Amazon", "Dropbox", "Twitter", "Steam", "PayPal"})
                no2fa.append(ref(t, t, "voce@exemplo.com"));
            d.results["watchtower"] = QJsonObject{
                {"breach_check", true}, {"last_check", double(QDateTime::currentMSecsSinceEpoch() - 5 * 60000)}, {"unchecked", 0},
                {"breached", QJsonArray{leaked}},
                {"reused", QJsonArray{QJsonObject{{"total", 3}, {"items", QJsonArray{ref("gmail-1", "Gmail", "voce@exemplo.com"),
                                                                                    ref("docker-0", "Docker Hub", "voce"),
                                                                                    ref("spotify-4", "Spotify", "voce@exemplo.com", "Família")}}}}},
                {"weak", QJsonArray{weak1, weak2}}, {"no_2fa", no2fa}, {"ignored", QJsonArray{}}};
        });
        resizeWindow(1168, 720);
        if (glass)
            QTRY_VERIFY(m_theme->blur());
        QMetaObject::invokeMethod(find("navWatchtower"), "clicked");
        QTRY_VERIFY(find("watchtowerPage"));
        QTRY_COMPARE(find("watchtowerReusedTitle")->property("text").toString().contains("3"), true);
        QVERIFY(find("watchtowerFix_breached_linkedin-3")->isVisible());
        QTest::qWait(100);
        shot(QString(glass ? "glass-" : "opaque-") + "watchtower");
        noGlass();
    }

    // A tela do mockup GlassQuick: a busca "banco" com 4 resultados.
    void mockupQuickScene_data() {
        QTest::addColumn<bool>("glass");
        QTest::newRow("glass") << true;
        QTest::newRow("opaque") << false;
    }

    void mockupQuickScene() {
        QFETCH(bool, glass);
        QTemporaryDir dir;
        if (glass)
            useGlass(dir);
        else
            noGlass();
        open([](FakeDaemon &d) {
            mockupVault(d);
            auto item = [](const char *id, const char *title, const char *detail, const char *vault = "Pessoal") {
                return QJsonObject{{"vault_id", "pessoal-0"}, {"vault", vault}, {"id", id}, {"title", title}, {"kind", "login"},
                                   {"detail", detail}, {"favorite", false}};
            };
            d.results["search"] = QJsonArray{item("inter-2", "Banco Inter", "agência 0001 · conta corrente"),
                                             item("bb-1", "Banco do Brasil", "voce · Família", "Família"),
                                             item("nubank-3", "Cartão Nubank", "Mastercard •••• 4821"),
                                             item("caixa-2", "Caixa — internet banking", "voce@exemplo.com")};
        }, true);
        if (glass)
            QTRY_VERIFY(m_theme->blur());
        if (glass)
            resizeWindow(680, 363);
        type("banco");
        QTRY_COMPARE(find("quickList")->property("count").toInt(), 4);
        QTest::qWait(100);
        shot(QString(glass ? "glass-" : "opaque-") + "quick");
        noGlass();
    }

    // Painel que desce da barra (layer-shell no app real): o pedido de
    // destravar e o desbloqueio num cartão só, sem ícone com fundo.
    void promptPanelScene() {
        QTemporaryDir dir;
        useGlass(dir);
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"quick_unlock", true}};
            d.results["accounts"] = QJsonArray{QJsonObject{{"account_id", "a1"}, {"email", "voce@exemplo.com"},
                                                           {"server_url", "https://cofre.exemplo.com"}, {"unlocked", false}}};
            d.results["prompt.get"] = QJsonObject{{"id", "p1"}, {"kind", "unlock"}, {"details", QJsonObject{{"requested_by", "native-host"}}}};
        }, false, "p1", true);
        QTRY_VERIFY(find("promptPanel") && find("promptPanel")->isVisible());
        QTRY_VERIFY(find("unlockPassword") && find("unlockPassword")->isVisible());
        QVERIFY(window()->height() < 420);
        shot("panel-prompt");
        noGlass();
    }

    void quickPanelScene() {
        QTemporaryDir dir;
        useGlass(dir);
        open([](FakeDaemon &d) { d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}}; }, true, {}, true);
        QTRY_VERIFY(find("unlockPassword") && find("unlockPassword")->isVisible());
        shot("panel-quick-locked");
        noGlass();
    }

    // A tela do mockup GlassMain, para comparar (tools/compare-mockup.sh).
    void mockupMainScene_data() {
        QTest::addColumn<bool>("glass");
        QTest::newRow("glass") << true;
        QTest::newRow("opaque") << false;
    }

    void mockupMainScene() {
        QFETCH(bool, glass);
        QTemporaryDir dir;
        if (glass)
            useGlass(dir);
        else
            noGlass();
        open(mockupVault);
        if (glass)
            QTRY_VERIFY(m_theme->blur());
        resizeWindow(1168, 720);
        QTRY_COMPARE(find("itemList")->property("count").toInt(), 128);
        m_backend->selectItem("pessoal-0", "github-6");
        QTest::qWait(100);
        shot(QString(glass ? "glass-" : "opaque-") + "main");
        noGlass();
    }

    // O fundo com a porta de cofre, desenhado de verdade em temas claros e
    // escuros: cada ponto fora do cartão mantém o texto secundário legível.
    void backdropScenes_data() {
        QTest::addColumn<QByteArray>("palette");
        QTest::addColumn<bool>("dark");
        QTest::newRow("light") << QByteArray(
            "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\ndark_background = \"#e3e4e8\"\ndarker_background = \"#d7d8dc\"\n"
            "lighter_background = \"#f7f8fa\"\nforeground = \"#4c4f69\"\ndark_foreground = \"#9ca0b0\"\nbright_foreground = \"#4c4f69\"\n"
            "red = \"#d20f39\"\nyellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#1e66f5\"\ncyan = \"#179299\"\n") << false;
        QTest::newRow("green") << QByteArray(
            "accent = \"#a7c080\"\nbackground = \"#2d353b\"\ndark_background = \"#272e33\"\ndarker_background = \"#1e2326\"\n"
            "lighter_background = \"#3d484d\"\nforeground = \"#d3c6aa\"\ndark_foreground = \"#859289\"\nbright_foreground = \"#e6dcc3\"\n") << true;
    }

    void backdropScenes() {
        QFETCH(QByteArray, palette);
        QFETCH(bool, dark);
        noGlass();
        QTemporaryDir dir;
        QVERIFY(QDir(dir.path()).mkpath("theme"));
        QFile colors(dir.filePath("theme/colors.toml"));
        QVERIFY(colors.open(QIODevice::WriteOnly));
        colors.write((dark ? "mode = \"dark\"\n" : "mode = \"light\"\n") + palette);
        colors.close();
        m_themeDir = dir.path();
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
            d.results["accounts"] = QJsonArray{QJsonObject{{"account_id", "a1"}, {"email", "voce@exemplo.com"},
                                                           {"server_url", "https://cofre.exemplo.com"}, {"unlocked", false}}};
        });
        QCOMPARE(m_theme->dark(), dark);
        QTRY_VERIFY(find("unlockAccount") && find("unlockAccount")->isVisible());
        QTRY_VERIFY(find("backdropLight")->isVisible());
        QTest::qWait(600);
        const QString name = QTest::currentDataTag();
        shot("backdrop-unlock-" + name);

        auto channel = [](double v) { return v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4); };
        auto luminance = [&](const QColor &c) {
            return 0.2126 * channel(c.redF()) + 0.7152 * channel(c.greenF()) + 0.0722 * channel(c.blueF());
        };
        // O texto de apoio, na cor que a tela usa.
        const double text = luminance(find("shortcutHintText")->property("color").value<QColor>());
        const QImage image = window()->grabWindow();
        double worst = 21, brightest = 0, darkest = 1;
        for (int y = 0; y < image.height(); y += 8) {
            for (int x = 0; x < image.width() / 4; x += 8) {
                const double bg = luminance(image.pixelColor(x, y));
                worst = std::min(worst, (std::max(bg, text) + 0.05) / (std::min(bg, text) + 0.05));
                brightest = std::max(brightest, bg);
                darkest = std::min(darkest, bg);
            }
        }
        QVERIFY2(worst >= 4.4, qPrintable(QString("contraste %1").arg(worst)));
        // A imagem aparece: o fundo não é uma cor só.
        QVERIFY2((brightest + 0.05) / (darkest + 0.05) > 1.15, qPrintable(QString::number(brightest / darkest)));

        open(mockupVault);
        QTRY_COMPARE(find("itemList")->property("count").toInt(), 128);
        m_backend->selectItem("pessoal-0", "github-6");
        QTest::qWait(700);
        shot("backdrop-main-" + name);
        noGlass();
    }

    // "Transparência" nas configurações: com o blur do Hyprland, a janela é
    // translúcida; desligar deixa opaca, e a escolha fica para a próxima vez.
    void transparencyPreference() {
        QTemporaryDir dir;
        const QString command = dir.filePath("hyprctl");
        QFile script(command);
        QVERIFY(script.open(QIODevice::WriteOnly));
        script.write("#!/bin/sh\necho '{\"option\": \"decoration:rounding\", \"int\": 14}'\necho\n"
                     "echo '{\"option\": \"decoration:blur:enabled\", \"bool\": true}'\n");
        script.close();
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        m_hyprctl = command;
        auto background = [this] { return find("windowBackground")->property("color").value<QColor>(); };
        auto settings = [](FakeDaemon &d) {
            unlocked(d);
            d.results["settings"] = QJsonObject{{"auto_lock_minutes", 10}};
        };

        open(settings);
        QTRY_VERIFY(m_theme->blur());
        QTRY_VERIFY(background().alphaF() < 1);
        shot("glass-on");

        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        auto *toggle = find("transparencySwitch");
        QVERIFY(toggle);
        QVERIFY(toggle->property("checked").toBool());
        QTest::mouseClick(window(), Qt::LeftButton, {}, toggle->mapToScene(QPointF(toggle->width() / 2, toggle->height() / 2)).toPoint());
        QTRY_VERIFY(!toggle->property("checked").toBool());
        QTRY_COMPARE(background().alphaF(), 1.0);

        // Reopened, the app remembers the choice.
        open(settings);
        QTRY_VERIFY(m_theme->blur());
        QTest::qWait(100);
        QCOMPARE(background().alphaF(), 1.0);
        QCOMPARE(QSettings().value("appearance/transparency").toBool(), false);

        QSettings().remove("appearance");
        m_hyprctl = "/nonexistent/hyprctl";
    }

    void onboardingPaths() {
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 0}};
            d.results["account.register"] = QJsonObject{{"needs_confirmation", true}, {"fingerprint", "SHA256:q7Lm…9xA"}};
        });
        shot("onboarding-signin");
        m_backend->registerAccount("https://senhas.exemplo.com", "CONVITE", "maria@exemplo.com", "senha longa demais", "");
        QTest::qWait(50);
        shot("onboarding-fingerprint");
    }

    void kitAndPairingScreens() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["account.kit"] = QJsonObject{{"email", "maria@exemplo.com"}, {"server_url", "https://senhas.exemplo.com"},
                                                   {"secret_key", "OP1-K3Q9P-7ZD2M-W8R4T-H6N1C-X5B0V-J2F7L"},
                                                   {"server_fingerprint", "SHA256:q7Lm3Vx2b9…"}};
            d.results["qr.encode"] = QJsonObject{{"svg", "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 3 3'><rect width='1' height='1'/><rect x='2' y='2' width='1' height='1'/></svg>"}};
            d.results["pair.start"] = QJsonObject{{"qr", "omapasswd-pair:1:x"}, {"pairing_id", "p1"}, {"expires_in", 300}};
        });
        m_backend->loadKit("senha");
        QTest::qWait(50);
        shot("kit");
        m_backend->clearKit();
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        QVERIFY(find("addDeviceButton"));
        QMetaObject::invokeMethod(find("addDeviceButton"), "clicked");
        QTRY_COMPARE(m_backend->pairing().value("state").toString(), QString("waiting"));
        QVERIFY(m_backend->pairing().contains("qr_svg"));
        shot("add-device");
    }

    void integrityStates_data() {
        QTest::addColumn<bool>("singleDevice");
        QTest::addColumn<QJsonObject>("vault");
        QTest::addColumn<QStringList>("expected");
        QTest::addColumn<QStringList>("absent");

        const QJsonObject head{{"vault_id", "v1"}, {"log", "items"}, {"timestamp", qint64(1730000000000)},
                               {"signature", "c2lnbmF0dXJh"}};
        QJsonObject mine = head, theirs = head;
        mine["seq"] = 41;
        mine["hash"] = "bWluaGE=";
        theirs["seq"] = 39;
        theirs["hash"] = "ZGVsZXM=";

        QTest::newRow("consistent")
            << false
            << QJsonObject{{"vault_id", "v1"}, {"code", "4KQ-7ZP"}, {"last_compared", qint64(1730000000000)},
                           {"needs_comparison", false}, {"fork", QJsonValue()}, {"frozen", false}}
            << QStringList{"4KQ-7ZP", "Last compared"}
            << QStringList{"Alert:", "Never compared", "only device", "Compare this code"};
        QTest::newRow("fork")
            << false
            << QJsonObject{{"vault_id", "v1"}, {"code", "4KQ-7ZP"}, {"last_compared", qint64(1730000000000)},
                           {"needs_comparison", false},
                           {"fork", QJsonObject{{"mine_seq", 41}, {"theirs_seq", 39},
                                                {"proof", QJsonObject{{"mine", mine}, {"theirs", theirs}}}}},
                           {"frozen", true}}
            << QStringList{"Alert:", "(41 and 39)", "Show proof"}
            << QStringList{"Never compared", "only device"};
        QTest::newRow("never-compared")
            << false
            << QJsonObject{{"vault_id", "v1"}, {"code", "4KQ-7ZP"}, {"last_compared", QJsonValue()},
                           {"needs_comparison", true}, {"fork", QJsonValue()}, {"frozen", false}}
            << QStringList{"Never compared with another device", "Compare this code"}
            << QStringList{"Alert:", "Last compared", "only device"};
        QTest::newRow("single-device")
            << true
            << QJsonObject{{"vault_id", "v1"}, {"code", "4KQ-7ZP"}, {"last_compared", QJsonValue()},
                           {"needs_comparison", true}, {"fork", QJsonValue()}, {"frozen", false}}
            << QStringList{"This is your only device", "Never compared"}
            << QStringList{"Alert:", "Last compared"};
    }

    void integrityStates() {
        QFETCH(bool, singleDevice);
        QFETCH(QJsonObject, vault);
        QFETCH(QStringList, expected);
        QFETCH(QStringList, absent);
        open([&](FakeDaemon &d) {
            unlocked(d);
            d.results["integrity"] = QJsonArray{QJsonObject{
                {"account_id", "a1"}, {"single_device", singleDevice},
                {"lan", QJsonObject{{"enabled", true}, {"listening", true}, {"peers_seen", singleDevice ? 0 : 1}}},
                {"vaults", QJsonArray{vault}}}};
        });
        QMetaObject::invokeMethod(find("navIntegrity"), "clicked");
        QTest::qWait(100);
        QVERIFY(m_daemon->called("integrity"));
        QCOMPARE(m_backend->integrity().size(), 1);
        const QString text = visibleText(window()->contentItem());
        for (const QString &e : expected) QVERIFY2(text.contains(e), qPrintable(e + " ausente em:\n" + text));
        for (const QString &a : absent) QVERIFY2(!text.contains(a), qPrintable(a + " não deveria aparecer em:\n" + text));

        if (vault.value("fork").isObject()) {
            // A prova começa escondida e mostra as duas cabeças assinadas.
            QVERIFY(!find("forkProof")->isVisible());
            QMetaObject::invokeMethod(find("forkProofToggle"), "clicked");
            QTest::qWait(50);
            QVERIFY(find("forkProof")->isVisible());
            const QString proof = find("forkProof")->property("text").toString();
            for (const char *part : {"\"mine\"", "\"theirs\"", "bWluaGE=", "ZGVsZXM=", "c2lnbmF0dXJh"})
                QVERIFY2(proof.contains(part), qPrintable(proof));
            shot("integrity");
        } else {
            shot(QString("integrity-") + QTest::currentDataTag());
        }
    }

    void themeSwitchRecolorsTheOpenWindow() {
        QTemporaryDir dir;
        auto writeTheme = [&](const QString &name, const char *accent) {
            QDir(dir.path()).mkpath(name);
            QFile f(dir.path() + "/" + name + "/colors.toml");
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write(QByteArray("accent = \"") + accent + "\"\n");
        };
        writeTheme("tokyo", "#7aa2f7");
        writeTheme("rose", "#eb6f92");
        QVERIFY(QFile::link(dir.path() + "/tokyo", dir.path() + "/theme"));
        m_themeDir = dir.path();
        open(unlocked);
        m_backend->selectItem("v1", "i2");
        QCOMPARE(m_theme->accent(), QString("#7aa2f7"));
        shot("theme-before");

        // Like omarchy-theme-set: a new symlink renamed over the old one.
        QVERIFY(QFile::link(dir.path() + "/rose", dir.path() + "/theme.new"));
        QVERIFY(::rename(QFile::encodeName(dir.path() + "/theme.new").constData(),
                         QFile::encodeName(dir.path() + "/theme").constData()) == 0);
        QTRY_COMPARE(m_theme->accent(), QString("#eb6f92"));
        shot("theme-after");
        m_themeDir.clear();
    }

    void ownerSharesAfterCheckingTheFingerprint() {
        open(anaWithFamily);
        QTRY_VERIFY(find("members_Família"));
        QMetaObject::invokeMethod(find("members_Família"), "clicked");
        QTRY_VERIFY(m_daemon->called("vault.members"));
        QTRY_VERIFY(find("member_bia@exemplo.com"));
        shot("vault-members");

        // Primeira vez: o daemon pede a conferência da impressão digital.
        m_daemon->results["vault.share"] = QJsonObject{{"needs_confirmation", true}, {"email", "caio@exemplo.com"},
                                                       {"fingerprint", "SHA256:9f2c 41ab 77d0 e3c1 05aa 6b19 c8e4 2d70"}};
        find("shareEmail")->forceActiveFocus();
        type("caio@exemplo.com");
        QMetaObject::invokeMethod(find("shareButton"), "clicked");
        QTRY_VERIFY(find("shareConfirm")->isVisible());
        QVERIFY(!lastParams("vault.share").toObject().contains("fingerprint"));
        shot("vault-share-confirm");
        m_daemon->results["vault.share"] = QJsonObject{{"shared", true}, {"email", "caio@exemplo.com"}};
        QMetaObject::invokeMethod(find("shareMatch"), "clicked");
        QTRY_COMPARE(lastParams("vault.share").toObject().value("fingerprint").toString(),
                     QString("SHA256:9f2c 41ab 77d0 e3c1 05aa 6b19 c8e4 2d70"));
        QCOMPARE(lastParams("vault.share").toObject().value("permission").toString(), QString("write"));
        QTRY_VERIFY(!find("shareConfirm")->isVisible());

        // Chave trocada pelo servidor: o compartilhamento para com alerta.
        m_daemon->errors["vault.share"] = "a chave de bia@exemplo.com mudou";
        m_daemon->errorCodes["vault.share"] = -32009;
        find("shareEmail")->forceActiveFocus();
        type("bia@exemplo.com");
        QMetaObject::invokeMethod(find("shareButton"), "clicked");
        QTRY_VERIFY(find("shareKeyChanged")->isVisible());
        shot("vault-share-key-changed");
    }

    void newVaultOpensItsMembersPage() {
        open([](FakeDaemon &d) {
            anaWithFamily(d);
            d.results["vault.create"] = QJsonObject{{"vault_id", "v2"}, {"name", "Família"}};
        });
        m_backend->createVault("Família");
        QTRY_VERIFY(m_daemon->called("vault.members"));
        QCOMPARE(lastParams("vault.create").toObject().value("name").toString(), QString("Família"));
    }

    void readOnlyMemberSeesSharedItemsButCannotEdit() {
        open(biaReadOnly);
        QTRY_COMPARE(m_backend->pendingShares().size(), 1);
        QTRY_VERIFY(find("pendingShare"));
        QTRY_VERIFY(find("promotion"));
        m_backend->selectItem("v2", "f1");
        QTRY_VERIFY(find("editButton"));
        QVERIFY(!find("editButton")->isEnabled());
        key(Qt::Key_E, Qt::ControlModifier);
        QVERIFY(!find("titleField") || !find("titleField")->isVisible());
        shot("shared-read-only");

        // Aceitar o cofre do Caio depois de conferir a impressão digital.
        QMetaObject::invokeMethod(find("reviewShare"), "clicked");
        QTRY_VERIFY(find("acceptShare"));
        QTRY_VERIFY(find<QObject>("acceptShareDialog")->property("opened").toBool());
        shot("accept-share");
        QMetaObject::invokeMethod(find("acceptShare"), "clicked");
        QTRY_VERIFY(m_daemon->called("shares.accept"));
        QCOMPARE(lastParams("shares.accept").toObject().value("fingerprint").toString(),
                 QString("SHA256:9f2c 41ab 77d0 e3c1 05aa 6b19 c8e4 2d70"));
    }

    void totpCodeRecoveryCodesAndQr() {
        open([](FakeDaemon &d) {
            unlocked(d);
            QJsonObject status = d.results["status"].toObject();
            status["clock_skew"] = 125;
            d.results["status"] = status;
            const QJsonValue hidden = QString("••••••");
            d.results["get"] = QJsonObject{
                {"vault_id", "v1"},
                {"item", QJsonObject{{"id", "i2"}, {"title", "GitHub"},
                                     {"data", QJsonObject{{"type", "login"}, {"username", "maria.dev"}, {"password", hidden},
                                                          {"totp", hidden},
                                                          {"recovery_codes", QJsonArray{
                                                              QJsonObject{{"code", hidden}, {"used", true}},
                                                              QJsonObject{{"code", hidden}, {"used", false}},
                                                              QJsonObject{{"code", hidden}, {"used", false}}}}}}}}};
            d.results["totp"] = QJsonObject{{"code", "123456"}, {"remaining", 3}, {"period", 30}};
            d.results["recovery_code.mark"] = QJsonObject{{"remaining", 1}};
            d.results["totp.scan"] = QJsonObject{{"text", "otpauth://totp/Exemplo:ana%40exemplo.com?secret=JBSWY3DPEHPK3PXP"},
                                                 {"issuer", "Exemplo"}, {"account", "ana@exemplo.com"}};
        });
        m_backend->selectItem("v1", "i2");
        QTRY_VERIFY(find("totpCountdown") && find("totpCountdown")->isVisible());
        QCOMPARE(find("value__totp")->property("text").toString(), QString("123 456"));
        QVERIFY(find("recoveryCount")->property("text").toString().contains(QRegularExpression("2\\D+3")));
        shot("totp-item");

        // O anel conta os segundos e busca o próximo código ao zerar.
        QTRY_COMPARE(m_backend->totpRemaining(), 2);
        QTRY_VERIFY_WITH_TIMEOUT(count("totp") >= 2, 5000);

        // Marcar o terceiro código como usado.
        QQuickItem *box = find("recovery_2")->childItems().first();
        QTest::mouseClick(window(), Qt::LeftButton, {}, box->mapToScene(QPointF(box->width() / 2, box->height() / 2)).toPoint());
        QTRY_VERIFY(m_daemon->called("recovery_code.mark"));
        QCOMPARE(lastParams("recovery_code.mark").toObject().value("index").toInt(), 2);
        QCOMPARE(lastParams("recovery_code.mark").toObject().value("used").toBool(), true);

        // Item novo pelo QR: segredo, emissor e conta preenchidos.
        key(Qt::Key_N, Qt::ControlModifier);
        QTRY_VERIFY(find("titleField") && find("titleField")->isVisible());
        QMetaObject::invokeMethod(find("scanTotpScreen"), "clicked");
        QTRY_COMPARE(find("titleField")->property("text").toString(), QString("Exemplo"));
        QCOMPARE(find("edit_username")->property("text").toString(), QString("ana@exemplo.com"));
        QVERIFY(find("edit_totp")->property("text").toString().startsWith("otpauth://totp/Exemplo"));
        shot("totp-scanned");

        // Segredo inválido: o erro aparece e o item não é salvo.
        m_daemon->errors["totp.parse"] = "segredo 2FA inválido (Base32)";
        m_daemon->errorCodes["totp.parse"] = -32602;
        find("edit_totp")->setProperty("text", "");
        find("edit_totp")->forceActiveFocus();
        type("abc!");
        QTRY_VERIFY(find("totpError")->isVisible());
        key(Qt::Key_S, Qt::ControlModifier);
        QVERIFY(!m_daemon->called("item.save"));
        shot("totp-invalid");
    }

    void securityKeyUnlockSettingsAndSignIn() {
        // Tela de desbloqueio: PIN e toque.
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1},
                                              {"security_key", QJsonObject{{"enrolled", true}, {"password_required", false},
                                                                           {"library", true}, {"connected", true}}}};
        });
        // "Usar chave de segurança" mostra o PIN e o botão da chave.
        QTRY_VERIFY(find("showKeyUnlock") && find("showKeyUnlock")->isVisible());
        QVERIFY(!find("unlockWithKey")->isVisible());
        QMetaObject::invokeMethod(find("showKeyUnlock"), "clicked");
        QTRY_VERIFY(find("unlockWithKey")->isVisible());
        QVERIFY(!find("securityKeyNotice")->isVisible());
        find("unlockKeyPin")->forceActiveFocus();
        type("1234");
        shot("unlock-security-key");
        QMetaObject::invokeMethod(find("unlockWithKey"), "clicked");
        QTRY_VERIFY(m_daemon->called("unlock.fido2"));
        QCOMPARE(lastParams("unlock.fido2").toObject().value("pin").toString(), QString("1234"));

        // 14 dias sem a senha: o botão some e o aviso explica.
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1},
                                              {"security_key", QJsonObject{{"enrolled", true}, {"password_required", true},
                                                                           {"library", true}, {"connected", true}}}};
        });
        QTRY_VERIFY(find("securityKeyNotice") && find("securityKeyNotice")->isVisible());
        QVERIFY(!find("unlockWithKey")->isVisible());
        shot("unlock-key-password-due");

        // Configurações: chaves cadastradas, cadastro recusado e remoção.
        open([](FakeDaemon &d) {
            unlocked(d);
            QJsonObject status = d.results["status"].toObject();
            status["security_key"] = QJsonObject{{"enrolled", true}, {"library", true}, {"connected", true}};
            d.results["status"] = status;
            d.results["settings"] = QJsonObject{{"auto_lock_minutes", 10}, {"clipboard_clear_secs", 90}};
            d.results["devices"] = QJsonArray{};
            d.results["security_keys"] = QJsonObject{
                {"keys", QJsonArray{QJsonObject{{"method_id", "fido2:aa"}, {"name", "YubiKey azul"}, {"created_at", qint64(1790000000000)}},
                                    QJsonObject{{"method_id", "fido2:bb"}, {"name", "YubiKey reserva"}, {"created_at", qint64(1791000000000)}}}},
                {"require_second_factor", true}};
            d.errors["security_keys.add"] = "esta chave não suporta a extensão hmac-secret, necessária para destravar o cofre; use uma chave FIDO2 mais recente";
            d.errorCodes["security_keys.add"] = -32012;
            d.results["security_keys.remove"] = QJsonObject{{"removed", QJsonArray{"fido2:aa"}}, {"kept", QJsonArray{"fido2:bb"}}};
        });
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTRY_VERIFY(find("securityKey_YubiKey azul"));
        QVERIFY(find("requireSecondFactor")->property("checked").toBool());
        shot("settings-security-keys");

        QMetaObject::invokeMethod(find("addSecurityKey"), "clicked");
        QTRY_VERIFY(find<QObject>("addKeyDialog")->property("opened").toBool());
        find("keyName")->forceActiveFocus();
        type("Antiga");
        QMetaObject::invokeMethod(find("addKeyConfirm"), "clicked");
        QTRY_VERIFY(find("addKeyFailure")->isVisible());
        QCOMPARE(lastParams("security_keys.add").toObject().value("name").toString(), QString("Antiga"));
        shot("add-key-no-hmac-secret");
        key(Qt::Key_Escape);
        QTRY_VERIFY(!find<QObject>("addKeyDialog")->property("opened").toBool());

        QObject *remove = find<QObject>("removeKeyDialog");
        const QVariant target = QVariantMap{{"method_id", "fido2:aa"}, {"name", "YubiKey azul"}};
        QMetaObject::invokeMethod(remove, "openFor", Q_ARG(QVariant, target));
        QTRY_VERIFY(remove->property("opened").toBool());
        find("removeKeyPassword")->forceActiveFocus();
        type("senha mestra");
        shot("remove-security-key");
        QMetaObject::invokeMethod(find("removeKeyConfirm"), "clicked");
        QTRY_VERIFY(m_daemon->called("security_keys.remove"));
        const QJsonObject p = lastParams("security_keys.remove").toObject();
        QCOMPARE(p.value("method_id").toString(), QString("fido2:aa"));
        QCOMPARE(p.value("keep").toArray().size(), 1);
        QCOMPARE(p.value("keep").toArray().first().toObject().value("method_id").toString(), QString("fido2:bb"));

        // Entrar num dispositivo novo de uma conta que exige a chave.
        open([](FakeDaemon &d) {
            d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 0}};
            d.errors["account.add"] = "esta conta exige a chave de segurança";
            d.errorCodes["account.add"] = -32010;
        });
        m_backend->addAccount("https://senhas.exemplo.com", "maria@exemplo.com", "senha", "OP1-X", "SHA256:q7Lm…9xA");
        QTRY_VERIFY(find("secondFactorBox") && find("secondFactorBox")->isVisible());
        shot("onboarding-security-key");
    }

    void sshSignPromptsAndKeyImport() {
        // Pedido local: "permitir até travar" lembra a aprovação.
        openApproval("ssh.sign", sshDetails(), true);
        QTRY_VERIFY(find("promptRemember")->isEnabled());
        QVERIFY(visibleText(find("promptPanel")).contains("(PID 3387790)"));
        shot("prompt-ssh-remember");
        QMetaObject::invokeMethod(find("promptRemember"), "clicked");
        QCOMPARE(lastAnswer().value("remember").toBool(), true);

        // Encaminhado: os dois hosts, sem "lembrar".
        openApproval("ssh.sign", {{"key", "Notebook"}, {"host", "db.interno"}, {"via", "bastiao.exemplo.com"},
                                  {"forwarded", true}, {"can_remember", false}}, true);
        QVERIFY(!find("promptRemember")->isVisible());
        QVERIFY(visibleText(find("promptPanel")).contains("bastiao.exemplo.com"));
        shot("prompt-ssh-forwarded");

        // Importar uma chave com senha.
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}}};
            d.errors["ssh.import"] = "a chave é protegida por senha: informe a senha da chave";
            d.errorCodes["ssh.import"] = -32015;
        });
        QObject *dialog = find<QObject>("sshKeyDialog");
        QMetaObject::invokeMethod(dialog, "openFresh");
        QTRY_VERIFY(dialog->property("opened").toBool());
        emit m_backend->sshKeyFilePicked("/home/ana/.ssh/id_ed25519");
        QTRY_VERIFY(find("importSshKey")->isVisible());
        QMetaObject::invokeMethod(find("importSshKey"), "clicked");
        QTRY_VERIFY(find("sshPassphrase")->isVisible());
        QVERIFY(!find("importSshKey")->isEnabled());
        find("sshPassphrase")->forceActiveFocus();
        type("senha da chave");
        shot("ssh-import-passphrase");
        m_daemon->errors.clear();
        m_daemon->results["ssh.import"] = QJsonObject{{"vault_id", "v1"}, {"id", "k1"}};
        QMetaObject::invokeMethod(find("importSshKey"), "clicked");
        const QJsonObject p = lastParams("ssh.import").toObject();
        QCOMPARE(p.value("path").toString(), QString("/home/ana/.ssh/id_ed25519"));
        QCOMPARE(p.value("passphrase").toString(), QString("senha da chave"));
        QTRY_VERIFY(!dialog->property("opened").toBool());
    }

    void watchtowerListsIssuesFixesAndWarnsOnSave() {
        auto vault = [](FakeDaemon &d) {
            unlocked(d);
            d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}}};
            auto item = [](const char *id, const char *title, const char *user) {
                QJsonObject o = summary(id, title, user);
                return o;
            };
            QJsonObject router = item("r1", "Roteador da sala", "admin");
            QJsonObject leaked = router;
            leaked["count"] = 4242;
            QJsonObject weak = router;
            weak["strength"] = 0;
            d.results["watchtower"] = QJsonObject{
                {"breach_check", true},
                {"last_check", 1762600000000.0},
                {"unchecked", 0},
                {"breached", QJsonArray{leaked}},
                {"reused", QJsonArray{QJsonObject{{"total", 3},
                                                  {"items", QJsonArray{item("l1", "Loja Exemplo", "ana@exemplo.com"),
                                                                       item("l2", "Fórum de Fotografia", "ana"),
                                                                       item("l3", "Banco Exemplo", "ana.silva")}}}}},
                {"weak", QJsonArray{weak}},
                {"no_2fa", QJsonArray{item("e1", "E-mail pessoal", "ana@exemplo.com")}},
                {"ignored", QJsonArray{item("n1", "NAS de testes", "admin")}}};
            d.results["watchtower.check"] = d.results["watchtower"];
            d.results["get"] = QJsonObject{
                {"vault_id", "v1"},
                {"item", QJsonObject{{"id", "r1"}, {"title", "Roteador da sala"},
                                     {"data", QJsonObject{{"type", "login"}, {"username", "admin"}, {"password", "admin123"},
                                                          {"urls", QJsonArray{QJsonObject{{"url", "http://192.168.0.1"}}}}}}}}};
            d.results["item.save"] = QJsonObject{{"vault_id", "v1"}, {"id", "r1"}};
        };
        open(vault);
        // O número de vazadas aparece na barra lateral desde o desbloqueio.
        QTRY_COMPARE(find("navWatchtower")->property("badge").toInt(), 1);
        QMetaObject::invokeMethod(find("navWatchtower"), "clicked");
        QTRY_VERIFY(find("watchtowerPage"));
        QTRY_VERIFY(find("watchtowerBreachedTitle")->isVisible());
        QVERIFY(find("watchtowerReusedTitle")->property("text").toString().contains("(3)"));
        QVERIFY(find("watchtowerWeakTitle")->isVisible());
        QVERIFY(find("watchtowerNo2faTitle")->isVisible());
        QVERIFY(find("watchtowerFix_reused_l2"));
        QVERIFY(!find("watchtowerOff")->isVisible());
        shot("watchtower");

        // Checar agora.
        QMetaObject::invokeMethod(find("watchtowerCheck"), "clicked");
        QTRY_VERIFY(m_daemon->called("watchtower.check"));
        QCOMPARE(lastParams("watchtower.check").toObject().value("force").toBool(), false);

        // Ignorar uma fraca e voltar a mostrar uma ignorada.
        QMetaObject::invokeMethod(find("watchtowerIgnore_weak_r1"), "clicked");
        QCOMPARE(lastParams("watchtower.ignore").toObject(),
                 (QJsonObject{{"vault", "v1"}, {"item", "r1"}, {"ignored", true}}));
        QMetaObject::invokeMethod(find("watchtowerShowIgnored"), "clicked");
        QTRY_VERIFY(find("watchtowerUnignore_ignored_n1"));
        shot("watchtower-ignored");
        QMetaObject::invokeMethod(find("watchtowerUnignore_ignored_n1"), "clicked");
        QCOMPARE(lastParams("watchtower.ignore").toObject(),
                 (QJsonObject{{"vault", "v1"}, {"item", "n1"}, {"ignored", false}}));

        // Corrigir: abre o item já em edição.
        QMetaObject::invokeMethod(find("watchtowerFix_breached_r1"), "clicked");
        QTRY_VERIFY(find("edit_password") && find("edit_password")->isVisible());
        QCOMPARE(lastParams("get").toObject().value("item").toString(), QString("r1"));

        // Senha nova que aparece em vazamentos: aviso antes de concluir.
        m_daemon->results["watchtower.password"] = QJsonObject{{"breach_check", true}, {"count", 37615}};
        find("edit_password")->forceActiveFocus();
        key(Qt::Key_A, Qt::ControlModifier);
        type("senha123");
        key(Qt::Key_S, Qt::ControlModifier);
        QObject *warning = find<QObject>("breachDialog");
        QTRY_VERIFY(warning->property("opened").toBool());
        QCOMPARE(lastParams("watchtower.password").toObject().value("password").toString(), QString("senha123"));
        QVERIFY(!m_daemon->called("item.save"));
        shot("watchtower-save-warning");

        // "Gerar outra" volta à edição com o gerador aberto, sem salvar.
        QMetaObject::invokeMethod(find("breachGenerate"), "clicked");
        QTRY_VERIFY(!warning->property("opened").toBool());
        QObject *generator = find<QObject>("generatorPopup");
        QTRY_VERIFY(generator->property("opened").toBool());
        QMetaObject::invokeMethod(generator, "close");
        QTRY_VERIFY(!generator->property("opened").toBool());
        QVERIFY(!m_daemon->called("item.save"));

        // Esc fecha o aviso sem salvar; "Salvar mesmo assim" salva.
        key(Qt::Key_S, Qt::ControlModifier);
        QTRY_VERIFY(warning->property("opened").toBool());
        key(Qt::Key_Escape);
        QTRY_VERIFY(!warning->property("opened").toBool());
        QVERIFY(!m_daemon->called("item.save"));
        key(Qt::Key_S, Qt::ControlModifier);
        QTRY_VERIFY(warning->property("opened").toBool());
        QMetaObject::invokeMethod(find("breachSaveAnyway"), "clicked");
        QTRY_VERIFY(m_daemon->called("item.save"));
        QTRY_VERIFY(!warning->property("opened").toBool());

        // Senha fora dos vazamentos, ou checagem desligada: salva direto.
        m_daemon->calls.clear();
        m_daemon->results["watchtower.password"] = QJsonObject{{"breach_check", false}, {"count", QJsonValue()}};
        m_backend->selectItem("v1", "r1");
        QTRY_VERIFY(find("value_password"));
        key(Qt::Key_E, Qt::ControlModifier);
        QTRY_VERIFY(find("edit_password") && find("edit_password")->isVisible());
        find("edit_password")->forceActiveFocus();
        key(Qt::Key_A, Qt::ControlModifier);
        type("Outra-Senha-Forte-2026");
        key(Qt::Key_S, Qt::ControlModifier);
        QTRY_VERIFY(m_daemon->called("item.save"));
        QVERIFY(!warning->property("opened").toBool());

        // Checagem desligada: a Watchtower avisa e não oferece "Checar agora".
        m_daemon->results["watchtower"] = QJsonObject{{"breach_check", false}, {"breached", QJsonArray{}},
                                                       {"reused", QJsonArray{}}, {"weak", QJsonArray{}},
                                                       {"no_2fa", QJsonArray{}}, {"ignored", QJsonArray{}}};
        QMetaObject::invokeMethod(find("navWatchtower"), "clicked");
        m_backend->loadWatchtower();
        QTRY_VERIFY(find("watchtowerOff") && find("watchtowerOff")->isVisible());
        QVERIFY(!find("watchtowerCheck")->isVisible());
        QVERIFY(find("watchtowerClean")->isVisible());
        QVERIFY(!find("navWatchtower")->property("text").toString().contains("("));
        shot("watchtower-off");
    }

    // The README picture: the default theme, glass on and made-up data. With
    // OMAPASSWD_README_SHOT=<file.png> it saves the (translucent) window there;
    // tools/readme-shot.sh puts it over a wallpaper.
    void readmeScreenshot() {
        QTemporaryDir dir;
        useGlass(dir);
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["vaults"] = QJsonArray{
                QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}, {"items", 5}},
                QJsonObject{{"vault_id", "v2"}, {"name", "Família"}, {"permission", "manage"}, {"shared", true}, {"items", 1}},
                QJsonObject{{"vault_id", "v3"}, {"name", "Trabalho"}, {"permission", "write"}, {"shared", true}, {"items", 1}}};
            auto row = [](const char *id, const char *title, const char *user, const char *kind) {
                QJsonObject o = summary(id, title, user);
                o["kind"] = kind;
                return o;
            };
            d.results["list"] = QJsonArray{row("i1", "Banco Exemplo", "maria.silva", "login"), row("i2", "GitHub", "maria.dev", "login"),
                                           row("i3", "Streaming da família", "familia@exemplo.com", "login"),
                                           row("i4", "Wi-Fi de casa", "", "wifi_network"), row("i5", "Servidor do homelab", "", "ssh_key"),
                                           row("i6", "Cartão Exemplo", "", "card"), row("i7", "Loja de Fotografia", "maria", "login")};
            d.results["get"] = QJsonObject{
                {"vault_id", "v1"},
                {"item", QJsonObject{{"id", "i2"}, {"title", "GitHub"}, {"favorite", true}, {"notes", "Conta principal."},
                                     {"tags", QJsonArray{"trabalho"}},
                                     {"data", QJsonObject{{"type", "login"}, {"username", "maria.dev"}, {"password", "••••••"},
                                                          {"totp", "••••••"},
                                                          {"urls", QJsonArray{QJsonObject{{"url", "https://github.com"}}}}}}}}};
            d.results["totp"] = QJsonObject{{"code", "482913"}, {"remaining", 21}, {"period", 30}};
            d.results["watchtower"] = QJsonObject{{"breach_check", true}, {"breached", QJsonArray{}}, {"reused", QJsonArray{}},
                                                  {"weak", QJsonArray{}}, {"no_2fa", QJsonArray{}}, {"ignored", QJsonArray{}}};
        });
        // Pelo teclado, como uma pessoa: a lista e o detalhe mostram o mesmo item.
        key(Qt::Key_F, Qt::ControlModifier);
        key(Qt::Key_Down);
        key(Qt::Key_Down);
        key(Qt::Key_Return);
        QCOMPARE(find("itemList")->property("currentIndex").toInt(), 1);
        QTRY_VERIFY(find("totpCountdown") && find("totpCountdown")->isVisible());
        QTRY_VERIFY(find("navWatchtower"));
        QTRY_VERIFY(m_theme->blur());
        const QString path = qEnvironmentVariable("OMAPASSWD_README_SHOT");
        if (!path.isEmpty()) {
            QTest::qWait(200);
            QVERIFY(window()->grabWindow().save(path));
        }
        noGlass();
    }

    void attachmentsAddSaveAndRemove() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}}};
            d.results["get"] = QJsonObject{
                {"vault_id", "v1"},
                {"missing_attachments", QJsonArray{"a2"}},
                {"item", QJsonObject{{"id", "n1"}, {"title", "Documentos da casa"},
                                     {"attachments", QJsonArray{
                                         QJsonObject{{"id", "a1"}, {"file_name", "certidão.pdf"}, {"mime_type", "application/pdf"}, {"size", 300000}},
                                         QJsonObject{{"id", "a2"}, {"file_name", "recibo.txt"}, {"mime_type", "text/plain"}, {"size", 6}}}},
                                     {"data", QJsonObject{{"type", "secure_note"}}}}}};
            d.results["attachment.add"] = QJsonObject{{"id", "a3"}, {"file_name", "planta.png"}, {"size", 20}};
            d.results["attachment.save"] = QJsonObject{{"path", "/home/ana/certidão.pdf"}, {"size", 300000}};
            d.results["attachment.remove"] = QJsonObject{{"removed", "a1"}};
        });
        m_backend->selectItem("v1", "n1");
        QTRY_VERIFY(find("saveAttachment_1"));
        QVERIFY(find("attachments")->isVisible());
        QVERIFY(find("saveAttachment_0")->isEnabled());
        QVERIFY(!find("saveAttachment_1")->isEnabled());
        shot("attachments");

        m_picker->path = "/home/ana/certidão.pdf";
        QMetaObject::invokeMethod(find("saveAttachment_0"), "clicked");
        QCOMPARE(m_picker->asked.last(), QString("save:certidão.pdf:*.pdf"));
        QCOMPARE(lastParams("attachment.save").toObject(),
                 (QJsonObject{{"vault", "v1"}, {"item", "n1"}, {"attachment", "a1"}, {"path", "/home/ana/certidão.pdf"}}));

        m_picker->path = "/home/ana/planta.png";
        QMetaObject::invokeMethod(find("addAttachment"), "clicked");
        QCOMPARE(lastParams("attachment.add").toObject(),
                 (QJsonObject{{"vault", "v1"}, {"item", "n1"}, {"path", "/home/ana/planta.png"}}));

        QMetaObject::invokeMethod(find("removeAttachment_0"), "clicked");
        QObject *dialog = find<QObject>("removeAttachmentDialog");
        QTRY_VERIFY(dialog->property("opened").toBool());
        QVERIFY(!m_daemon->called("attachment.remove"));
        shot("attachments-remove");
        QMetaObject::invokeMethod(find("removeAttachmentConfirm"), "clicked");
        QTRY_VERIFY(m_daemon->called("attachment.remove"));
        QCOMPARE(lastParams("attachment.remove").toObject().value("attachment").toString(), QString("a1"));

        // Em edição, os anexos saem de cena (anexar grava o item na hora).
        key(Qt::Key_E, Qt::ControlModifier);
        QTRY_VERIFY(!find("attachments")->isVisible());
    }

    void importExportAndBackupWizards() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}},
                                             QJsonObject{{"vault_id", "v2"}, {"name", "Família"}, {"permission", "manage"}}};
            d.results["settings"] = QJsonObject{{"backups", true}, {"backup_dir", ""}, {"auto_lock_minutes", 10}};
            d.results["backups.status"] = QJsonObject{
                {"enabled", true}, {"dir", "/home/ana/.local/share/omapasswd/backups"}, {"keep", 8}, {"verify_reminder", true},
                {"accounts", QJsonArray{QJsonObject{{"email", "ana@exemplo.com"}, {"last_backup", 1762600000000.0},
                                                    {"copies", 3}, {"last_verified", QJsonValue()}}}}};
        });
        QMetaObject::invokeMethod(find("navData"), "clicked");
        QTRY_VERIFY(find("dataPage"));
        QTRY_VERIFY(find("verifyReminder") && find("verifyReminder")->isVisible());
        QVERIFY(find("backupDir")->property("text").toString().contains("/home/ana/.local/share/omapasswd/backups"));
        shot("data");

        // CSV genérico: mapear as colunas, ver a prévia, mesclar duplicatas.
        m_picker->path = "/home/ana/Downloads/planilha.csv";
        m_daemon->results["import.preview"] = QJsonObject{
            {"needs_mapping", true}, {"format", "csv"}, {"file_name", "planilha.csv"}, {"rows", 2},
            {"headers", QJsonArray{"Nome", "Site", "Login", "Senha", "Extra"}},
            {"sample", QJsonArray{QJsonArray{"Banco Exemplo", "https://banco.exemplo.net", "ana.silva", "••••••", "agência 1"}}},
            {"suggested", QJsonArray{QJsonObject{{"role", "title"}}, QJsonObject{{"role", "url"}}, QJsonObject{{"role", "username"}},
                                     QJsonObject{{"role", "password"}}, QJsonObject{{"role", "field"}, {"label", "Extra"}}}}};
        QMetaObject::invokeMethod(find("importButton"), "clicked");
        QVERIFY(m_picker->asked.last().contains("*.1pux"));
        QObject *dialog = find<QObject>("importDialog");
        QTRY_VERIFY(dialog->property("opened").toBool());
        QCOMPARE(dialog->property("step").toString(), QString("mapping"));
        QTRY_VERIFY(find("mapColumn_4"));
        shot("import-mapping");
        QMetaObject::invokeMethod(find("mapColumn_4"), "activated", Q_ARG(int, 8));
        m_daemon->results["import.preview"] = QJsonObject{
            {"id", "imp1"}, {"format", "csv"}, {"file_name", "planilha.csv"}, {"vault", "v1"},
            {"counts", QJsonObject{{"total", 2}, {"by_kind", QJsonObject{{"login", 2}}}, {"attachments", 0}}},
            {"converted", QJsonArray{}}, {"duplicates", QJsonArray{"Banco Exemplo"}}};
        QMetaObject::invokeMethod(find("importNext"), "clicked");
        const QJsonArray mapping = lastParams("import.preview").toObject().value("mapping").toArray();
        QCOMPARE(mapping.size(), 5);
        QCOMPARE(mapping[4].toObject(), (QJsonObject{{"role", "ignore"}}));
        QCOMPARE(mapping[0].toObject(), (QJsonObject{{"role", "title"}}));
        QTRY_COMPARE(dialog->property("step").toString(), QString("preview"));
        QTRY_VERIFY(find("importDuplicates")->isVisible());
        shot("import-preview");
        find("dupMerge")->setProperty("checked", true);
        m_daemon->results["import.commit"] = QJsonObject{{"created", 1}, {"merged", 1}, {"skipped", 0}, {"attachments", 0},
                                                         {"path", "/home/ana/Downloads/planilha.csv"}, {"file_name", "planilha.csv"}};
        QMetaObject::invokeMethod(find("importNext"), "clicked");
        QCOMPARE(lastParams("import.commit").toObject(),
                 (QJsonObject{{"id", "imp1"}, {"vault", "v1"}, {"duplicates", "merge"}}));
        QTRY_COMPARE(dialog->property("step").toString(), QString("done"));
        QVERIFY(find("importDeleteReminder")->property("text").toString().contains("/home/ana/Downloads/planilha.csv"));
        shot("import-done");
        QMetaObject::invokeMethod(find("importNext"), "clicked");
        QTRY_VERIFY(!dialog->property("opened").toBool());
        QVERIFY(!m_daemon->called("import.cancel"));

        // .1pux com item sem equivalente; cancelar descarta a importação.
        m_picker->path = "/home/ana/Downloads/1PasswordExport.1pux";
        m_daemon->results["import.preview"] = QJsonObject{
            {"id", "imp2"}, {"format", "one_pux"}, {"file_name", "1PasswordExport.1pux"}, {"vault", "v1"},
            {"counts", QJsonObject{{"total", 3}, {"by_kind", QJsonObject{{"login", 1}, {"secure_note", 1}, {"ssh_key", 1}}}, {"attachments", 1}}},
            {"converted", QJsonArray{QJsonObject{{"title", "Passaporte"}, {"from", "Passaporte"}}}}, {"duplicates", QJsonArray{}}};
        QMetaObject::invokeMethod(find("importButton"), "clicked");
        QTRY_VERIFY(dialog->property("opened").toBool());
        QTRY_VERIFY(find("importConverted")->isVisible());
        QVERIFY(!find("importDuplicates")->isVisible());
        shot("import-1pux");
        QMetaObject::invokeMethod(dialog, "reject");
        QTRY_VERIFY(m_daemon->called("import.cancel"));
        QCOMPARE(lastParams("import.cancel").toObject().value("id").toString(), QString("imp2"));

        // Exportar em claro: aviso e senha mestra.
        QMetaObject::invokeMethod(find("exportButton"), "clicked");
        QObject *exportDialog = find<QObject>("exportDialog");
        QTRY_VERIFY(exportDialog->property("opened").toBool());
        find("exportPlain")->setProperty("checked", true);
        QTRY_VERIFY(find("exportPlainWarning")->isVisible());
        QVERIFY(!find("exportGo")->isEnabled());
        find("exportMaster")->setProperty("text", "senha mestra");
        QTRY_VERIFY(find("exportGo")->isEnabled());
        shot("export-plain");
        m_picker->path = "/home/ana/omapasswd.json";
        m_daemon->results["export.json"] = QJsonObject{{"items", 12}, {"attachments", 1}, {"path", "/home/ana/omapasswd.json"}};
        QMetaObject::invokeMethod(find("exportGo"), "clicked");
        QCOMPARE(lastParams("export.json").toObject(),
                 (QJsonObject{{"path", "/home/ana/omapasswd.json"}, {"master_password", "senha mestra"}}));
        QVERIFY(m_picker->asked.last().endsWith("*.json"));
        QTRY_VERIFY(!exportDialog->property("opened").toBool());
        QTRY_VERIFY(find("dataMessage")->isVisible());

        // Exportar cifrado, só um cofre: a senha precisa de 8 caracteres e de confirmação.
        QMetaObject::invokeMethod(find("exportButton"), "clicked");
        QTRY_VERIFY(exportDialog->property("opened").toBool());
        find("exportScope")->setProperty("currentIndex", 2);
        find("exportPassword")->setProperty("text", "curta");
        find("exportConfirm")->setProperty("text", "curta");
        QVERIFY(!find("exportGo")->isEnabled());
        find("exportPassword")->setProperty("text", "senha do backup");
        QVERIFY(!find("exportGo")->isEnabled());
        find("exportConfirm")->setProperty("text", "senha do backup");
        QTRY_VERIFY(find("exportGo")->isEnabled());
        m_picker->path = "/home/ana/familia.opwbackup";
        m_daemon->results["export.backup"] = QJsonObject{{"items", 4}, {"attachments", 0}, {"path", "/home/ana/familia.opwbackup"}};
        QMetaObject::invokeMethod(find("exportGo"), "clicked");
        QCOMPARE(lastParams("export.backup").toObject(),
                 (QJsonObject{{"path", "/home/ana/familia.opwbackup"}, {"password", "senha do backup"}, {"vault", "v2"}}));
        QVERIFY(m_picker->asked.last().endsWith(".opwbackup:*.opwbackup"));
        QTRY_VERIFY(!exportDialog->property("opened").toBool());

        // Backups: agora, verificar e trocar a pasta.
        QMetaObject::invokeMethod(find("backupNow"), "clicked");
        QTRY_VERIFY(m_daemon->called("backups.run"));
        m_daemon->results["backups.verify"] = QJsonArray{QJsonObject{{"ok", true}, {"items", 12}, {"account_id", "a1"}}};
        QMetaObject::invokeMethod(find("verifyBackup"), "clicked");
        QTRY_VERIFY(find("dataPage")->property("message").toString().contains("12"));
        QVERIFY(!find("dataPage")->property("messageIsError").toBool());
        m_picker->folder = "/mnt/backup/omapasswd";
        m_daemon->results["settings.set"] = QJsonObject{{"backups", true}, {"backup_dir", "/mnt/backup/omapasswd"}};
        QMetaObject::invokeMethod(find("backupFolder"), "clicked");
        QCOMPARE(lastParams("settings.set").toObject().value("backup_dir").toString(), QString("/mnt/backup/omapasswd"));

        // Restaurar um backup automático: senha mestra e Secret Key.
        m_picker->path = "/mnt/backup/omapasswd/omapasswd-2026-11-01T090000.000Z.opwbackup";
        m_daemon->results["backup.inspect"] = QJsonObject{{"kind", "kit"}, {"account_id", "a1"}};
        QMetaObject::invokeMethod(find("restoreButton"), "clicked");
        QObject *restore = find<QObject>("restoreDialog");
        QTRY_VERIFY(restore->property("opened").toBool());
        QVERIFY(find("restoreMaster")->isVisible());
        QVERIFY(!find("restorePassword")->isVisible());
        QVERIFY(!find("restoreGo")->isEnabled());
        find("restoreMaster")->setProperty("text", "senha mestra");
        find("restoreSecret")->setProperty("text", "OP1-ABCDE-FGHJK-MNPQR-STVWX-YZ012-345");
        QTRY_VERIFY(find("restoreGo")->isEnabled());
        shot("restore-kit");
        m_daemon->results["backup.restore"] = QJsonObject{{"items", 12}, {"attachments", 1}, {"vaults", QJsonArray{}}};
        QMetaObject::invokeMethod(find("restoreGo"), "clicked");
        const QJsonObject r = lastParams("backup.restore").toObject();
        QCOMPARE(r.value("master_password").toString(), QString("senha mestra"));
        QCOMPARE(r.value("secret_key").toString(), QString("OP1-ABCDE-FGHJK-MNPQR-STVWX-YZ012-345"));
        QVERIFY(!r.contains("password"));
        QTRY_VERIFY(!restore->property("opened").toBool());
        shot("restore-done");

        // Senha errada: o erro aparece no próprio diálogo.
        m_daemon->results["backup.inspect"] = QJsonObject{{"kind", "password"}};
        QMetaObject::invokeMethod(find("restoreButton"), "clicked");
        QTRY_VERIFY(restore->property("opened").toBool());
        QVERIFY(find("restorePassword")->isVisible());
        find("restorePassword")->setProperty("text", "errada");
        m_daemon->errors["backup.restore"] = "senha incorreta ou arquivo corrompido";
        QMetaObject::invokeMethod(find("restoreGo"), "clicked");
        QTRY_COMPARE(restore->property("error").toString(), QString("senha incorreta ou arquivo corrompido"));
        QVERIFY(restore->property("opened").toBool());
    }

    void wifiBackupRestoreQrAndDenied() {
        auto wifi = [](FakeDaemon &d) {
            unlocked(d);
            d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}, {"permission", "manage"}}};
            auto net = [](const char *ssid, const char *sec, bool available, const char *reason, bool inVault, bool hidden = false) {
                QJsonObject n{{"ssid", ssid}, {"security", sec}, {"available", available}, {"in_vault", inVault}, {"hidden", hidden}};
                n.insert("unavailable_reason", reason ? QJsonValue(reason) : QJsonValue());
                return n;
            };
            d.results["wifi.status"] = QJsonObject{
                {"backend", "networkmanager"},
                {"system", QJsonArray{net("Café da Esquina ☕📶", "wpa_psk", true, nullptr, true, true), net("Casa", "sae", true, nullptr, false),
                                      net("Escritório", "wpa_psk", false, "agent", false),
                                      net("Empresa", "unsupported", false, "unsupported", false)}},
                {"vault", QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "w1"}, {"ssid", "Café da Esquina ☕📶"}, {"security", "wpa_psk"}, {"on_system", true}},
                                     QJsonObject{{"vault_id", "v1"}, {"id", "w2"}, {"ssid", "Praia"}, {"security", "wpa_psk"}, {"on_system", false}}}}};
        };
        open(wifi);
        QMetaObject::invokeMethod(find("navWifi"), "clicked");
        QTRY_VERIFY(find("wifiPage"));
        QTRY_VERIFY(find("wifiReason_2"));
        QVERIFY(find("wifiReason_2")->isVisible());
        QVERIFY(!find("wifiSystem_2")->isEnabled());
        QVERIFY(!find("wifiBackup")->isEnabled());
        shot("wifi");

        // Backup das redes disponíveis: as indisponíveis ficam de fora.
        m_daemon->results["wifi.backup"] = QJsonObject{{"created", QJsonArray{"Casa"}}, {"updated", QJsonArray{"Café da Esquina ☕📶"}},
                                                       {"unchanged", QJsonArray{}}, {"unavailable", QJsonArray{}}};
        QMetaObject::invokeMethod(find("wifiSelectAllSystem"), "clicked");
        QTRY_VERIFY(find("wifiBackup")->isEnabled());
        QMetaObject::invokeMethod(find("wifiBackup"), "clicked");
        QStringList ssids;
        for (const auto &v : lastParams("wifi.backup").toObject().value("ssids").toArray())
            ssids << v.toString();
        ssids.sort();
        QCOMPARE(ssids, (QStringList{"Café da Esquina ☕📶", "Casa"}));
        QTRY_VERIFY(find("wifiMessage")->isVisible());
        shot("wifi-backup-done");

        // Restaurar com uma rede que já existe: pergunta antes de substituir.
        m_daemon->results["wifi.restore"] = QJsonObject{{"written", QJsonArray{"Praia"}}, {"unchanged", QJsonArray{}},
                                                        {"conflicts", QJsonArray{"Café da Esquina ☕📶"}}, {"rejected", QJsonArray{}}};
        find("wifiVault_0")->setProperty("checked", true);
        QMetaObject::invokeMethod(find("wifiVault_0"), "toggled");
        find("wifiVault_1")->setProperty("checked", true);
        QMetaObject::invokeMethod(find("wifiVault_1"), "toggled");
        QTRY_VERIFY(find("wifiRestore")->isEnabled());
        QMetaObject::invokeMethod(find("wifiRestore"), "clicked");
        QCOMPARE(lastParams("wifi.restore").toObject().value("items").toArray().size(), 2);
        QObject *replace = find<QObject>("wifiReplaceDialog");
        QTRY_VERIFY(replace->property("opened").toBool());
        shot("wifi-replace");
        QMetaObject::invokeMethod(find("wifiReplaceConfirm"), "clicked");
        const QJsonObject again = lastParams("wifi.restore").toObject();
        QCOMPARE(again.value("replace").toArray(), (QJsonArray{"Café da Esquina ☕📶"}));
        QCOMPARE(again.value("items").toArray(), (QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "w1"}}}));
        QTRY_VERIFY(!replace->property("opened").toBool());

        // Autorização negada.
        m_daemon->errors["wifi.backup"] = "a autorização do sistema foi negada";
        m_daemon->errorCodes["wifi.backup"] = -32004;
        QMetaObject::invokeMethod(find("wifiSelectAllSystem"), "clicked");
        QTRY_VERIFY(find("wifiBackup")->isEnabled());
        QMetaObject::invokeMethod(find("wifiBackup"), "clicked");
        QTRY_VERIFY(find("wifiPage")->property("messageIsError").toBool());
        QVERIFY(find("wifiPage")->property("message").toString().contains(m_translator->language() == "pt-BR" ? "negada" : "denied"));
        shot("wifi-denied");

        // QR code de uma rede do cofre.
        m_daemon->results["wifi.qr"] = QJsonObject{
            {"ssid", "Café da Esquina ☕📶"},
            {"svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 21 21\"><rect width=\"21\" height=\"21\" fill=\"#fff\"/>"
                    "<rect width=\"7\" height=\"7\"/><rect x=\"14\" width=\"7\" height=\"7\"/><rect y=\"14\" width=\"7\" height=\"7\"/></svg>"}};
        QMetaObject::invokeMethod(find("wifiQr_0"), "clicked");
        QObject *qr = find<QObject>("wifiPageQr");
        QTRY_VERIFY(qr->property("opened").toBool());
        QCOMPARE(lastParams("wifi.qr").toObject(), (QJsonObject{{"vault_id", "v1"}, {"id", "w1"}}));
        QQuickItem *image = qr->findChild<QQuickItem *>("wifiQrImage");
        QVERIFY(image);
        QTRY_COMPARE(image->property("status").toInt(), 1);  // Image.Ready
        shot("wifi-qr");

        // Sem NetworkManager nem iwd.
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["wifi.status"] = QJsonObject{{"backend", QJsonValue()}, {"system", QJsonArray{}}, {"vault", QJsonArray{}}};
        });
        QMetaObject::invokeMethod(find("navWifi"), "clicked");
        QTRY_VERIFY(find("wifiNoBackend") && find("wifiNoBackend")->isVisible());
        QVERIFY(!find("wifiBackup")->isVisible());
        shot("wifi-no-manager");
    }

    void stolenDeviceLeadsToTheCompromisedFlow() {
        open([](FakeDaemon &d) {
            unlocked(d);
            d.results["settings"] = QJsonObject{{"auto_lock_minutes", 10}, {"clipboard_clear_secs", 90}};
            d.results["devices"] = QJsonArray{
                QJsonObject{{"device_id", "d1"}, {"name", "desktop"}, {"current", true}, {"last_seen_at", qint64(1730000000000)}},
                QJsonObject{{"device_id", "d2"}, {"name", "notebook"}, {"current", false}, {"last_seen_at", qint64(1729000000000)}}};
            d.results["device.revoke"] = QJsonObject{{"offer_compromised_flow", true}};
            d.results["account.compromised"] = QJsonObject{
                {"kit", QJsonObject{{"email", "maria@exemplo.com"}, {"server_url", "https://senhas.exemplo.com"},
                                    {"secret_key", "OP1-N7W2Q-4HD8K-P3R6T-Z1M5C-B9X0V-L4F2J"},
                                    {"server_fingerprint", "SHA256:q7Lm3Vx2b9…"}, {"fresh", true}, {"compromised", true}}},
                {"waiting_for_manager", QJsonArray{"Trabalho"}},
                {"failed", QJsonArray{}}};
            d.results["qr.encode"] = QJsonObject{{"svg", "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'><rect width='1' height='1'/></svg>"}};
        });
        key(Qt::Key_Comma, Qt::ControlModifier);
        QTest::qWait(100);
        m_backend->revokeDevice("d2", true);
        QTRY_VERIFY(find<QObject>("stolenDialog")->property("opened").toBool());
        shot("stolen-device");
        QMetaObject::invokeMethod(find("startCompromised"), "clicked");
        QTRY_VERIFY(find<QObject>("compromisedDialog")->property("opened").toBool());

        // Senha nova curta ou diferente da repetição: o botão não habilita.
        auto *change = find("compromisedChange");
        find("compromisedCurrent")->forceActiveFocus();
        type("senha atual");
        find("compromisedNew")->forceActiveFocus();
        type("curta");
        QVERIFY(!change->isEnabled());
        find("compromisedNew")->setProperty("text", "uma senha nova e longa");
        find("compromisedRepeat")->forceActiveFocus();
        type("uma senha nova e longa");
        QTRY_VERIFY(change->isEnabled());
        shot("compromised-form");

        // Senha atual errada: o erro aparece na própria caixa.
        m_daemon->errors["account.compromised"] = "senha mestra ou Secret Key incorretas";
        QMetaObject::invokeMethod(change, "clicked");
        QTRY_COMPARE(find<QObject>("compromisedDialog")->property("failure").toString(),
                     QString("senha mestra ou Secret Key incorretas"));
        m_daemon->errors.remove("account.compromised");
        QMetaObject::invokeMethod(change, "clicked");
        QTRY_VERIFY(m_backend->kit().value("compromised").toBool());
        QCOMPARE(lastParams("account.compromised").toObject().value("new_password").toString(),
                 QString("uma senha nova e longa"));
        QTRY_VERIFY(!find<QObject>("compromisedDialog")->property("opened").toBool());
        QTRY_VERIFY(find("compromisedNotes") && find("compromisedNotes")->isVisible());
        shot("compromised-kit");
    }
};

QTEST_MAIN(GuiTests)
#include "gui_tests.moc"
