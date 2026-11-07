//! Proteção da memória do processo que guarda as chaves.
//!
//! - `PR_SET_DUMPABLE = 0`: o kernel não grava core dump deste processo, e
//!   `/proc/<pid>/mem` e o ptrace deixam de ser acessíveis pelo mesmo usuário.
//! - `RLIMIT_CORE = 0`: com o `core_pattern` do systemd-coredump e
//!   `fs.suid_dumpable = 2` (padrão do Arch), é o que impede o core de ser
//!   entregue ao coletor como root.
//!
//! Travar as páginas das chaves com `mlock` não é feito: as chaves vivem
//! espalhadas pelo heap, e um `mlockall` travaria também os 128 MiB do
//! Argon2id, acima do limite de 8 MiB de `RLIMIT_MEMLOCK` de um serviço de
//! usuário. Com swap em disco ativo, uma chave pode ir para o swap; o app
//! avisa nesse caso (`swap_on_disk`).

/// Aplica as proteções. Devolve as que falharam, para o daemon avisar.
pub fn harden_process() -> Vec<&'static str> {
    let mut failed = Vec::new();
    unsafe {
        if libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) != 0 {
            failed.push("PR_SET_DUMPABLE");
        }
        let zero = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        if libc::setrlimit(libc::RLIMIT_CORE, &zero) != 0 {
            failed.push("RLIMIT_CORE");
        }
    }
    failed
}

/// Há swap em disco ativo (não zram)? Lido de `/proc/swaps`.
pub fn swap_on_disk() -> bool {
    std::fs::read_to_string("/proc/swaps")
        .map(|s| s.lines().skip(1).any(|l| !l.starts_with("/dev/zram")))
        .unwrap_or(false)
}
