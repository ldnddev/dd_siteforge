//! Saved revisions. Restore asks before it replaces the open site.

use gpui::{
    ClickEvent, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, div,
    prelude::*, px,
};
use gpui_component::button::Button;

use crate::shell::Shell;

pub(crate) struct HistoryRow {
    pub index: usize,
    pub label: String,
    pub selected: bool,
}

pub(crate) fn history_overlay(
    cx: &Context<Shell>,
    rows: &[HistoryRow],
    confirming: bool,
    selected_label: &str,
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
                shell.dismiss_history();
                shell.refocus(window, cx);
                cx.notify();
            }),
        )
        .child(
            div()
                .id("history-overlay")
                .debug_selector(|| "history-overlay".to_string())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                })
                .w(px(440.0))
                .max_h(px(520.0))
                .p(px(12.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .rounded(px(6.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().child(if confirming {
                    "Replace the open site?"
                } else {
                    "Revision history"
                }))
                .child(div().text_color(secondary).child(if confirming {
                    format!("This overwrites site.json with {selected_label}.")
                } else {
                    "Ctrl+S keeps a snapshot. Restore replaces the open site.".to_string()
                }))
                .when(!confirming, |card| {
                    card.child(
                        div()
                            .id("history-list")
                            .debug_selector(|| "history-list".to_string())
                            .max_h(px(320.0))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .when(rows.is_empty(), |col| {
                                col.child(
                                    div().text_color(secondary).child("No saved revisions yet."),
                                )
                            })
                            .children(rows.iter().map(|row| history_row(cx, row, text, selected))),
                    )
                })
                .child(if confirming {
                    history_actions(
                        cx,
                        "history-replace",
                        "Replace",
                        "history-cancel",
                        "Cancel",
                        |shell| shell.confirm_history_restore(),
                        |shell| shell.cancel_history_confirm(),
                    )
                } else {
                    history_actions(
                        cx,
                        "history-restore",
                        "Restore",
                        "history-close",
                        "Close",
                        |shell| shell.ask_history_restore(),
                        |shell| shell.dismiss_history(),
                    )
                }),
        )
}

fn history_actions(
    cx: &Context<Shell>,
    primary_id: &'static str,
    primary_label: &'static str,
    secondary_id: &'static str,
    secondary_label: &'static str,
    primary: fn(&mut Shell),
    secondary: fn(&mut Shell),
) -> gpui::Div {
    div()
        .flex()
        .gap(px(8.0))
        .child(
            Button::new(primary_id)
                .label(primary_label)
                .debug_selector(move || primary_id.to_string())
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    primary(shell);
                    shell.refocus(window, cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new(secondary_id)
                .label(secondary_label)
                .debug_selector(move || secondary_id.to_string())
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    secondary(shell);
                    shell.refocus(window, cx);
                    cx.notify();
                })),
        )
}

fn history_row(
    cx: &Context<Shell>,
    row: &HistoryRow,
    text: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    let index = row.index;
    div()
        .id(("history-row", index))
        .debug_selector(move || format!("history-row-{index}"))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .when(row.selected, |line| line.bg(selected))
        .child(div().text_color(text).child(row.label.clone()))
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.choose_history_row(index);
            shell.refocus(window, cx);
            cx.notify();
        }))
}
