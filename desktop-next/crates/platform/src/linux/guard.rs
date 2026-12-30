/// As proteções do daemon para um processo que mostra segredos: sem core dump e
/// sem leitura da memória por outro processo do usuário. Devolve as que falharam.
pub fn harden() -> Vec<&'static str> {
    let mut failed = Vec::new();
    // SAFETY: chamadas sem ponteiros além de um `rlimit` válido.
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
