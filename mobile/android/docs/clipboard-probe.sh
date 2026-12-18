#!/usr/bin/env bash
# Sonda da tarefa 1.4: a limpeza da área de transferência roda com o app em segundo plano?
# Uso: instale o APK de depuração (./gradlew installDebug) e rode
#   docs/clipboard-probe.sh vivo     # processo continua vivo em segundo plano
#   docs/clipboard-probe.sh morto    # processo é encerrado depois de ir para segundo plano
# Com mais de um aparelho conectado, defina ANDROID_SERIAL.
set -euo pipefail
ADB=${ADB:-adb}
PKG=app.omapasswd.android
ACT=$PKG/.probe.ClipboardProbeActivity
DELAY=${DELAY:-20}
modo=${1:?use: vivo ou morto}

$ADB logcat -c
$ADB shell am start -W -n "$ACT" --es op copy --ei delay "$DELAY" >/dev/null
sleep 2
$ADB shell input keyevent KEYCODE_HOME
if [[ $modo == morto ]]; then
    sleep 2
    $ADB shell am kill "$PKG"
    echo "processo depois do kill: $($ADB shell pidof $PKG || echo nenhum)"
fi
echo "esperando $((DELAY + ${FOLGA:-25})) s pela limpeza agendada..."
sleep $((DELAY + ${FOLGA:-25}))
echo "reabrindo o app às $(date +%H:%M:%S.%N | cut -c1-12)"
$ADB shell am start -W -n "$ACT" --es op read >/dev/null
sleep 3
$ADB logcat -d -s OmaClipProbe:* | grep -E 'copy|worker|read' || true
