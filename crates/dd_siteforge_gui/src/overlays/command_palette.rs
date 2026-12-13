//! Centered command palette and Find in site.

use gpui::{
    ClickEvent, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, div,
    prelude::*, px,
};

use crate::shell::Shell;

pub(crate) struct PaletteRow {
    pub index: usize,
    pub title: &'static str,
    pub kbd: &'static str,
    pub detail: String,
    pub selected: bool,
    pub spinning: bool,
    pub glyph: &'static str,
}

pub(crate) struct FindRow {
    pub index: usize,
    pub label: String,
    pub selected: bool,
}

pub(crate) fn palette_overlay(
    cx: &Context<Shell>,
    query: &str,
    rows: &[PaletteRow],
    show_fix: bool,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let query = if query.is_empty() {
        "Run a command…".to_string()
    } else {
        query.to_string()
    };
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.dismiss_palette();
            shell.refocus(window, cx);
        },
        div()
            .id("command-palette")
            .debug_selector(|| "command-palette".to_string())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .w(px(560.0))
            .max_h(px(520.0))
            .p(px(12.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .overflow_y_scroll()
            .child(div().child("Command palette"))
            .child(
                div()
                    .text_color(secondary)
                    .child("Type to filter | Up/Down: select | Enter: run | Esc: cancel"),
            )
            .child(div().text_color(text).child(query))
            .children(
                rows.iter()
                    .map(|row| palette_row(cx, row, text, secondary, selected)),
            )
            .when(rows.is_empty(), |col| {
                col.child(div().text_color(secondary).child("No command selected."))
            })
            .when(show_fix, |col| {
                col.child(
                    gpui_component::button::Button::new("fix-wcag")
                        .label("Fix in dd_wcag")
                        .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                            shell.fix_brand();
                            shell.refocus(window, cx);
                            cx.notify();
                        })),
                )
            }),
    )
}

fn palette_row(
    cx: &Context<Shell>,
    row: &PaletteRow,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    let index = row.index;
    let selector = if row.title == "Find in site" {
        "palette-find"
    } else {
        "palette-row"
    };
    div()
        .id(("palette-row", index))
        .debug_selector(move || {
            if selector == "palette-find" {
                "palette-find".to_string()
            } else {
                format!("palette-row-{index}")
            }
        })
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .when(row.selected, |line| line.bg(selected))
        .child(div().text_color(text).child(row.title.to_string()))
        .child(div().text_color(secondary).child(row.kbd.to_string()))
        .child(
            div()
                .flex_1()
                .text_color(secondary)
                .child(row.detail.clone()),
        )
        .when(row.spinning, |line| line.child(row.glyph.to_string()))
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.choose_palette_row(index);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

pub(crate) fn find_overlay(
    cx: &Context<Shell>,
    query: &str,
    rows: &[FindRow],
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let shown = if query.is_empty() {
        "Find in site…".to_string()
    } else {
        query.to_string()
    };
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.dismiss_find();
            shell.refocus(window, cx);
        },
        div()
            .id("find-overlay")
            .debug_selector(|| "find-overlay".to_string())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .w(px(560.0))
            .max_h(px(520.0))
            .p(px(12.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .overflow_y_scroll()
            .child(div().child("Find in site"))
            .child(
                div()
                    .text_color(secondary)
                    .child("Type to search | Up/Down: select | Enter: jump | Esc: cancel"),
            )
            .child(div().text_color(text).child(shown))
            .children(rows.iter().map(|row| find_row(cx, row, text, selected)))
            .when(rows.is_empty(), |col| {
                col.child(div().text_color(secondary).child("No matches."))
            }),
    )
}

fn find_row(
    cx: &Context<Shell>,
    row: &FindRow,
    text: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    let index = row.index;
    div()
        .id(("find-row", index))
        .debug_selector(move || format!("find-row-{index}"))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .when(row.selected, |line| line.bg(selected))
        .text_color(text)
        .child(row.label.clone())
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.choose_find_row(index);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

fn centered(
    cx: &Context<Shell>,
    scrim: gpui::Hsla,
    dismiss: impl Fn(&mut Shell, &mut gpui::Window, &mut Context<Shell>) + 'static,
    card: impl gpui::IntoElement,
) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(scrim)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |shell, _: &MouseDownEvent, window, cx| {
                dismiss(shell, window, cx);
                cx.notify();
            }),
        )
        .child(card)
}
