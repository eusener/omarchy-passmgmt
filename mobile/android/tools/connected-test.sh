#!/usr/bin/env bash
# Roda os testes instrumentados (connectedDebugAndroidTest) com o servidor de
# teste no ar, para os testes que usam o FFI de verdade (anexos, 6.6).
# Precisa de um emulador ou aparelho no adb e do PostgreSQL de teste
# (TEST_DATABASE_URL, por padrão 127.0.0.1:55432).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$here/../.." && pwd)"
log="$(mktemp)"
cargo build -q --manifest-path "$root/Cargo.toml" -p omapasswd-test-support --bin android-test-server
"$root/target/debug/android-test-server" >"$log" &
server=$!
trap 'kill $server 2>/dev/null || true; rm -f "$log"' EXIT
for _ in $(seq 100); do grep -q '^INVITES=' "$log" && break; sleep 0.1; done
url="$(sed -n 's/^URL=//p' "$log")"
invites="$(sed -n 's/^INVITES=//p' "$log")"
port="${url##*:}"
adb reverse "tcp:$port" "tcp:$port"
# No emulador com renderização por software, o launcher às vezes trava e o
# aviso "não está respondendo" rouba o foco da janela dos testes. Reiniciá-lo
# fecha o aviso; num aparelho sem esse launcher, não faz nada.
adb shell am force-stop com.google.android.apps.nexuslauncher >/dev/null 2>&1 || true
adb shell input keyevent KEYCODE_HOME >/dev/null 2>&1 || true
trap 'adb reverse --remove "tcp:$port" >/dev/null 2>&1 || true; kill $server 2>/dev/null || true; rm -f "$log"' EXIT
cd "$here"
./gradlew :app:connectedDebugAndroidTest \
    -Pandroid.testInstrumentationRunnerArguments.serverUrl="$url" \
    -Pandroid.testInstrumentationRunnerArguments.invites="$invites" "$@"
