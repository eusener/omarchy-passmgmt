//! Tudo o que depende do sistema. As telas (`omapasswd-next-ui`) só conhecem
//! as traits daqui e não sabem em que sistema rodam.

mod traits;
pub use traits::*;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub use linux as native;
