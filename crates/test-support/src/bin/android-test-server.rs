//! Servidor de teste para os testes instrumentados do app Android: sobe o
//! servidor (TLS em localhost, porta livre), imprime a URL e alguns convites
//! (cada um serve para um cadastro) e fica no ar até ser encerrado. O script `mobile/android/tools/connected-test.sh`
//! liga a porta ao emulador com `adb reverse`.

#[tokio::main]
async fn main() {
    let s = omapasswd_test_support::start().await;
    let mut invites = Vec::new();
    for _ in 0..8 {
        invites.push(omapasswd_test_support::invite(&s).await);
    }
    println!("URL={}", s.url);
    println!("INVITES={}", invites.join(","));
    tokio::signal::ctrl_c().await.ok();
}
