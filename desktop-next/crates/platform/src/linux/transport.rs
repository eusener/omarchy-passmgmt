use std::io;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use crate::{Connection, Transport};

/// O socket do daemon. Conectar já o inicia, pela ativação do systemd.
pub struct UnixTransport {
    path: PathBuf,
}

impl UnixTransport {
    pub fn new() -> Self {
        // Os mesmos caminhos do daemon (crates/omapasswd/src/paths.rs).
        let dir = std::env::var_os("OMAPASSWD_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| {
            let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| {
                // SAFETY: `getuid` não falha nem toca em memória.
                PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() }))
            });
            base.join("omapasswd")
        });
        Self::at(dir.join("daemon.sock"))
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Default for UnixTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for UnixTransport {
    fn connect(&self) -> io::Result<Connection> {
        let stream = UnixStream::connect(&self.path)?;
        let (writer, closer) = (stream.try_clone()?, stream.try_clone()?);
        Ok(Connection {
            reader: Box::new(stream),
            writer: Box::new(writer),
            close: Box::new(move || drop(closer.shutdown(Shutdown::Both))),
        })
    }
}
