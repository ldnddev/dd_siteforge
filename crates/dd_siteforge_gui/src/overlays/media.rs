//! Media library for `source/images`.

use gpui::{
    ClickEvent, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, div,
    prelude::*, px,
};
use gpui_component::button::Button;

use crate::shell::Shell;

pub(crate) struct MediaRow {
    pub index: usize,
    pub name: String,
    pub detail: String,
    pub selected: bool,
}

pub(crate) fn media_overlay(
    cx: &Context<Shell>,
    rows: &[MediaRow],
    uses: &[String],
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    scrim: gpui::Hsla,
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
            cx.listener(|shell, _: &MouseDownEvent, window, cx| {
                shell.dismiss_media();
                shell.refocus(window, cx);
                cx.notify();
            }),
        )
        .child(
            div()
                .id("media-overlay")
                .debug_selector(|| "media-overlay".to_string())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                })
                .w(px(720.0))
                .h(px(520.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .rounded(px(6.0))
                .flex()
                .flex_row()
                .overflow_hidden()
                .child(media_list(cx, rows, text, secondary, selected))
                .child(media_detail(
                    cx,
                    uses,
                    border,
                    text,
                    secondary,
                    rows.is_empty(),
                )),
        )
}

fn media_list(
    cx: &Context<Shell>,
    rows: &[MediaRow],
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().child("Media library"))
        .child(
            div()
                .text_color(secondary)
                .child("Up/Down: select | Enter: use | Esc: close"),
        )
        .child(
            div()
                .id("media-list")
                .debug_selector(|| "media-list".to_string())
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .when(rows.is_empty(), |col| {
                    col.child(
                        div()
                            .text_color(secondary)
                            .child("No images in source/images yet."),
                    )
                })
                .children(
                    rows.iter()
                        .map(|row| media_row(cx, row, text, secondary, selected)),
                ),
        )
}

fn media_row(
    cx: &Context<Shell>,
    row: &MediaRow,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    let index = row.index;
    div()
        .id(("media-row", index))
        .debug_selector(move || format!("media-row-{index}"))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .when(row.selected, |line| line.bg(selected))
        .child(div().text_color(text).child(row.name.clone()))
        .child(div().text_color(secondary).child(row.detail.clone()))
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.choose_media_row(index);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

fn media_detail(
    cx: &Context<Shell>,
    uses: &[String],
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    empty: bool,
) -> impl IntoElement {
    div()
        .id("media-detail")
        .debug_selector(|| "media-detail".to_string())
        .w(px(280.0))
        .h_full()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .border_l_1()
        .border_color(border)
        .overflow_y_scroll()
        .child(div().text_color(secondary).child("Where it is used"))
        .when(empty, |col| {
            col.child(div().text_color(secondary).child("Nothing to show."))
        })
        .when(!empty && uses.is_empty(), |col| {
            col.child(div().text_color(text).child("Not used yet."))
        })
        .children(
            uses.iter()
                .map(|place| div().text_color(text).child(place.clone())),
        )
        .child(
            div()
                .text_color(secondary)
                .child("Replace keeps the file name, so every use stays pointed at it."),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    Button::new("media-use")
                        .label("Use")
                        .debug_selector(|| "media-use".to_string())
                        .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                            shell.use_selected_media();
                            shell.refocus(window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("media-replace")
                        .label("Replace…")
                        .debug_selector(|| "media-replace".to_string())
                        .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                            shell.replace_selected_media();
                            shell.portal_media_replace(cx);
                            shell.refocus(window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("media-close")
                        .label("Close")
                        .debug_selector(|| "media-close".to_string())
                        .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                            shell.dismiss_media();
                            shell.refocus(window, cx);
                            cx.notify();
                        })),
                ),
        )
}
