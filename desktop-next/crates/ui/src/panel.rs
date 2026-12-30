//! O que os painéis têm em comum: o cartão, a entrada e a saída pela borda da
//! barra, a altura que acompanha o conteúdo e o Tab.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Context, Div, ElementId, FontWeight, KeyDownEvent, Pixels, Role,
    SharedString, Size, Stateful, Window, div, px, size, svg,
};

use crate::icons;
use crate::theme::PANEL_RADIUS;

/// Espaço em volta do cartão, dentro da superfície.
pub const MARGIN: Pixels = px(8.);
pub const SLIDE: Duration = Duration::from_millis(180);

/// Como o cartão aparece na superfície que o sistema deu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    /// Desce da borda de cima, que é a da barra, e volta para ela.
    Drop,
    /// Já no lugar: animações desligadas, ou a janela recriada para ter o foco.
    Still,
    /// Janela comum, que o compositor pode esticar: o cartão fica no centro.
    Modal,
}

pub enum PanelEvent {
    /// O primeiro quadro foi para a tela.
    Drawn,
    /// Não há mais o que mostrar, e a saída já terminou.
    Closed,
    OpenCurrentApp,
}

/// Tamanho da superfície de um cartão, antes de medir o conteúdo.
pub fn surface(card_width: Pixels, card_height: Pixels) -> Size<Pixels> {
    size(card_width + MARGIN * 2., card_height + MARGIN * 2.)
}

pub struct Chrome {
    pub look: Look,
    pub leaving: bool,
    /// Largura pedida para a superfície, que não muda.
    width: Pixels,
    /// Altura do cartão no último quadro.
    height: Rc<Cell<Pixels>>,
    /// Última altura pedida: um compositor que a recusa não é pedido de novo.
    asked: Rc<Cell<Pixels>>,
}

impl Chrome {
    pub fn new(look: Look, width: Pixels) -> Self {
        Self { look, leaving: false, width, height: Rc::new(Cell::new(px(0.))), asked: Rc::new(Cell::new(px(0.))) }
    }

    /// Quanto a saída leva.
    pub fn exit_time(&self) -> Duration {
        if self.look == Look::Drop { SLIDE } else { Duration::ZERO }
    }

    /// Põe o cartão na superfície. `body` traz os atalhos da tela.
    pub fn place(&self, body: Div, card: impl IntoElement + 'static, cx: &App) -> AnyElement {
        let (height, asked, width) = (self.height.clone(), self.asked.clone(), self.width);
        let body = body
            .size_full()
            .p(MARGIN)
            .overflow_hidden()
            .font_family(cx.theme().font_family.clone())
            .text_size(cx.theme().font_size)
            .text_color(cx.theme().foreground)
            .on_children_prepainted(move |bounds, window, _| {
                let Some(card) = bounds.first() else { return };
                height.set(card.size.height);
                // Ainda sem conteúdo, ou num tamanho dado pelo compositor: uma janela
                // lado a lado, por exemplo. Nela, o cartão fica no centro.
                if card.size.height == px(0.) || window.viewport_size().width != width {
                    return;
                }
                let wanted = card.size.height.ceil() + MARGIN * 2.;
                if window.viewport_size().height != wanted && asked.replace(wanted) != wanted {
                    window.resize(size(width, wanted));
                }
            });
        let card = div().w_full().max_w(width - MARGIN * 2.).child(card);
        if self.look == Look::Modal {
            return body.flex().items_center().justify_center().child(card).into_any_element();
        }
        if self.look == Look::Still {
            return body.child(card).into_any_element();
        }
        let (height, leaving) = (self.height.clone(), self.leaving);
        body.child(card.with_animation(if leaving { "rise" } else { "drop" }, Animation::new(SLIDE), move |card, t| {
            let hidden = if leaving { t } else { 1. - t };
            // Antes da primeira medida, fora da vista.
            let height = if height.get() > px(0.) { height.get() } else { px(2000.) };
            card.mt(-(height + MARGIN) * hidden)
        }))
        .into_any_element()
    }
}

/// Chama `f` depois que o quadro atual foi para a tela.
#[cfg(not(test))]
pub fn after_frame<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    cx.on_next_frame(window, f);
}

/// Nas janelas sem tela não há quadros do sistema.
#[cfg(test)]
pub fn after_frame<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    f: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    cx.defer_in(window, f);
}

/// Sem o `Root` da biblioteca, o Tab é por conta do painel.
pub fn cycle_focus(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    if event.keystroke.key != "tab" {
        return;
    }
    if event.keystroke.modifiers.shift {
        window.focus_prev(cx);
    } else {
        window.focus_next(cx);
    }
    cx.stop_propagation();
}

/// O cartão de um painel, com nome para o leitor de tela.
pub fn card(id: impl Into<ElementId>, name: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(name)
        .flex()
        .flex_col()
        .w_full()
        .rounded(PANEL_RADIUS)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
}

/// Ícone, título e explicação de um pedido.
pub fn header(icon: &str, title: SharedString, body: Option<SharedString>, cx: &App) -> Div {
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(cx.theme().radius)
        .bg(cx.theme().muted)
        .child(svg().path(icons::path(icon)).size(px(18.)).text_color(cx.theme().foreground));
    let text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .id("panel-title")
                .test_support()
                .role(Role::Heading)
                .aria_label(title.clone())
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .children(body.map(|body| {
            div()
                .id("panel-body")
                .test_support()
                .role(Role::Label)
                .aria_label(body.clone())
                .text_color(cx.theme().muted_foreground)
                .child(body)
        }));
    div().flex().gap_3().child(tile).child(text)
}

/// Um aviso junto do que o causou.
pub fn notice(id: &'static str, text: SharedString, color: gpui_kit::Hsla) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(text.clone())
        .text_size(px(13.))
        .text_color(color)
        .child(text)
}
