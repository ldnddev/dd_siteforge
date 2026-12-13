//! Saved sections that insert as independent copies.

use gpui::{
    ClickEvent, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, div,
    prelude::*, px,
};
use gpui_component::button::Button;

use crate::shell::Shell;

pub(crate) struct SectionCopyRow {
    pub index: usize,
    pub name: String,
    pub selected: bool,
}

pub(crate) fn sections_overlay(
    cx: &Context<Shell>,
    rows: &[SectionCopyRow],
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
                shell.dismiss_sections();
                shell.refocus(window, cx);
                cx.notify();
            }),
        )
        .child(
            div()
                .id("sections-overlay")
                .debug_selector(|| "sections-overlay".to_string())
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
                .child(div().child("Saved sections"))
                .child(
                    div()
                        .text_color(secondary)
                        .child("Insert puts an independent copy on this page."),
                )
                .child(
                    div()
                        .id("sections-list")
                        .debug_selector(|| "sections-list".to_string())
                        .max_h(px(320.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .when(rows.is_empty(), |col| {
                            col.child(div().text_color(secondary).child("No saved sections yet."))
                        })
                        .children(rows.iter().map(|row| section_row(cx, row, text, selected))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("section-insert")
                                .label("Insert copy")
                                .debug_selector(|| "section-insert".to_string())
                                .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                    shell.insert_selected_section_copy();
                                    shell.refocus(window, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("sections-close")
                                .label("Close")
                                .debug_selector(|| "sections-close".to_string())
                                .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                    shell.dismiss_sections();
                                    shell.refocus(window, cx);
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

fn section_row(
    cx: &Context<Shell>,
    row: &SectionCopyRow,
    text: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    let index = row.index;
    div()
        .id(("section-row", index))
        .debug_selector(move || format!("section-row-{index}"))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .when(row.selected, |line| line.bg(selected))
        .child(div().text_color(text).child(row.name.clone()))
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.choose_section_row(index);
            shell.refocus(window, cx);
            cx.notify();
        }))
}
