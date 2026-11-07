#!/bin/sh
# Backup do omapasswd: pg_dump do banco (só dados cifrados) e cópia de /data
# (chave de identidade do servidor). "loop" roda uma vez por dia; "once" roda
# uma vez e sai.
set -eu

run_backup() {
    stamp=$(date -u +%Y%m%dT%H%M%SZ)
    tmp="/backups/.omapasswd-$stamp.tmp"
    out="/backups/omapasswd-$stamp.dump"
    pg_dump --format=custom --file="$tmp"
    mv "$tmp" "$out"
    if [ -d /data ] && [ -n "$(ls -A /data 2>/dev/null)" ]; then
        tar -C /data -czf "/backups/.data-$stamp.tmp" . && mv "/backups/.data-$stamp.tmp" "/backups/data-$stamp.tar.gz"
    fi
    find /backups -maxdepth 1 \( -name 'omapasswd-*.dump' -o -name 'data-*.tar.gz' \) \
        -mtime +"${BACKUP_RETENTION_DAYS:-14}" -delete
    echo "backup gravado: $out"
}

case "${1:-once}" in
    once) run_backup ;;
    loop)
        while true; do
            run_backup || echo "backup falhou" >&2
            sleep 86400
        done
        ;;
    *) echo "uso: $0 [once|loop]" >&2; exit 1 ;;
esac
