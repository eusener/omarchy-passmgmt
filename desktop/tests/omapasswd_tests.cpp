#include <QSystemTrayIcon>
#include <QDir>
#include <QFile>
#include <QImage>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

#include <QJsonArray>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>

#include "backend.h"
#include "daemonclient.h"
#include "filepicker.h"
#include "kitwriter.h"
#include "theme.h"
#include "translator.h"
#include "fakedaemon.h"
#include "singleinstance.h"
#include "surface.h"
#include "tray.h"

#include <QAction>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QMenu>
#include <QElapsedTimer>
#include <QThread>

namespace {

class FakeLauncher : public QuickLauncher {
public:
    int started = 0;
    void startQuick() override { ++started; }
};

// Each test gets bus names of its own, so a running omapasswd (or another
// test) never answers for it.
QString testName(const char *what) {
    static int n = 0;
    return QStringLiteral("dev.omapasswd.Test%1.p%2n%3").arg(QString::fromLatin1(what)).arg(QCoreApplication::applicationPid()).arg(++n);
}

QAction *trayAction(Tray &tray, const char *name) { return tray.menu()->findChild<QAction *>(QString::fromLatin1(name)); }

} // namespace


// Answers every save dialog with a fixed path.
class FakePicker : public FilePicker {
public:
    QString path;
    void saveFile(const QString &, const QString &, const QString &, const QString &, Callback cb) override { cb(path); }
    void openFile(const QString &, const QString &, const QStringList &, Callback cb) override { cb(path); }
};

static const char *QR_SVG =
    "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 2 2'><rect width='1' height='1'/></svg>";

static void unlockedFake(FakeDaemon &d) {
    d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
    d.results["vaults"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"name", "Pessoal"}}};
    d.results["list"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "i1"}, {"title", "GitHub"}, {"kind", "login"}}};
    d.results["get"] = QJsonObject{{"vault_id", "v1"}, {"item", QJsonObject{{"id", "i1"}, {"title", "GitHub"}, {"data", QJsonObject{{"type", "login"}, {"password", "••••••"}}}}}};
}

static bool writeFile(const QString &path, const QByteArray &data) {
    QFile file(path);
    return file.open(QIODevice::WriteOnly | QIODevice::Truncate) && file.write(data) == data.size();
}

static bool writeColors(const QString &dir, const QByteArray &colors) {
    return QDir(dir).mkpath("theme") && writeFile(dir + "/theme/colors.toml", colors);
}

class OmapasswdTests : public QObject {
    Q_OBJECT

private slots:
    void destroyingAConnectedClientIsSafe() {
        // The socket used to emit disconnected from its own destructor, into a
        // lambda that touched members already destroyed.
        QTemporaryDir dir;
        QLocalServer server;
        QVERIFY(server.listen(dir.filePath("d.sock")));
        auto *client = new SocketDaemonClient(server.fullServerName());
        QVERIFY(server.waitForNewConnection(2000));
        QLocalSocket *peer = server.nextPendingConnection();
        QTRY_VERIFY(peer->canReadLine() || peer->waitForReadyRead(100));
        bool called = false;
        client->call("status", {}, [&called](const QJsonValue &, const QString &, int) { called = true; });
        delete client;
        QVERIFY(!called);
        QTRY_COMPARE(peer->state(), QLocalSocket::UnconnectedState);
    }

    void backendLoadsTheVaultWhenUnlocked() {
        FakeDaemon d;
        unlockedFake(d);
        Backend b(&d);
        QVERIFY(!b.locked());
        QCOMPARE(b.vaults().size(), 1);
        QCOMPARE(b.items().size(), 1);
        QCOMPARE(b.items().first().toMap().value("title").toString(), QString("GitHub"));
    }

    void lockingDropsEverythingDecrypted() {
        FakeDaemon d;
        unlockedFake(d);
        Backend b(&d);
        b.selectItem("v1", "i1");
        QVERIFY(!b.selected().isEmpty());
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
        d.notify("locked", QJsonObject{{"reason", "inatividade"}});
        QVERIFY(b.locked());
        QVERIFY(b.items().isEmpty());
        QVERIFY(b.vaults().isEmpty());
        QVERIFY(b.selected().isEmpty());
    }

    void promptsAreShownAndAnswered() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["prompt.get"] = QJsonObject{{"id", "p1"}, {"kind", "cli.approve"}, {"details", QJsonObject{{"terminal", "kitty"}}}};
        Backend b(&d, nullptr, "p1");
        QCOMPARE(b.prompt().value("kind").toString(), QString("cli.approve"));
        b.answerPrompt(true);
        QVERIFY(b.prompt().isEmpty());
        const auto last = d.calls.last();
        QCOMPARE(last.first, QString("prompt.answer"));
        QCOMPARE(last.second.toObject().value("answer").toObject().value("approved").toBool(), true);
    }

    void unlockErrorsAreShown() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
        d.errors["unlock"] = "e-mail, senha ou Secret Key incorretos";
        Backend b(&d);
        b.unlock("errada");
        QCOMPARE(b.error(), QString("e-mail, senha ou Secret Key incorretos"));
        QVERIFY(!b.busy());
    }

    void searchUsesTheDaemonAndFiltersByVault() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["search"] = QJsonArray{QJsonObject{{"vault_id", "v1"}, {"id", "i1"}, {"title", "GitHub"}},
                                         QJsonObject{{"vault_id", "v2"}, {"id", "i2"}, {"title", "GitLab"}}};
        Backend b(&d);
        b.selectVault("v1");
        b.setQuery("git");
        QVERIFY(d.called("search"));
        QCOMPARE(b.items().size(), 1);
    }

    // Filtros da barra lateral: favoritos e um por tipo, com contagens do cofre.
    static QJsonObject summary(const char *id, const char *title, const char *kind, bool favorite, const char *vault = "v1") {
        return {{"vault_id", vault}, {"id", id}, {"title", title}, {"kind", kind}, {"favorite", favorite}};
    }

    static QStringList titles(const QVariantList &items) {
        QStringList out;
        for (const auto &i : items)
            out << i.toMap().value("title").toString();
        return out;
    }

    void sidebarFiltersByFavoriteAndKind() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["list"] = QJsonArray{summary("i1", "GitHub", "login", true), summary("i2", "Banco", "login", false),
                                       summary("i3", "Nubank", "card", true), summary("i4", "Casa", "wifi_network", false)};
        Backend b(&d);
        QCOMPARE(b.filter(), QString("all"));
        QCOMPARE(b.items().size(), 4);
        QCOMPARE(b.counts().value("all").toInt(), 4);
        QCOMPARE(b.counts().value("favorites").toInt(), 2);
        QCOMPARE(b.counts().value("login").toInt(), 2);
        QCOMPARE(b.counts().value("card").toInt(), 1);
        QCOMPARE(b.counts().value("ssh_key").toInt(), 0);

        b.setFilter("card");
        QCOMPARE(titles(b.items()), QStringList{"Nubank"});
        b.setFilter("favorites");
        QCOMPARE(titles(b.items()), (QStringList{"GitHub", "Nubank"}));
        // A categoria vazia continua valendo: lista vazia, contagem 0.
        b.setFilter("ssh_key");
        QVERIFY(b.items().isEmpty());
        b.setFilter("");
        QCOMPARE(b.filter(), QString("all"));
        QCOMPARE(b.items().size(), 4);
    }

    void sidebarFilterAppliesToTheSearch() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["list"] = QJsonArray{summary("i1", "Banco Inter", "login", false), summary("i2", "Cartão do banco", "card", false)};
        d.results["search"] = d.results["list"];
        Backend b(&d);
        b.setFilter("login");
        b.setQuery("banco");
        QVERIFY(d.called("search"));
        QCOMPARE(titles(b.items()), QStringList{"Banco Inter"});
        // As contagens são do cofre, não da busca.
        QCOMPARE(b.counts().value("card").toInt(), 1);
    }

    void countsFollowTheSelectedVault() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["list"] = QJsonArray{summary("i1", "GitHub", "login", false), summary("i2", "Nubank", "card", false)};
        Backend b(&d);
        QCOMPARE(b.counts().value("all").toInt(), 2);
        d.results["list"] = QJsonArray{summary("i3", "Netflix", "login", false, "v2")};
        b.selectVault("v2");
        QCOMPARE(d.calls.last().second.toObject().value("vault").toString(), QString("v2"));
        QCOMPARE(b.counts().value("all").toInt(), 1);
        QCOMPARE(b.counts().value("card").toInt(), 0);
        QCOMPARE(titles(b.items()), QStringList{"Netflix"});
    }

    void strengthIsAskedOnceAfterTyping() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["strength"] = QJsonObject{{"score", 4}, {"length", 20}};
        Backend b(&d);
        QSignalSpy spy(&b, &Backend::draftStrengthChanged);
        b.strengthFor("q", {"GitHub"});
        b.strengthFor("q8", {"GitHub"});
        b.strengthFor("q8#Vt2!pLz@4mW9xRk2e", {"GitHub"});
        QVERIFY(!d.called("strength"));
        QTRY_COMPARE(b.draftStrength().value("score").toInt(), 4);
        int calls = 0;
        for (const auto &c : d.calls)
            calls += c.first == "strength";
        QCOMPARE(calls, 1);
        const auto params = d.calls.last().second.toObject();
        QCOMPARE(params.value("password").toString(), QString("q8#Vt2!pLz@4mW9xRk2e"));
        QCOMPARE(params.value("context").toArray().first().toString(), QString("GitHub"));
        // Apagar a senha some com o medidor, sem perguntar ao daemon.
        b.strengthFor("");
        QVERIFY(b.draftStrength().isEmpty());
        QTest::qWait(200);
        QCOMPARE(d.calls.last().first, QString("strength"));
        QVERIFY(spy.count() >= 2);
    }

    void watchtowerProblemOfAnItem() {
        FakeDaemon d;
        unlockedFake(d);
        auto ref = [](const char *id) { return QJsonObject{{"vault_id", "v1"}, {"id", id}}; };
        QJsonObject breached = ref("leak");
        breached["count"] = 12;
        QJsonObject weak = ref("weak");
        weak["strength"] = 1;
        d.results["watchtower"] = QJsonObject{
            {"breached", QJsonArray{breached}},
            {"reused", QJsonArray{QJsonObject{{"total", 3}, {"items", QJsonArray{ref("r1"), ref("r2"), ref("r3")}}}}},
            {"weak", QJsonArray{weak, ref("leak")}},
            {"no_2fa", QJsonArray{ref("plain"), ref("r1")}},
            {"ignored", QJsonArray{ref("test")}}};
        Backend b(&d);
        QVERIFY(b.watchtowerFor("v1", "leak").isEmpty()); // ainda não carregou
        b.loadWatchtower();
        QCOMPARE(b.watchtowerFor("v1", "leak").value("kind").toString(), QString("breached"));
        QCOMPARE(b.watchtowerFor("v1", "leak").value("count").toInt(), 12);
        QCOMPARE(b.watchtowerFor("v1", "r2").value("kind").toString(), QString("reused"));
        QCOMPARE(b.watchtowerFor("v1", "r2").value("others").toInt(), 2);
        QCOMPARE(b.watchtowerFor("v1", "r1").value("kind").toString(), QString("reused"));
        QCOMPARE(b.watchtowerFor("v1", "weak").value("kind").toString(), QString("weak"));
        QCOMPARE(b.watchtowerFor("v1", "plain").value("kind").toString(), QString("no_2fa"));
        QCOMPARE(b.watchtowerFor("v1", "test").value("kind").toString(), QString("ignored"));
        QCOMPARE(b.watchtowerFor("v1", "fine").value("kind").toString(), QString("none"));
        QCOMPARE(b.watchtowerFor("v2", "leak").value("kind").toString(), QString("none"));
    }

    void lockingClearsTheCounts() {
        FakeDaemon d;
        unlockedFake(d);
        Backend b(&d);
        QVERIFY(!b.counts().isEmpty());
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
        d.notify("locked", QJsonObject{{"reason", "inatividade"}});
        QVERIFY(b.counts().isEmpty());
    }

    void themeFallsBack()
    {
        QTemporaryDir dir;
        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QString("#a4a7ff"));
        QCOMPARE(theme.accentForeground(), QString("black"));
        QCOMPARE(theme.palette(), Theme::defaultPalette());
        QVERIFY(theme.dark());
        QVERIFY(!theme.blur());
        QCOMPARE(theme.wallpaperLuminance(), -1.0);
    }

    void themeReadsTheWholePalette()
    {
        QTemporaryDir dir;
        QVERIFY(writeColors(dir.path(), "mode = \"dark\"\n\naccent    = \"#7AA2F7\"\nbackground = \"#1f2335\"\n"
                                        "dark_background = \"#1a1b26\"\nbright_red = \"#f7768e\"\n"
                                        "# legacy\ncolor0 = \"#000000\"\n"));
        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QString("#7aa2f7"));
        QCOMPARE(theme.palette().value("background").toString(), QString("#1f2335"));
        QCOMPARE(theme.palette().value("dark_background").toString(), QString("#1a1b26"));
        QCOMPARE(theme.palette().value("bright_red").toString(), QString("#f7768e"));
        QVERIFY(!theme.palette().contains("color0"));
        QVERIFY(theme.dark());
    }

    void themeReadsLightMode()
    {
        QTemporaryDir dir;
        QVERIFY(writeColors(dir.path(), "mode = \"light\"\naccent = \"#3d4fd1\"\nbackground = \"#ffffff\"\n"));
        Theme theme(dir.path());
        QVERIFY(!theme.dark());

        // Without a mode line, the background decides.
        QTemporaryDir other;
        QVERIFY(writeColors(other.path(), "background = \"#f5f5f7\"\n"));
        QVERIFY(!Theme(other.path()).dark());
    }

    void themeFillsMissingColorsFromTheDefault()
    {
        QTemporaryDir dir;
        QVERIFY(writeColors(dir.path(), "accent = \"#112233\"\n"));
        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QString("#112233"));
        QCOMPARE(theme.palette().value("bright_foreground"), Theme::defaultPalette().value("bright_foreground"));
        QCOMPARE(theme.palette().size(), Theme::defaultPalette().size());
    }

    void themeFollowsTheFileLive()
    {
        QTemporaryDir dir;
        QVERIFY(writeColors(dir.path(), "accent = \"#112233\"\nbackground = \"#101010\"\n"));
        Theme theme(dir.path());
        QSignalSpy spy(&theme, &Theme::changed);
        QVERIFY(writeColors(dir.path(), "accent = \"#445566\"\nbackground = \"#202020\"\n"));
        QTRY_COMPARE(theme.accent(), QString("#445566"));
        QCOMPARE(theme.palette().value("background").toString(), QString("#202020"));
        QVERIFY(spy.count() >= 1);
    }

    void themeFollowsHyprlandBlur()
    {
        QTemporaryDir dir;
        const QString response = dir.filePath("response.json"), command = dir.filePath("hyprctl");
        QVERIFY(writeFile(command, "#!/bin/sh\ncat '" + response.toUtf8() + "'\n"));
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        QVERIFY(writeFile(response, "{\"option\": \"decoration:rounding\", \"int\": 14, \"set\": true }\n\n\n"
                                    "{\"option\": \"decoration:blur:enabled\", \"bool\": true, \"set\": true }\n"));
        Theme theme(dir.path(), nullptr, command);
        QVERIFY(theme.hyprland());
        QTRY_VERIFY(theme.blur());
        QCOMPARE(theme.radius(), 14);

        QSignalSpy spy(&theme, &Theme::changed);
        QVERIFY(writeFile(response, "{\"option\": \"decoration:rounding\", \"int\": 14, \"set\": true }\n\n\n"
                                    "{\"option\": \"decoration:blur:enabled\", \"bool\": false, \"set\": true }\n"));
        QTRY_VERIFY(!theme.blur());
        QVERIFY(spy.count() >= 1);

        // Outside Hyprland there is no blur.
        QTemporaryDir other;
        Theme plain(other.path());
        QVERIFY(!plain.hyprland());
        QVERIFY(!plain.blur());
    }

    void wallpaperLuminanceUsesTheBrightestPart()
    {
        QTemporaryDir dir;
        auto save = [&](const QString &name, const QImage &image) {
            const QString path = dir.filePath(name);
            return image.save(path) ? path : QString();
        };
        QImage white(320, 180, QImage::Format_RGB32), black(320, 180, QImage::Format_RGB32), half(320, 180, QImage::Format_RGB32);
        white.fill(Qt::white);
        black.fill(Qt::black);
        half.fill(Qt::black);
        for (int y = 0; y < 180; ++y)
            for (int x = 160; x < 320; ++x)
                half.setPixel(x, y, qRgb(255, 255, 255));
        QCOMPARE(Theme::luminanceOf(save("white.png", white)), 1.0);
        QCOMPARE(Theme::luminanceOf(save("black.png", black)), 0.0);
        QVERIFY(Theme::luminanceOf(save("half.png", half)) > 0.95);
        QCOMPARE(Theme::luminanceOf(dir.filePath("missing.png")), -1.0);

        // The theme follows the "background" link of the current state.
        QVERIFY(QFile::link(dir.filePath("white.png"), dir.filePath("background")));
        Theme theme(dir.path());
        QCOMPARE(theme.wallpaperLuminance(), 1.0);
        QFile::remove(dir.filePath("background"));
        QVERIFY(QFile::link(dir.filePath("black.png"), dir.filePath("background")));
        QTRY_COMPARE(theme.wallpaperLuminance(), 0.0);
    }

    void themeReadsAccent()
    {
        QTemporaryDir dir;
        QDir(dir.path()).mkpath("theme");
        QFile colors(dir.path() + "/theme/colors.toml");
        QVERIFY(colors.open(QIODevice::WriteOnly));
        colors.write("accent = \"#112233\"\n");
        colors.close();

        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QString("#112233"));
        QCOMPARE(theme.accentForeground(), QString("white"));
    }

    void themeFollowsHyprlandRounding()
    {
        QTemporaryDir dir;
        const QString response = dir.filePath("response.json"), command = dir.filePath("hyprctl");
        auto write = [](const QString &path, const QByteArray &data) {
            QFile file(path);
            return file.open(QIODevice::WriteOnly) && file.write(data) == data.size();
        };
        QVERIFY(write(command, "#!/bin/sh\ncat '" + response.toUtf8() + "'\n"));
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        QVERIFY(write(response, "{\"int\":0}"));

        Theme theme(dir.path(), nullptr, command);
        QCOMPARE(theme.radius(), 0);
        QVERIFY(write(response, "{\"int\":6}"));
        QTRY_COMPARE(theme.radius(), 6);
    }

    void translatorFallsBackToEnglish()
    {
        QTemporaryDir dir;
        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.language(), QString("en"));
        QVERIFY(translator.translate("Main", "Save").isNull());
    }

    void translatorFollowsTheLanguageFile()
    {
        QTemporaryDir dir;
        write(dir.path() + "/language", "pt-BR\n");
        write(dir.path() + "/pt.json", R"({"Save": "Guardar", "Open": "Abrir"})");
        write(dir.path() + "/pt-BR.json", R"({"Save": "Salvar"})");

        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.language(), QString("pt-BR"));
        QCOMPARE(translator.translate("Main", "Save"), QString("Salvar"));
        QCOMPARE(translator.translate("Main", "Open"), QString("Abrir"));
        QVERIFY(translator.translate("Main", "Quit").isNull());
    }

    void translatorPicksPluralForms()
    {
        QTemporaryDir dir;
        write(dir.path() + "/language", "ru\n");
        write(dir.path() + "/en.json", R"({"%n clips": {"one": "%n clip", "other": "%n clips"}})");
        write(dir.path() + "/ru.json", R"({"%n clips": {"one": "%n клип", "few": "%n клипа", "many": "%n клипов", "other": "%n клипа"}})");

        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 21), QString("%n клип"));
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 22), QString("%n клипа"));
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 25), QString("%n клипов"));
        QCOMPARE(Translator::pluralCategory("ar", 11), QString("many"));
        QCOMPARE(Translator::pluralCategory("ja", 1), QString("other"));
    }

    void registerAsksForTheFingerprintThenShowsTheKit() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 0}};
        Backend b(&d);
        QSignalSpy fp(&b, &Backend::needsFingerprint);
        d.results["account.register"] = QJsonObject{{"needs_confirmation", true}, {"fingerprint", "SHA256:abc"}};
        b.registerAccount("https://s", "CONVITE", "eu@exemplo.com", "senha", "");
        QCOMPARE(fp.count(), 1);
        QCOMPARE(fp.first().first().toString(), QString("SHA256:abc"));
        QVERIFY(b.kit().isEmpty());

        const QJsonObject kit{{"account_id", "a1"}, {"email", "eu@exemplo.com"}, {"server_url", "https://s"},
                              {"secret_key", "OP1-AAAAA"}, {"server_fingerprint", "SHA256:abc"}};
        d.results["account.register"] = QJsonObject{{"account_id", "a1"}, {"kit", kit}};
        d.results["status"] = QJsonObject{{"locked", false}, {"accounts", 1}};
        d.results["qr.encode"] = QJsonObject{{"svg", QR_SVG}};
        b.registerAccount("https://s", "CONVITE", "eu@exemplo.com", "senha", "SHA256:abc");
        QCOMPARE(b.kit().value("secret_key").toString(), QString("OP1-AAAAA"));
        QVERIFY(b.kit().contains("qr_svg"));
        // The QR printed on the Kit carries the sign-in details, never the password.
        QString qr;
        for (const auto &c : d.calls)
            if (c.first == "qr.encode")
                qr = c.second.toObject().value("text").toString();
        QCOMPARE(qr, QString("omapasswd-kit:1:https://s|eu@exemplo.com|OP1-AAAAA"));
        QCOMPARE(b.parseKitQr(qr).value("secret_key").toString(), QString("OP1-AAAAA"));
        QVERIFY(b.parseKitQr("outra coisa").isEmpty());
    }

    void kitPdfIsWrittenAtomicallyWhereThePickerSays() {
        QTemporaryDir dir;
        FakeDaemon d;
        unlockedFake(d);
        d.results["account.kit"] = QJsonObject{{"email", "eu@exemplo.com"}, {"server_url", "https://s"},
                                               {"secret_key", "OP1-AAAAA"}, {"server_fingerprint", "SHA256:abc"}};
        d.results["qr.encode"] = QJsonObject{{"svg", QR_SVG}};
        Backend b(&d);
        FakePicker picker;
        picker.path = dir.filePath("kit.pdf");
        b.setFilePicker(&picker);
        QSignalSpy saved(&b, &Backend::kitSaved);
        b.loadKit("senha");
        QVERIFY(d.called("qr.encode"));
        b.saveKitPdf();
        QCOMPARE(saved.count(), 1);
        QFile pdf(picker.path);
        QVERIFY(pdf.open(QIODevice::ReadOnly));
        QVERIFY(pdf.read(5) == "%PDF-");
        QVERIFY(pdf.size() > 2000);
        QVERIFY(!QFile::exists(picker.path + ".tmp"));
        // Cancelled dialog: nothing written, nothing reported.
        picker.path.clear();
        b.saveKitPdf();
        QCOMPARE(saved.count(), 1);
    }

    void pairingShowsTheQrAndFollowsTheDaemon() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["pair.start"] = QJsonObject{{"qr", "omapasswd-pair:1:x"}, {"pairing_id", "p9"}, {"expires_in", 300}};
        d.results["qr.encode"] = QJsonObject{{"svg", QR_SVG}};
        Backend b(&d);
        b.startPairing();
        QCOMPARE(b.pairing().value("state").toString(), QString("waiting"));
        QVERIFY(b.pairing().contains("qr_svg"));
        d.notify("paired", QJsonObject{{"pairing_id", "other"}});
        QCOMPARE(b.pairing().value("state").toString(), QString("waiting"));
        d.notify("paired", QJsonObject{{"pairing_id", "p9"}});
        QCOMPARE(b.pairing().value("state").toString(), QString("paired"));
    }

    void stolenDeviceRevocationOffersTheCompromisedFlow() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["device.revoke"] = QJsonObject{{"revoked", "d2"}, {"offer_compromised_flow", true}};
        Backend b(&d);
        QSignalSpy revoked(&b, &Backend::deviceRevoked);
        b.revokeDevice("d2", true);
        QCOMPARE(revoked.count(), 1);
        QCOMPARE(revoked.first().first().toBool(), true);
        QVERIFY(d.called("devices"));
    }

    void statusReportsWhatIsMissing() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"missing_tools", QJsonArray{"wl-copy"}},
                                          {"wayland", false}, {"extension_connected", false}};
        Backend b(&d);
        QCOMPARE(b.missingTools(), QStringList{"wl-copy"});
        QVERIFY(!b.wayland());
        QVERIFY(!b.extensionConnected());
    }

    void totpQrFromAnImageGoesThroughThePicker() {
        FakeDaemon d;
        unlockedFake(d);
        d.results["totp.scan"] = QJsonObject{{"text", "otpauth://totp/Exemplo:ana?secret=JBSWY3DPEHPK3PXP"},
                                             {"issuer", "Exemplo"}, {"account", "ana"}};
        Backend b(&d);
        FakePicker picker;
        picker.path = "/tmp/qr.png";
        b.setFilePicker(&picker);
        QSignalSpy scanned(&b, &Backend::totpScanned);
        b.scanTotp("file");
        QCOMPARE(scanned.count(), 1);
        QCOMPARE(scanned.first().at(1).toString(), QString("Exemplo"));
        QCOMPARE(d.calls.last().second.toObject().value("path").toString(), QString("/tmp/qr.png"));
        // Cancelar o seletor não lê nada.
        picker.path.clear();
        d.calls.clear();
        b.scanTotp("file");
        QVERIFY(!d.called("totp.scan"));
        // Um QR que não é de 2FA vira erro visível.
        d.errors["totp.scan"] = "este QR code não é de um código 2FA";
        b.scanTotp("screen");
        QCOMPARE(b.error(), QString("este QR code não é de um código 2FA"));
        QCOMPARE(scanned.count(), 1);
    }

    void clockSkewComesFromTheStatus() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"clock_skew", -95}};
        Backend b(&d);
        QCOMPARE(b.clockSkew(), -95);
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}, {"clock_skew", QJsonValue()}};
        b.refreshStatus();
        QCOMPARE(b.clockSkew(), 0);
    }

    void signInAsksForTheSecurityKeyWhenTheAccountRequiresIt() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 0}};
        d.errors["account.add"] = "esta conta exige a chave de segurança";
        d.errorCodes["account.add"] = -32010;
        Backend b(&d);
        QSignalSpy added(&b, &Backend::accountAdded);
        b.addAccount("https://s", "eu@exemplo.com", "senha", "OP1-X", "SHA256:x");
        QVERIFY(b.secondFactorNeeded());
        QVERIFY(b.error().isEmpty());
        QVERIFY(!d.calls.last().second.toObject().contains("security_key_pin"));
        d.errors.clear();
        d.results["account.add"] = QJsonObject{{"account_id", "a1"}};
        b.addAccount("https://s", "eu@exemplo.com", "senha", "OP1-X", "SHA256:x", "1234");
        QCOMPARE(added.count(), 1);
        QVERIFY(!b.secondFactorNeeded());
        bool sent = false;
        for (const auto &c : d.calls)
            sent |= c.first == "account.add" && c.second.toObject().value("security_key_pin").toString() == "1234";
        QVERIFY(sent);
    }

    void securityKeyStatusUnlockAndRemoval() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1},
                                          {"security_key", QJsonObject{{"enrolled", true}, {"password_required", false}}}};
        Backend b(&d);
        QCOMPARE(b.securityKey().value("enrolled").toBool(), true);
        b.unlockWithSecurityKey("1234");
        QVERIFY(d.called("unlock.fido2"));
        unlockedFake(d);
        d.results["security_keys"] = QJsonObject{{"keys", QJsonArray{QJsonObject{{"method_id", "fido2:aa"}, {"name", "A"}}}}};
        d.results["security_keys.remove"] = QJsonObject{};
        QSignalSpy removed(&b, &Backend::securityKeyRemoved);
        b.removeSecurityKey("fido2:aa", "senha", QVariantList{QVariantMap{{"method_id", "fido2:bb"}, {"pin", "9"}}});
        QCOMPARE(removed.count(), 1);
        QCOMPARE(b.securityKeys().value("keys").toList().size(), 1);
        // Falha no cadastro vai para o diálogo, não para o erro global.
        d.errors["security_keys.add"] = "PIN incorreto";
        QSignalSpy failed(&b, &Backend::securityKeyFailed);
        b.addSecurityKey("B", "0000");
        QCOMPARE(failed.count(), 1);
        QCOMPARE(failed.first().first().toString(), QString("PIN incorreto"));
    }

private:
    static void write(const QString &path, const QByteArray &contents)
    {
        QFile file(path);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write(contents);
    }

private slots:
    // "Destravar" no ícone abre o painel; a janela só vem se ele não puder.
    void trayUnlockShowsThePanel() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 1}};
        d.results["unlock.show"] = QJsonObject{{"shown", true}};
        Backend b(&d);
        FakeLauncher launcher;
        Tray tray(&b, &launcher, QDBusConnection::sessionBus(), testName("Watcher"));
        QSignalSpy show(&tray, &Tray::showWindowRequested);
        QSignalSpy toggle(&tray, &Tray::toggleWindowRequested);
        auto *unlock = trayAction(tray, "trayUnlock");
        unlock->trigger();
        QVERIFY(d.called("unlock.show"));
        QCOMPARE(show.count(), 0);

        // Erro (o painel não abriu, ou um daemon antigo sem o método).
        d.errors["unlock.show"] = "método desconhecido";
        unlock->trigger();
        QCOMPARE(show.count(), 1);
        d.errors.clear();

        // Sem resposta em 3 s; a resposta atrasada não abre outra vez.
        d.held.insert("unlock.show");
        unlock->trigger();
        QTest::qWait(2000);
        QCOMPARE(show.count(), 1);
        QTRY_COMPARE_WITH_TIMEOUT(show.count(), 2, 2000);
        d.errors["unlock.show"] = "tarde demais";
        d.release("unlock.show");
        QCOMPARE(show.count(), 2);
        d.errors.clear();

        // Sem o serviço ou sem conta, nem pergunta.
        d.calls.clear();
        d.connected = false;
        unlock->trigger();
        QCOMPARE(show.count(), 3);
        d.connected = true;
        d.results["status"] = QJsonObject{{"locked", true}, {"accounts", 0}};
        b.refreshStatus();
        unlock->trigger();
        QCOMPARE(show.count(), 4);
        QVERIFY(!d.called("unlock.show"));

        // O clique no ícone continua mostrando ou escondendo a janela.
        QCOMPARE(toggle.count(), 0);
        emit tray.findChild<QSystemTrayIcon *>()->activated(QSystemTrayIcon::Trigger);
        QCOMPARE(toggle.count(), 1);
        QCOMPARE(show.count(), 4);
    }

    void surfaceFollowsWhatTheCompositorAccepts_data() {
        QTest::addColumn<QString>("platform");
        QTest::addColumn<bool>("layerShell");
        QTest::addColumn<bool>("noPanel");
        QTest::addColumn<int>("prompt");
        QTest::addColumn<int>("quick");
        const int panel = int(Surface::Panel), modal = int(Surface::Modal), window = int(Surface::Window);
        QTest::newRow("layer-shell") << "wayland" << true << false << panel << panel;
        QTest::newRow("GNOME, ou consulta com falha") << "wayland" << false << false << modal << window;
        QTest::newRow("X11") << "xcb" << false << false << modal << window;
        QTest::newRow("OMAPASSWD_NO_PANEL") << "wayland" << true << true << modal << window;
    }

    void surfaceFollowsWhatTheCompositorAccepts() {
        QFETCH(QString, platform);
        QFETCH(bool, layerShell);
        QFETCH(bool, noPanel);
        QTEST(int(chooseSurface(platform, layerShell, noPanel, true)), "prompt");
        QTEST(int(chooseSurface(platform, layerShell, noPanel, false)), "quick");
        QVERIFY(!layerShellAvailable()); // offscreen: não há a quem perguntar
    }

    void keyboardCycleLetsGoAfterTheFocusSettles() {
        KeyboardCycle c;
        QSignalSpy changed(&c, &KeyboardCycle::exclusiveChanged);
        QElapsedTimer timer;
        auto released = [&] {
            const bool ok = QTest::qWaitFor([&] { return !c.exclusive(); }, 3000);
            return ok ? timer.elapsed() : -1;
        };
        // Ativada: solta 300 ms depois, mesmo que o aviso se repita.
        c.begin(false);
        QVERIFY(c.exclusive());
        QTest::qWait(100);
        timer.start();
        c.activated();
        QTest::qWait(100);
        c.activated();
        qint64 ms = released();
        QVERIFY2(ms >= 290 && ms < 600, qPrintable(QString::number(ms)));
        QCOMPARE(changed.count(), 2);
        // Nunca ativada: solta em 1 s.
        timer.start();
        c.begin(false);
        ms = released();
        QVERIFY2(ms >= 950 && ms < 1500, qPrintable(QString::number(ms)));
        // Pedida de novo com o foco: o ciclo recomeça.
        timer.start();
        c.begin(true);
        QVERIFY(c.exclusive());
        ms = released();
        QVERIFY2(ms >= 290 && ms < 600, qPrintable(QString::number(ms)));
    }

    void themeFollowsHyprlandAnimations() {
        QTemporaryDir dir;
        const QString response = dir.filePath("response.json"), command = dir.filePath("hyprctl");
        write(command, "#!/bin/sh\ncat '" + response.toUtf8() + "'\n");
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        const QByteArray blur = "{\"option\": \"decoration:blur:enabled\", \"bool\": true}\n\n";
        write(response, blur + "{\"option\": \"animations:enabled\", \"bool\": false}\n");
        Theme theme(dir.path(), nullptr, command);
        QVERIFY(!theme.ready());
        QTRY_VERIFY(theme.ready());
        QVERIFY(!theme.animations());
        QVERIFY(theme.blur());
        write(response, blur + "{\"option\": \"animations:enabled\", \"bool\": true}\n");
        QTRY_VERIFY(theme.animations());
        // Versões que respondem com número.
        write(response, blur + "{\"option\": \"animations:enabled\", \"int\": 0}\n");
        QTRY_VERIFY(!theme.animations());

        // Sem Hyprland, ou com um hyprctl que não responde, ficam ligadas.
        Theme plain(dir.path());
        QVERIFY(plain.ready());
        QVERIFY(plain.animations());
        Theme broken(dir.path(), nullptr, dir.filePath("ausente"));
        QTRY_VERIFY(broken.ready());
        QVERIFY(broken.animations());
    }

    void trayMenuAndIconFollowTheVault() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", false}};
        Backend b(&d);
        FakeLauncher launcher;
        Tray tray(&b, &launcher, QDBusConnection::sessionBus(), testName("Watcher"));
        QCOMPARE(tray.iconState(), QString("unlocked"));
        for (const char *name : {"trayOpen", "trayQuick", "trayLock", "traySync", "trayQuit"})
            QVERIFY2(trayAction(tray, name) && trayAction(tray, name)->isVisible(), name);
        QVERIFY(!trayAction(tray, "trayUnlock")->isVisible());

        // Travou em segundo plano: o ícone e o menu mudam no mesmo evento, sem timer.
        d.results["status"] = QJsonObject{{"locked", true}};
        d.notify("locked", QJsonObject{{"reason", "inatividade"}});
        QCOMPARE(tray.iconState(), QString("locked"));
        QVERIFY(trayAction(tray, "trayUnlock")->isVisible());
        QVERIFY(!trayAction(tray, "trayLock")->isVisible());

        QSignalSpy show(&tray, &Tray::showWindowRequested);
        QSignalSpy quit(&tray, &Tray::quitRequested);
        trayAction(tray, "trayOpen")->trigger();
        QCOMPARE(show.count(), 1);
        trayAction(tray, "trayQuick")->trigger();
        QCOMPARE(launcher.started, 1);
        trayAction(tray, "trayQuit")->trigger();
        QCOMPARE(quit.count(), 1);

        d.results["status"] = QJsonObject{{"locked", false}};
        d.notify("unlocked");
        QCOMPARE(tray.iconState(), QString("unlocked"));
        d.calls.clear();
        trayAction(tray, "trayLock")->trigger();
        QVERIFY(d.called("lock"));
        trayAction(tray, "traySync")->trigger();
        QVERIFY(d.called("sync"));
    }

    void trayFollowsTheSettingAndTheBar() {
        QDBusConnection bus = QDBusConnection::sessionBus();
        if (!bus.isConnected())
            QSKIP("sem barramento de sessão (bin/test usa dbus-run-session)");
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}};
        Backend b(&d);
        FakeLauncher launcher;
        const QString watcherName = testName("Watcher");
        Tray tray(&b, &launcher, bus, watcherName);
        QVERIFY(tray.enabled());
        QVERIFY(!tray.available());
        QVERIFY(!tray.active());

        // A barra (o StatusNotifierWatcher) aparece depois do app.
        QDBusConnection watcher = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "fake-watcher");
        QVERIFY(watcher.registerService(watcherName));
        QTRY_VERIFY(tray.active());
        QVERIFY(tray.iconShown());
        QCOMPARE(tray.registrations(), 1);

        // A barra reinicia: o ícone some com ela e se registra de novo na volta.
        QVERIFY(watcher.unregisterService(watcherName));
        QTRY_VERIFY(!tray.available());
        QVERIFY(!tray.iconShown());
        QVERIFY(watcher.registerService(watcherName));
        QTRY_VERIFY(tray.active());
        QCOMPARE(tray.registrations(), 2);

        // Desligar a opção com o ícone ativo: a janela volta antes de o ícone sumir.
        QSignalSpy show(&tray, &Tray::showWindowRequested);
        QSignalSpy active(&tray, &Tray::activeChanged);
        d.results["settings"] = QJsonObject{{"tray", false}};
        b.loadSettings();
        QVERIFY(tray.settingsKnown());
        QVERIFY(!tray.active());
        QVERIFY(!tray.iconShown());
        QCOMPARE(show.count(), 1);
        QCOMPARE(active.count(), 1);
        d.results["settings.set"] = QJsonObject{{"tray", true}};
        b.saveSettings(QVariantMap{{"tray", true}});
        QVERIFY(tray.active());
        QCOMPARE(show.count(), 1);

        watcher.unregisterService(watcherName);
        QDBusConnection::disconnectFromBus("fake-watcher");
    }

    void trayBelongsToTheChosenApp() {
        QDBusConnection bus = QDBusConnection::sessionBus();
        if (!bus.isConnected())
            QSKIP("sem barramento de sessão (bin/test usa dbus-run-session)");
        const QString watcherName = testName("Watcher"), trayName = testName("Tray");
        QDBusConnection other = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "other-app");
        QVERIFY(other.registerService(watcherName));
        FakeDaemon d;
        const QJsonObject current{{"locked", true}, {"background_app", "current"}};
        const QJsonObject next{{"locked", true}, {"background_app", "next"}};
        d.results["status"] = current;
        d.results["settings"] = QJsonObject{{"tray", true}};
        Backend b(&d);
        FakeLauncher launcher;
        {
            Tray tray(&b, &launcher, bus, watcherName, nullptr, trayName);
            QSignalSpy replaced(&tray, &Tray::replaced);
            QVERIFY(tray.iconShown());
            QVERIFY(bus.interface()->isServiceRegistered(trayName).value());

            // A escolha passa para o app novo: o ícone sai, e o nome fica livre.
            d.results["status"] = next;
            d.notify("settings_changed");
            QVERIFY(!tray.iconShown());
            QCOMPARE(replaced.count(), 1);
            QVERIFY(!bus.interface()->isServiceRegistered(trayName).value());

            // Volta com o ícone do outro ainda na barra: espera ele sair.
            QVERIFY(other.registerService(trayName));
            d.results["status"] = current;
            d.notify("settings_changed");
            QVERIFY(!tray.iconShown());
            QVERIFY(other.unregisterService(trayName));
            QTRY_VERIFY(tray.iconShown());
            QVERIFY(tray.active());
            QCOMPARE(replaced.count(), 1);
        }
        QVERIFY(!bus.interface()->isServiceRegistered(trayName).value());

        // O início com a sessão não fica se o segundo plano é do outro.
        d.results["status"] = next;
        b.refreshStatus();
        b.loadSettings();
        {
            Tray tray(&b, &launcher, bus, watcherName, nullptr, trayName);
            TrayStartup startup(&tray, 100, 100);
            QSignalSpy finished(&startup, &TrayStartup::finished);
            startup.start();
            QTRY_COMPARE(finished.count(), 1);
            QCOMPARE(finished.first().first().toBool(), false);
            QVERIFY(!tray.iconShown());
        }
        // --fallback: fica, até a escolha voltar e mudar de novo.
        {
            Tray tray(&b, &launcher, bus, watcherName, nullptr, trayName);
            tray.setFallback();
            QSignalSpy replaced(&tray, &Tray::replaced);
            b.refreshStatus();
            QVERIFY(tray.iconShown());
            d.results["status"] = current;
            b.refreshStatus();
            QVERIFY(tray.iconShown());
            QCOMPARE(replaced.count(), 0);
            d.results["status"] = next;
            b.refreshStatus();
            QVERIFY(!tray.iconShown());
            QCOMPARE(replaced.count(), 1);
        }
        QDBusConnection::disconnectFromBus("other-app");
    }

    void settingsChangedElsewhereAreReloaded() {
        FakeDaemon d;
        d.results["settings"] = QJsonObject{{"auto_lock_minutes", 10}};
        Backend b(&d);
        // Ninguém leu as configurações: nada a recarregar.
        d.notify("settings_changed");
        QVERIFY(!d.called("settings"));
        b.loadSettings();
        d.results["settings"] = QJsonObject{{"auto_lock_minutes", 5}, {"background_app", "next"}};
        d.notify("settings_changed");
        QCOMPARE(b.settings().value("auto_lock_minutes").toInt(), 5);
        QCOMPARE(b.settings().value("background_app").toString(), QString("next"));
    }

    void trayStartupStaysOnlyWithTheOptionAndABar() {
        QDBusConnection bus = QDBusConnection::sessionBus();
        if (!bus.isConnected())
            QSKIP("sem barramento de sessão (bin/test usa dbus-run-session)");
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}};
        Backend b(&d);
        FakeLauncher launcher;

        // Opção desligada: sai sem janela, mesmo com a barra presente.
        {
            const QString name = testName("Watcher");
            QDBusConnection watcher = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "fake-watcher-1");
            QVERIFY(watcher.registerService(name));
            Tray tray(&b, &launcher, bus, name);
            TrayStartup startup(&tray, 2000, 2000);
            QSignalSpy finished(&startup, &TrayStartup::finished);
            startup.start();
            d.results["settings"] = QJsonObject{{"tray", false}};
            b.loadSettings();
            QCOMPARE(finished.count(), 1);
            QCOMPARE(finished.first().first().toBool(), false);
            watcher.unregisterService(name);
            QDBusConnection::disconnectFromBus("fake-watcher-1");
        }
        // Ligada, e a barra aparece dentro do prazo: fica.
        {
            const QString name = testName("Watcher");
            Tray tray(&b, &launcher, bus, name);
            TrayStartup startup(&tray, 2000, 5000);
            QSignalSpy finished(&startup, &TrayStartup::finished);
            startup.start();
            d.results["settings"] = QJsonObject{{"tray", true}};
            b.loadSettings();
            QCOMPARE(finished.count(), 0);
            QDBusConnection watcher = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "fake-watcher-2");
            QVERIFY(watcher.registerService(name));
            QTRY_COMPARE(finished.count(), 1);
            QCOMPARE(finished.first().first().toBool(), true);
            QVERIFY(tray.iconShown());
            watcher.unregisterService(name);
            QDBusConnection::disconnectFromBus("fake-watcher-2");
        }
        // Ligada, sem barra até o prazo: sai sem janela.
        {
            Tray tray(&b, &launcher, bus, testName("Watcher"));
            TrayStartup startup(&tray, 2000, 150);
            QSignalSpy finished(&startup, &TrayStartup::finished);
            startup.start();
            b.loadSettings();
            QTRY_COMPARE(finished.count(), 1);
            QCOMPARE(finished.first().first().toBool(), false);
        }
        // O daemon não responde as configurações: vale o padrão (ligada).
        {
            d.results.remove("settings");
            Tray tray(&b, &launcher, bus, testName("Watcher"));
            TrayStartup startup(&tray, 100, 150);
            QSignalSpy finished(&startup, &TrayStartup::finished);
            startup.start();
            QTRY_COMPARE(finished.count(), 1);
            QVERIFY(tray.enabled());
            QCOMPARE(finished.first().first().toBool(), false);
        }
    }

    void secondInstanceShowsTheFirstOne() {
        if (!QDBusConnection::sessionBus().isConnected())
            QSKIP("sem barramento de sessão (bin/test usa dbus-run-session)");
        const QString service = testName("Gui");
        QDBusConnection first = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "instance-1");
        QDBusConnection second = QDBusConnection::connectToBus(QDBusConnection::SessionBus, "instance-2");

        // A primeira instância atende numa thread própria: a chamada da
        // segunda bloqueia esta thread enquanto espera a resposta.
        QThread thread;
        thread.start();
        auto *primary = new SingleInstance(first, service);
        QCOMPARE(primary->claim(), SingleInstance::Primary);
        QSignalSpy shown(primary, &SingleInstance::showRequested);
        primary->moveToThread(&thread);

        SingleInstance next(second, service);
        QCOMPARE(next.claim(2000), SingleInstance::Forwarded);
        QTRY_COMPARE(shown.count(), 1);

        // Uma primeira instância travada: a nova segue sozinha depois do prazo.
        QMetaObject::invokeMethod(primary, [] { QThread::msleep(1500); });
        SingleInstance stuck(second, service);
        QElapsedTimer t;
        t.start();
        QCOMPARE(stuck.claim(300), SingleInstance::Unresponsive);
        QVERIFY(t.elapsed() < 1400);

        // A primeira sai: a próxima vira a dona.
        QMetaObject::invokeMethod(primary, [primary] { delete primary; }, Qt::BlockingQueuedConnection);
        thread.quit();
        thread.wait();
        SingleInstance after(second, service);
        QCOMPARE(after.claim(2000), SingleInstance::Primary);
        QDBusConnection::disconnectFromBus("instance-1");
    }

    void autostartIsAPerUserOverride() {
        QTemporaryDir dir;
        const QByteArray previous = qgetenv("XDG_CONFIG_HOME");
        qputenv("XDG_CONFIG_HOME", dir.path().toUtf8());
        FakeDaemon d;
        Backend b(&d);
        const QString path = dir.filePath("autostart/omapasswd.desktop");
        QCOMPARE(Backend::autostartOverridePath(), path);
        QVERIFY(b.autostart());
        QSignalSpy changed(&b, &Backend::autostartChanged);

        b.setAutostart(false);
        QVERIFY(!b.autostart());
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QByteArray content = file.readAll();
        QVERIFY(content.contains("Hidden=true"));
        QVERIFY(content.contains("[Desktop Entry]"));
        file.close();

        b.setAutostart(true);
        QVERIFY(b.autostart());
        QVERIFY(!QFile::exists(path));
        QCOMPARE(changed.count(), 2);

        // Um arquivo do usuário sem Hidden=true não desliga nada.
        QDir().mkpath(dir.filePath("autostart"));
        QFile other(path);
        QVERIFY(other.open(QIODevice::WriteOnly));
        other.write("[Desktop Entry]\nType=Application\nExec=omapasswd-gui --tray\n");
        other.close();
        QVERIFY(b.autostart());

        if (previous.isNull())
            qunsetenv("XDG_CONFIG_HOME");
        else
            qputenv("XDG_CONFIG_HOME", previous);
    }

    void legacyExtensionComesFromTheDaemon() {
        FakeDaemon d;
        d.results["status"] = QJsonObject{{"locked", true}};
        Backend b(&d);
        QVERIFY(!b.legacyExtension());
        d.results["status"] = QJsonObject{{"locked", true}, {"legacy_extension", true}};
        d.notify("legacy_extension");
        QVERIFY(b.legacyExtension());
    }
};

QTEST_MAIN(OmapasswdTests)
#include "omapasswd_tests.moc"
