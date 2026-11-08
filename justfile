# Tarefas de desenvolvimento do omapasswd.

export PATH := env_var('HOME') + "/.cargo/bin:" + env_var('PATH')

# Formatação, lint e todos os testes (Rust, desktop, extensão).
check: rust desktop extension

rust:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

desktop:
    desktop/bin/test

extension:
    cd extension && npm run typecheck && npm test && npm run test:e2e

fmt:
    cargo fmt --all
