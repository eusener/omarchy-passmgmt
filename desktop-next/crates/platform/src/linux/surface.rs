use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::{
    App, Pixels, Size, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowKind, WindowOptions, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};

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
pub fn panel_options(app_id: &str, size: Size<Pixels>) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds { origin: Default::default(), size })),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(app_id.into()),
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

/// A janela principal. A barra de título é do compositor; onde ele não desenha
/// uma, é da própria janela.
pub fn main_options(title: gpui_kit::SharedString, size: Size<Pixels>, min: Size<Pixels>, cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions { title: Some(title), appears_transparent: true, ..Default::default() }),
        window_bounds: Some(WindowBounds::centered(None, size, cx)),
        window_decorations: Some(WindowDecorations::Server),
        app_id: Some("omapasswd-next".into()),
        window_min_size: Some(min),
        ..Default::default()
    }
}

/// O modal, onde não há layer-shell.
pub fn modal_options(app_id: &str, size: Size<Pixels>, cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::centered(None, size, cx)),
        window_background: WindowBackgroundAppearance::Transparent,
        // Sem a barra de título do gerenciador: o cartão já tem título e botões.
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(app_id.into()),
        // `PopUp`, no X11, foge do gerenciador de janelas e não recebe o teclado.
        kind: WindowKind::Dialog,
        is_resizable: false,
        // A altura acompanha o conteúdo, para mais ou para menos.
        window_min_size: Some(Size { width: size.width, height: px(120.) }),
        ..Default::default()
    }
}

/// Pede para o modal ficar acima das outras janelas. Só o X11 tem esse pedido.
pub fn keep_above(window: &Window) {
    let id = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get(),
        _ => return,
    };
    if let Err(e) = ask_above(id) {
        eprintln!("omapasswd-next: não consegui pôr o painel acima das outras janelas: {e}");
    }
}

fn ask_above(window: u32) -> Result<(), Box<dyn std::error::Error>> {
    const ADD: u32 = 1;
    const FROM_APP: u32 = 1;
    let (x, screen) = x11rb::connect(None)?;
    let state = x.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
    let above = x.intern_atom(false, b"_NET_WM_STATE_ABOVE")?.reply()?.atom;
    let event = ClientMessageEvent::new(32, window, state, [ADD, above, 0, FROM_APP, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    x.send_event(false, x.setup().roots[screen].root, mask, event)?.check()?;
    Ok(())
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
