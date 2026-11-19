#!/usr/bin/env python3
"""Conversão mecânica de uma tela QML do Material para o sistema de design
(liquid-glass-ui, grupo 6). Troca os controles pelos de src/ui, as cores fixas
pelos tokens do Style e o ToolTip anexado pelo GToolTip. O resultado é revisado
à mão depois: o script só cuida do que se repete.

Uso: migrate-qml.py arquivo.qml [...]"""
import re
import sys

CONTROLS = {
    "Button": "GButton", "Switch": "GSwitch", "CheckBox": "GCheckBox", "RadioButton": "GRadioButton",
    "TextField": "GTextField", "TextArea": "GTextArea", "ComboBox": "GComboBox", "SpinBox": "GSpinBox",
    "Slider": "GSlider", "BusyIndicator": "GBusyIndicator", "Menu": "GMenu", "MenuItem": "GMenuItem",
    "MenuSeparator": "GMenuSeparator", "TabBar": "GTabBar", "TabButton": "GTabButton",
    "DialogButtonBox": "GDialogButtonBox", "Dialog": "GDialog",
}

COLORS = {
    '"#e05555"': "Style.danger", '"#f2b8b8"': "Style.danger", '"#d9a441"': "Style.warn", '"#f0c674"': "Style.warn",
    '"#5cb85c"': "Style.ok", '"#3f8f55"': "Style.ok", '"#c8d6f0"': "Style.info",
    '"#0e0e10"': "Style.detail", '"#141417"': "Style.side", '"#18181c"': "Style.raised", '"#1d1d22"': "Style.raised",
    '"#2c2c33"': "Style.line", '"#2a2a30"': "Style.line", '"#33ffffff"': "Style.veil(0.2)",
    '"#99000000"': "Style.shade(0.6)", '"#a0000000"': "Style.shade(0.62)", '"#cc000000"': "Style.shade(0.8)",
    '"#3a2e14"': "Style.withAlpha(Style.warn, 0.14)", '"#3a1a1a"': "Style.withAlpha(Style.danger, 0.14)",
    '"#3a1616"': "Style.withAlpha(Style.danger, 0.14)", '"#5c1f1f"': "Style.withAlpha(Style.danger, 0.3)",
    '"#1a2a1e"': "Style.withAlpha(Style.ok, 0.14)", '"#1d2433"': "Style.withAlpha(Style.info, 0.14)",
    '"#33290f"': "Style.withAlpha(Style.warn, 0.14)",
    '"white"': "Style.text", '"black"': "Style.accentFg",
}


def migrate(text):
    text = text.replace("import QtQuick.Controls.Material\n", "")
    if 'import "ui"' not in text:
        text = re.sub(r"(import QtQuick\.Layouts\n)", r'\1import "ui"\n', text, count=1)
        if 'import "ui"' not in text:
            text = re.sub(r"(import QtQuick\.Controls\n)", r'\1import "ui"\n', text, count=1)
    for old, new in CONTROLS.items():
        text = re.sub(rf"(^|[\s:\[]){old}(\s*\{{)", rf"\g<1>{new}\2", text, flags=re.M)
    # Material.* anexado: linhas inteiras saem; dentro de uma linha, a atribuição sai.
    text = re.sub(r"^[ \t]*Material\.\w+\s*:[^\n]*\n", "", text, flags=re.M)
    text = re.sub(r";\s*Material\.\w+\s*:\s*[^;}\n]+", "", text)
    # ToolTip anexado (visível + texto) vira um GToolTip filho.
    text = re.sub(
        r"^([ \t]*)ToolTip\.visible:\s*([^\n]+)\n\1ToolTip\.text:\s*([^\n]+)\n",
        r"\1GToolTip { visible: \2; text: \3 }\n", text, flags=re.M)
    text = re.sub(
        r"^([ \t]*)ToolTip\.text:\s*([^\n]+)\n\1ToolTip\.visible:\s*([^\n]+)\n",
        r"\1GToolTip { visible: \3; text: \2 }\n", text, flags=re.M)
    text = re.sub(r";\s*ToolTip\.visible:\s*([^;}\n]+);\s*ToolTip\.text:\s*([^;}\n]+)",
                  r"; GToolTip { visible: \1; text: \2 }", text)
    for old, new in COLORS.items():
        text = text.replace(old, new)
    text = text.replace("theme.accentForeground", "Style.accentFg").replace("theme.accent", "Style.accent")
    text = text.replace('font.family: "monospace"', "font.family: Style.mono")
    text = re.sub(r"radius:\s*Math\.min\(\d+,\s*theme\.radius(?:\s*\*\s*\d+)?\)", "radius: Style.radius.row", text)
    text = text.replace("color: Style.raised", "color: Style.surface")
    # Título de página: Label de 24 px vira o título do sistema (26/600).
    text = re.sub(r'Label \{ text: (qsTr\("[^"]*"\)); font\.pixelSize: 2[24] \}',
                  r"Text { text: \1; font.pixelSize: Style.size.page; font.weight: Font.DemiBold; color: Style.text }", text)
    return text


for path in sys.argv[1:]:
    with open(path, encoding="utf-8") as f:
        original = f.read()
    result = migrate(original)
    if result != original:
        with open(path, "w", encoding="utf-8") as f:
            f.write(result)
        print("migrado:", path)
