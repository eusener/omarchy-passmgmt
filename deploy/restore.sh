#!/bin/sh
# Restaura um backup do omapasswd no banco do compose.
# Uso (na pasta deploy/): ./restore.sh backups/omapasswd-AAAAMMDDTHHMMSSZ.dump
# Pare o servidor antes: docker compose stop server
set -eu
dump="${1:?informe o arquivo .dump}"
[ -f "$dump" ] || { echo "arquivo não encontrado: $dump" >&2; exit 1; }
docker compose exec -T postgres pg_restore --clean --if-exists --no-owner \
    -U omapasswd -d omapasswd < "$dump"
echo "restaurado. Suba o servidor: docker compose start server"
