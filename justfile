# Tarefas de desenvolvimento do omapasswd.

export PATH := env_var('HOME') + "/.cargo/bin:" + env_var('PATH')

# Formatação, lint e todos os testes (Rust, desktop, app portável, extensão).
check: rust desktop desktop-next extension scripts

rust:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

desktop:
    desktop/bin/test

desktop-next:
    desktop-next/bin/test

scripts:
    python3 tests/test_version_bump.py
    python3 tests/test_server_image_check.py

extension:
    cd extension && npm run typecheck && npm test && npm run test:e2e

fmt:
    cargo fmt --all
