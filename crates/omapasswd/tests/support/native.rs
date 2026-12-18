//! Uma porta de native messaging de teste: fala com `omapasswd native-host`
//! (a função `relay`) como o navegador falaria.

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

pub struct Port {
    to_host: DuplexStream,
    from_host: DuplexStream,
    next: u64,
}

impl Port {
    #[allow(dead_code)]
    pub fn open(socket: std::path::PathBuf) -> Port {
        Self::open_from(socket, None)
    }

    /// Como o navegador abriria a porta, com a origem da extensão.
    #[allow(dead_code)]
    pub fn open_from(socket: std::path::PathBuf, origin: Option<&str>) -> Port {
        let (to_host, host_in) = tokio::io::duplex(1 << 20);
        let (host_out, from_host) = tokio::io::duplex(1 << 20);
        tokio::spawn(omapasswd::native_host::relay(host_in, host_out, socket, origin.map(str::to_owned)));
        Port { to_host, from_host, next: 1 }
    }

    pub async fn send(&mut self, msg: &Value) {
        let bytes = serde_json::to_vec(msg).unwrap();
        self.to_host.write_all(&(bytes.len() as u32).to_ne_bytes()).await.unwrap();
        self.to_host.write_all(&bytes).await.unwrap();
    }

    pub async fn recv(&mut self) -> Value {
        let mut len = [0u8; 4];
        self.from_host.read_exact(&mut len).await.unwrap();
        let mut buf = vec![0u8; u32::from_ne_bytes(len) as usize];
        self.from_host.read_exact(&mut buf).await.unwrap();
        serde_json::from_slice(&buf).unwrap()
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({ "id": id, "method": method, "params": params })).await;
        let r = self.recv().await;
        assert_eq!(r["id"], json!(id));
        r
    }
}
