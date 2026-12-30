//! Daemon falso: fala o mesmo JSON-RPC, com respostas configuradas por método.

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};

use omapasswd_next_platform::{Connection, Transport};
use serde_json::{Value, json};

#[derive(Default)]
struct Inner {
    up: bool,
    results: HashMap<String, Result<Value, (i64, String)>>,
    /// Métodos que só respondem em `release`.
    held: HashSet<String>,
    waiting: Vec<(String, Value)>,
    calls: Vec<(String, Value)>,
    connections: Vec<UnixStream>,
}

#[derive(Clone, Default)]
pub struct FakeDaemon(Arc<Mutex<Inner>>);

fn write(to: &mut UnixStream, message: &Value) {
    let _ = to.write_all(format!("{message}\n").as_bytes());
}

fn response(inner: &Inner, method: &str, id: &Value) -> Value {
    match inner.results.get(method) {
        Some(Ok(result)) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Some(Err((code, message))) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
        None => json!({ "jsonrpc": "2.0", "id": id, "result": null }),
    }
}

impl FakeDaemon {
    pub fn new() -> Self {
        let daemon = Self::default();
        daemon.lock().up = true;
        daemon
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap()
    }

    pub fn set(&self, method: &str, result: Value) {
        self.lock().results.insert(method.into(), Ok(result));
    }

    pub fn fail(&self, method: &str, code: i64, message: &str) {
        self.lock().results.insert(method.into(), Err((code, message.into())));
    }

    pub fn hold(&self, method: &str) {
        self.lock().held.insert(method.into());
    }

    pub fn release(&self, method: &str) {
        let mut inner = self.lock();
        inner.held.remove(method);
        let (ready, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut inner.waiting).into_iter().partition(|(m, _)| m == method);
        inner.waiting = rest;
        for (method, id) in ready {
            let message = response(&inner, &method, &id);
            inner.connections.iter_mut().for_each(|c| write(c, &message));
        }
    }

    pub fn notify(&self, method: &str, params: Value) {
        let message = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.lock().connections.iter_mut().for_each(|c| write(c, &message));
    }

    /// Derruba as conexões; com `up` falso, recusa as novas.
    pub fn restart(&self, up: bool) {
        let mut inner = self.lock();
        inner.up = up;
        for c in inner.connections.drain(..) {
            let _ = c.shutdown(Shutdown::Both);
        }
    }

    pub fn calls(&self, method: &str) -> Vec<Value> {
        self.lock().calls.iter().filter(|(m, _)| m == method).map(|(_, p)| p.clone()).collect()
    }
}

impl Transport for FakeDaemon {
    fn connect(&self) -> io::Result<Connection> {
        let mut inner = self.lock();
        if !inner.up {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        let (client, server) = UnixStream::pair()?;
        inner.connections.push(server.try_clone()?);
        let daemon = self.clone();
        std::thread::spawn(move || {
            let mut out = server.try_clone().unwrap();
            for line in BufReader::new(server).lines().map_while(Result::ok) {
                let request: Value = serde_json::from_str(&line).unwrap();
                let method = request["method"].as_str().unwrap().to_owned();
                let mut inner = daemon.lock();
                inner.calls.push((method.clone(), request["params"].clone()));
                if inner.held.contains(&method) {
                    inner.waiting.push((method, request["id"].clone()));
                } else {
                    write(&mut out, &response(&inner, &method, &request["id"]));
                }
            }
        });
        let (writer, closer) = (client.try_clone()?, client.try_clone()?);
        Ok(Connection {
            reader: Box::new(client),
            writer: Box::new(writer),
            close: Box::new(move || drop(closer.shutdown(Shutdown::Both))),
        })
    }
}
