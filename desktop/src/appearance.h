#pragma once

#include <QStringList>

// Aparência comum ao app e aos testes de GUI: estilo Basic dos Qt Quick
// Controls (os componentes próprios ficam em src/ui), fontes embutidas
// (Outfit na interface, JetBrains Mono nos segredos) e janelas com canal alfa,
// para o vidro deixar o blur do Hyprland aparecer. Chamar antes de criar a
// QQmlApplicationEngine e depois de criar a QGuiApplication.
namespace Appearance {

void setup();

// Famílias registradas a partir do qrc, para conferência nos testes.
QStringList embeddedFamilies();

} // namespace Appearance
