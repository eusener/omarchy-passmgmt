//! Lista fechada de métodos por papel. A GUI tem acesso completo; o terminal
//! e a extensão só o que precisam. Um bug ou comprometimento na extensão não
//! consegue listar, exportar nem apagar o cofre.

use omapasswd_proto::ipc::Role;

const COMMON: &[&str] = &["hello", "ping", "status", "lock", "unlock"];

const CLI: &[&str] = &[
    "unlock.prompt",
    "vaults",
    "list",
    "get",
    "read",
    "search",
    "create",
    "edit",
    "delete",
    "generate",
    "totp",
    "sync",
    "accounts",
    "account.add",
    "account.switch",
    "resolve",
    "skill",
    "copy",
];

const NATIVE_HOST: &[&str] = &[
    "suggest",
    "fill",
    "check_login",
    "save_targets",
    "save_login",
    "update_login",
    "generate",
    "passkey.create",
    "passkey.list",
    "passkey.get",
    "reverify",
    "unlock.prompt",
];

/// O papel pode chamar o método?
pub fn allowed(role: Role, method: &str) -> bool {
    if COMMON.contains(&method) {
        return true;
    }
    match role {
        Role::Gui => true,
        Role::Cli => CLI.contains(&method),
        Role::NativeHost => NATIVE_HOST.contains(&method),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_host_cannot_list_export_or_delete() {
        for m in ["export", "list", "delete", "vaults", "read", "accounts"] {
            assert!(!allowed(Role::NativeHost, m), "{m}");
        }
        assert!(allowed(Role::NativeHost, "suggest"));
        assert!(allowed(Role::Gui, "export"));
        assert!(!allowed(Role::Cli, "export"));
        assert!(allowed(Role::Cli, "read"));
        assert!(allowed(Role::Gui, "unlock.show"));
        assert!(!allowed(Role::Cli, "unlock.show"));
        assert!(!allowed(Role::NativeHost, "unlock.show"));
    }
}
