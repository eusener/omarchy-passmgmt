#include "appearance.h"

#include <QEvent>
#include <QFont>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QQuickStyle>
#include <QQuickWindow>

namespace {
QStringList g_families;
}

namespace Appearance {

static void applyFont() {
    QFont font(QStringLiteral("Outfit"));
    font.setPixelSize(14); // Style.size.body
    font.setHintingPreference(QFont::PreferNoHinting);
    QGuiApplication::setFont(font);
}

class FontKeeper : public QObject {
    bool eventFilter(QObject *watched, QEvent *event) override {
        if (watched == qGuiApp && event->type() == QEvent::ApplicationFontChange
            && QGuiApplication::font().family() != QLatin1String("Outfit"))
            applyFont();
        return QObject::eventFilter(watched, event);
    }
};

void setup() {
    // As preferências locais do app (Settings do QtCore) ficam em
    // ~/.config/omapasswd/omapasswd.conf.
    if (QCoreApplication::organizationName().isEmpty())
        QCoreApplication::setOrganizationName(QStringLiteral("omapasswd"));
    QQuickStyle::setStyle("Basic");

    // Antes de qualquer janela existir: com alfa, as áreas translúcidas da
    // janela mostram o que o compositor desfoca atrás dela.
    QQuickWindow::setDefaultAlphaBuffer(true);

    if (g_families.isEmpty()) {
        for (const char *path : {":/fonts/Outfit.ttf", ":/fonts/JetBrainsMono.ttf"}) {
            const int id = QFontDatabase::addApplicationFont(QString::fromLatin1(path));
            if (id >= 0)
                g_families << QFontDatabase::applicationFontFamilies(id);
        }
    }

    applyFont();
    // A fonte do sistema pode chegar depois (pelo portal) e trocar a do app: os
    // textos criados dali em diante sairiam nela.
    static FontKeeper keeper;
    qGuiApp->installEventFilter(&keeper);
}

QStringList embeddedFamilies() { return g_families; }

} // namespace Appearance
