use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::surface::choose;
use crate::{Shell, Surface};

const HYPRCTL_WAIT: Duration = Duration::from_millis(500);

pub struct LinuxShell;

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

/// `{"option": "animations:enabled", "int": 1}`, ou `"bool"` nos mais novos. Sem
/// resposta legível, ligadas.
fn parse_animations(json: &str) -> bool {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v["bool"].as_bool().or_else(|| v["int"].as_i64().map(|n| n != 0)).unwrap_or(true)
}

/// A saída de um comando, ou nada se ele falha ou passa do prazo.
fn output(command: &mut Command, wait: Duration) -> Option<String> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    std::io::read_to_string(child.stdout.take()?).ok()
}

/// Numa unit própria: o painel roda numa que leva os filhos junto ao terminar.
fn detached(program: &str, args: &[&str]) -> Result<(), String> {
    let unit = Command::new("systemd-run")
        .args(["--user", "--collect", "--quiet", program])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if unit.is_ok_and(|s| s.success()) {
        return Ok(());
    }
    let mut child =
        Command::new(program).args(args).stdin(Stdio::null()).spawn().map_err(|e| format!("{program}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

impl Shell for LinuxShell {
    fn surface(&self) -> Surface {
        let no_panel = std::env::var("OMAPASSWD_NO_PANEL").ok();
        choose(no_panel.as_deref(), set("WAYLAND_DISPLAY"), set("HYPRLAND_INSTANCE_SIGNATURE"))
    }

    fn animations(&self) -> bool {
        if std::env::var("OMAPASSWD_NO_ANIMATION").as_deref() == Ok("1") {
            return false;
        }
        if !set("HYPRLAND_INSTANCE_SIGNATURE") {
            return true;
        }
        let mut hyprctl = Command::new("hyprctl");
        hyprctl.args(["-j", "getoption", "animations:enabled"]);
        output(&mut hyprctl, HYPRCTL_WAIT).is_none_or(|json| parse_animations(&json))
    }

    fn start_service(&self) {
        let started =
            Command::new("systemctl").args(["--user", "start", "omapasswd.socket"]).stdin(Stdio::null()).spawn();
        match started {
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(e) => eprintln!("omapasswd-next: não consegui iniciar o serviço local: {e}"),
        }
    }

    fn open_current_app(&self) -> Result<(), String> {
        detached("omapasswd-gui", &[])
    }

    fn open_quick(&self) -> Result<(), String> {
        detached("omapasswd", &["quick"])
    }

    fn start_background_app(&self) -> Result<(), String> {
        detached("omapasswd", &["tray"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_animation_option_in_both_formats() {
        assert!(parse_animations(r#"{"option": "animations:enabled", "int": 1, "set": true}"#));
        assert!(!parse_animations(r#"{"option": "animations:enabled", "int": 0}"#));
        assert!(!parse_animations(r#"{"option": "animations:enabled", "bool": false}"#));
        assert!(parse_animations("no such option"));
    }

    #[test]
    fn a_stuck_command_is_abandoned() {
        let start = Instant::now();
        assert_eq!(output(Command::new("sleep").arg("5"), Duration::from_millis(100)), None);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(output(Command::new("echo").arg("oi"), Duration::from_secs(2)).as_deref(), Some("oi\n"));
    }
}
