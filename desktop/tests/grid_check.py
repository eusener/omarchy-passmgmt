#!/usr/bin/env python3
"""Confere a grade e a escala de fontes nos .qml do app.

Espaçamentos, margens, folgas e tamanhos escritos à mão são múltiplos de 8, ou
de 4 dentro de um componente; fios e bordas de 1 e 2 px ficam de fora. Todo
tamanho de texto vem de Style.size. Uma linha que precisa fugir da grade termina
com `// fora da grade: <motivo>`.
"""
import pathlib
import re
import sys

SRC = pathlib.Path(__file__).resolve().parent.parent / "src"
# Desenhos com proporção própria, não layout.
ART = {"CardPreview.qml", "TotpRing.qml", "GSwitch.qml", "GCheckBox.qml", "GRadioButton.qml", "GSlider.qml"}
PROPERTY = re.compile(
    r"(?<![\w.])((?:anchors\.|Layout\.)?(?:\w*[mM]argins?|preferred(?:Width|Height)|(?:min|max)imum(?:Width|Height))"
    r"|\w*[sS]pacing|\w*[pP]adding|implicit(?:Width|Height)|width|height|size|iconSize|panelGap|minItemWidth)\s*:\s*([^;{}]*)"
)
NUMBER = re.compile(r"(?<![\w.#])(\d+)(?![\w.])")


def problems(path):
    for number, line in enumerate(path.read_text().splitlines(), 1):
        code = re.sub(r"\[\d+\]", "", line.split("//")[0])
        if "fora da grade:" in line:
            continue
        if path.name in ART:
            continue
        if path.name != "Style.qml" and re.search(r"pixelSize\s*:[^;]*(?<![\w.])\d", code):
            yield number, "tamanho de texto fora de Style.size", line
        for name, value in PROPERTY.findall(code):
            # Fatores (parent.width * 2) e comparações não são medidas.
            value = re.sub(r"[*/]\s*\d+|\d+\s*\*|[<>=]=?\s*\d+|\?\?.*", "", value)
            bad = [n for n in map(int, NUMBER.findall(value)) if n > 2 and n % 4 and n != 16777215]
            if bad:
                yield number, f"{name}: {bad[0]} não é múltiplo de 4", line


found = [(p, *x) for p in sorted(SRC.rglob("*.qml")) for x in problems(p)]
for path, number, why, line in found:
    print(f"{path.relative_to(SRC.parent)}:{number}: {why}: {line.strip()}")
if found:
    sys.exit(f"{len(found)} medida(s) fora da grade")
print("Grade e escala de fontes: ok")
