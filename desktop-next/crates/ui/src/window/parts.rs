//! Peças repetidas nas telas da janela.

use std::rc::Rc;

use gpui_kit::base::{ObservedElement, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, FontWeight, Hsla, Pixels, Role, SharedString, Stateful, Window, div, px, svg};

use crate::icons;

pub fn icon(name: &str, size: Pixels, color: Hsla) -> gpui_kit::Svg {
    svg().path(icons::path(name)).size(size).flex_none().text_color(color)
}

/// Um botão só com ícone. O nome vai para a dica e para o leitor de tela.
pub fn icon_button(id: impl Into<ElementId>, name: &str, label: SharedString) -> Button {
    Button::new(id)
        .ghost()
        .icon(Icon::empty().path(icons::path(name)))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// Um cartão com linhas separadas por uma borda.
pub fn card(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
}

pub fn row(first: bool, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py_3()
        .when(!first, |row| row.border_t_1().border_color(cx.theme().border))
}

pub fn heading(id: &'static str, text: SharedString, size: Pixels) -> ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .role(Role::Heading)
        .aria_label(text.clone())
        .text_size(size)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

/// Um texto com nome para o leitor de tela e para os testes.
pub fn label(id: impl Into<ElementId>, text: impl Into<SharedString>) -> ObservedElement<Stateful<Div>> {
    let text = text.into();
    div().id(id).test_support().role(Role::Label).aria_label(text.clone()).child(text)
}

/// O campo ou a tela inteira sem conteúdo.
pub fn empty(id: &'static str, text: SharedString, cx: &App) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .child(label(id, text).text_center().text_color(cx.theme().muted_foreground))
}

type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Poucas escolhas lado a lado, com uma marcada.
pub fn segmented(
    ids: &'static [&'static str],
    labels: Vec<SharedString>,
    chosen: Option<usize>,
    cx: &App,
    pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let pick: Pick = Rc::new(pick);
    div().flex().flex_none().p(px(3.)).gap(px(2.)).rounded(cx.theme().radius).bg(cx.theme().muted).children(
        ids.iter().zip(labels).enumerate().map(|(at, (id, label))| {
            let pick = pick.clone();
            let on = chosen == Some(at);
            Button::new(*id)
                .ghost()
                .label(label)
                .toggled(on)
                .h(px(26.))
                .when(on, |button| button.bg(cx.theme().background).shadow_xs())
                .on_click(move |_, window, cx| pick(at, window, cx))
        }),
    )
}
