#!/usr/bin/env python3
"""Bateria do protótipo (tarefa 1.3). Roda DENTRO de um compositor de teste.

As teclas são sintéticas: nunca rode na sessão do usuário. O script recusa
começar sem OMAPASSWD_TESTE=1.

uso: OMAPASSWD_TESTE=1 prototipo.py hyprland|sway BINARIO CLICADOR
"""
import json, os, re, signal, subprocess, sys, tempfile, threading, time

if os.environ.get("OMAPASSWD_TESTE") != "1":
    sys.exit("defina OMAPASSWD_TESTE=1 dentro do compositor de teste")
KIND, APP, CLICK = sys.argv[1:4]


# Um compositor aninhado recebe teclado e ponteiro do de fora: as teclas e os
# cliques vão para ENTRADA (o WAYLAND_DISPLAY dele, com caminho completo).
ENTRY = {**os.environ, "WAYLAND_DISPLAY": os.environ.get("ENTRADA", os.environ["WAYLAND_DISPLAY"])}
OFFSET = int(os.environ.get("DESLOCA_Y", "0"))


def sh(*a):
    if a[0] == CLICK and a[1] != "type":
        a = (a[0], a[1], str(int(a[2]) + OFFSET), a[3], str(int(a[4]) + OFFSET))
    env = ENTRY if a[0] == CLICK else os.environ
    return subprocess.run(a, capture_output=True, text=True, env=env).stdout


class Demo:
    def __init__(self, **env):
        self.lines = []
        self.p = subprocess.Popen([APP, "--prompt", "demo"], stderr=subprocess.PIPE, text=True, env={**os.environ, **env})
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for l in self.p.stderr:
            self.lines.append(l.strip())

    def wait(self, pattern, timeout=5.0, since=0):
        end = time.time() + timeout
        while time.time() < end:
            for l in self.lines[since:]:
                if re.search(pattern, l):
                    return l
            time.sleep(0.005)
        return None

    def typed(self):
        t = [l.split(" typed ", 1)[1] for l in self.lines if " typed " in l]
        return t[-1] if t else ""

    def close(self):
        self.p.kill()
        self.p.wait()
        time.sleep(0.15)


class Victim:
    """Outro programa: um terminal que grava o que recebe."""

    def __init__(self):
        self.file = tempfile.mktemp()
        self.p = subprocess.Popen(["foot", "-c", "/dev/null", "sh", "-c", f"cat > {self.file}"], stderr=subprocess.DEVNULL)
        time.sleep(1.2)

    def text(self):
        return open(self.file).read() if os.path.exists(self.file) else ""


def layers():
    if KIND == "hyprland":
        out = {}
        for mon, d in json.loads(sh("hyprctl", "layers", "-j")).items():
            for lv in d["levels"].values():
                for l in lv:
                    if l["namespace"] == "omapasswd-next":
                        out[mon] = l
        return out
    out = {}
    for o in json.loads(sh("swaymsg", "-t", "get_outputs", "-r")):
        for l in o.get("layer_shell_surfaces", []):
            if l["namespace"] == "omapasswd-next":
                out[o["name"]] = l
    return out


def report(name, ok, detail=""):
    print(f"{'PASSA' if ok else 'FALHA'}  {name}  {detail}", flush=True)


# O ponteiro virtual usa a área de todos os monitores, lado a lado; os cliques
# caem no primeiro, de 1920 px.
if KIND == "hyprland":
    mons = [(m["name"], m["x"] + m["width"], m["height"]) for m in json.loads(sh("hyprctl", "monitors", "-j"))]
else:
    mons = [(o["name"], o["rect"]["x"] + o["rect"]["width"], o["rect"]["height"]) for o in json.loads(sh("swaymsg", "-t", "get_outputs", "-r"))]
CENTER = 960
W, H = max(m[1] for m in mons), max(m[2] for m in mons)
mons = [m[0] for m in mons]
v = Victim()
sh(CLICK, "600", "800", str(W), str(H))  # ponteiro e foco no terminal
sh(CLICK, "type", "antes\n")
time.sleep(0.2)
report("terminal recebe teclas antes", v.text() == "antes\n", repr(v.text()))

times, fails = [], 0
for i in range(20):
    d = Demo()
    if not d.wait("active true"):
        fails += 1
        d.close()
        continue
    sh(CLICK, "type", "k")
    l = d.wait("typed k", 1.0)
    fails += l is None
    a = d.wait("active true")
    times.append(int(a.split()[0]))
    d.close()
times.sort()
report("digitar sem clicar, 20 aberturas", fails == 0, f"falhas={fails} ms até o foco: mediana={times[len(times)//2] if times else '-'} máx={times[-1] if times else '-'}")
report("terminal não recebeu nada", v.text() == "antes\n", repr(v.text()))

d = Demo()
d.wait("active true")
sh(CLICK, "type", "abc")
d.wait("typed abc")
n = len(d.lines)
sh(CLICK, "600", "800", str(W), str(H))
lost = d.wait("active false", 1.5, n)
sh(CLICK, "type", "outro\n")
time.sleep(0.3)
report("clicar em outra janela devolve o teclado", v.text().endswith("outro\n") and d.typed() == "abc", f"evento={lost} terminal={v.text()!r}")
PANEL = KIND == "hyprland" or os.environ.get("OMAPASSWD_NO_PANEL") == "0"
if PANEL:
    if KIND == "hyprland":  # o Sway não lista as superfícies
        report("painel continua à vista", len(layers()) == 1)
n = len(d.lines)
d.p.send_signal(signal.SIGUSR1)
got = d.wait("active true", 2, n)
sh(CLICK, "type", "de")
ok = d.wait("typed abcde", 1.5, n)
report("recuperar o foco com o texto mantido", bool(got and ok), f"foco={got} texto={d.typed()!r}")
if PANEL:
    if KIND == "hyprland":
        report("um painel só depois de recriar", len(layers()) == 1)
n = len(d.lines)
sh(CLICK, "type", "\x1b")
report("Esc recusa", bool(d.wait("denied", 1, n)))
d.close()

d = Demo()
d.wait("active true")
sh(CLICK, "600", "800", str(W), str(H))
time.sleep(0.2)
n = len(d.lines)
sh(CLICK, str(CENTER), "178" if PANEL else "629", str(W), str(H))
sh(CLICK, "type", "xx")
report("clicar no campo traz o teclado de volta", bool(d.wait("typed x", 1, n)))
d.close()

d = Demo()
d.wait("active true")
sh(CLICK, "type", "\t\t\n")
report("Tab, Tab, Enter aciona Destravar", bool(d.wait("submitted", 1)), str(d.lines[-1]))
d.close()

if KIND == "hyprland" and len(mons) > 1:
    for m in mons[::-1]:
        if KIND == "hyprland":
            sh("hyprctl", "dispatch", f"hl.dsp.focus({{ monitor = '{m}' }})")
        else:
            sh("swaymsg", "focus", "output", m)
        time.sleep(0.3)
        d = Demo()
        d.wait("active true")
        time.sleep(0.2)
        report(f"abre no monitor em foco ({m})", list(layers()) == [m], str(list(layers())))
        d.close()
else:
    print("PULA   dois monitores")

d = Demo(OMAPASSWD_NO_PANEL="1")
d.wait("active true")
sh(CLICK, "type", "m")
report("modal recebe teclas sem clicar", bool(d.wait("typed m", 1)), str(d.lines))
d.close()
v.p.kill()
