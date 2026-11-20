#include "appearance.h"

#include <QFont>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QQuickStyle>
#include <QQuickWindow>

namespace {
QStringList g_families;
}

namespace Appearance {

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

    QFont font(QStringLiteral("Outfit"));
    font.setPixelSize(13);
    font.setHintingPreference(QFont::PreferNoHinting);
    QGuiApplication::setFont(font);
}

QStringList embeddedFamilies() { return g_families; }

} // namespace Appearance
