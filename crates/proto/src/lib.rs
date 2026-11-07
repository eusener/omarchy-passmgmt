//! Tipos compartilhados da API HTTP (cliente ↔ servidor) e do IPC local
//! (clientes ↔ daemon). Bytes binários trafegam em base64url sem
//! preenchimento.

pub mod api;
pub mod b64;
pub mod ipc;
