//! Suporte dos testes de integração do daemon. O servidor em processo mora no
//! crate `omapasswd-test-support`, compartilhado com os testes do FFI; aqui
//! fica só o que depende do próprio daemon.

#![allow(dead_code, unused_imports)]

pub mod native;
pub mod panel;

pub use omapasswd_test_support::*;
