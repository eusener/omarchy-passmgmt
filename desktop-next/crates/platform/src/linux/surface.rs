use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::{Pixels, Size, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, px};

use crate::Surface;

/// Só o Hyprland dá o teclado a uma superfície sob demanda quando ela aparece.
/// Nos outros, o painel ficaria à vista sem receber a senha, e o gpui não troca o
/// modo depois de criada a janela: ali o pedido vai para o modal.
///
/// `OMAPASSWD_NO_PANEL=1` força o modal; `=0`, o painel, para medir.
pub fn choose(no_panel: Option<&str>, wayland: bool, hyprland: bool) -> Surface {
    let panel = match no_panel {
        Some("1") => false,
        Some("0") => wayland,
        _ => wayland && hyprland,
    };
    if panel { Surface::Panel } else { Surface::Modal }
}

/// O painel que desce da barra: preso só ao topo, o compositor o centra e o põe
/// abaixo da zona exclusiva da barra, no monitor em foco.
pub fn panel_options(size: Size<Pixels>) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds { origin: Default::default(), size })),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("omapasswd-next".into()),
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "omapasswd-next".into(),
            layer: Layer::Overlay,
            anchor: Anchor::TOP,
            exclusive_zone: Some(px(0.)),
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// O modal, onde não há layer-shell.
pub fn modal_options(size: Size<Pixels>) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds { origin: Default::default(), size })),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("omapasswd-next".into()),
        // Tamanho fixo: é por ele que os compositores lado a lado fazem a janela flutuar.
        kind: WindowKind::PopUp,
        is_resizable: false,
        window_min_size: Some(size),
        ..Default::default()
    }
}

/// Protótipo: SIGUSR1 faz o papel do `prompt_focus` do daemon.
pub fn refocus_signal() -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    if let Err(e) = signal_hook::flag::register(signal_hook::consts::SIGUSR1, flag.clone()) {
        eprintln!("omapasswd-next: SIGUSR1 indisponível: {e}");
    }
    flag
}

pub fn take(flag: &AtomicBool) -> bool {
    flag.swap(false, Ordering::Relaxed)
}

/// Sem sessão gráfica, o gpui abre janelas que ninguém vê e o processo fica
/// preso; é melhor sair dizendo o motivo.
pub fn has_display() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_only_for_hyprland() {
        assert_eq!(choose(None, true, true), Surface::Panel);
        assert_eq!(choose(None, true, false), Surface::Modal, "outro compositor Wayland");
        assert_eq!(choose(None, false, false), Surface::Modal, "X11");
        assert_eq!(choose(Some("1"), true, true), Surface::Modal);
        assert_eq!(choose(Some("0"), true, false), Surface::Panel);
    }
}
