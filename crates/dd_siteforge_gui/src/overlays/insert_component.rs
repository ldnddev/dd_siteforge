//! Insert list, page rename, image shrink, and the expanded markdown surface.

use gpui::{
    ClickEvent, Context, IntoElement, MouseButton, MouseDownEvent, ObjectFit, ParentElement,
    Styled, StyledImage, div, img, prelude::*, px,
};
use gpui_component::button::Button;

use crate::shell::Shell;
use dd_siteforge_core::controls::MarkdownInsert;

pub(crate) struct InsertRow {
    pub index: usize,
    pub group: &'static str,
    pub label: &'static str,
    pub selected: bool,
}

#[derive(Clone)]
pub(crate) struct ShrinkOfferView {
    pub path: std::path::PathBuf,
    pub long_edge: u32,
}

#[derive(Clone)]
pub(crate) struct ExpandedField {
    pub id: String,
    pub label: String,
    pub value: String,
}

pub(crate) fn insert_overlay(
    cx: &Context<Shell>,
    query: &str,
    rows: &[InsertRow],
    footer: &str,
    preview_label: &str,
    preview: &[&str],
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let shown = if query.is_empty() {
        "Type to filter".to_string()
    } else {
        query.to_string()
    };
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.dismiss_insert();
            shell.refocus(window, cx);
        },
        div()
            .id("insert-overlay")
            .debug_selector(|| "insert-overlay".to_string())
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
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().child("Insert block…"))
                    .child(
                        div().text_color(secondary).child(
                            "Type to filter | Up/Down: select | Enter: insert | Esc: cancel",
                        ),
                    )
                    .child(div().text_color(text).child(shown))
                    .child(
                        div()
                            .id("insert-list")
                            .debug_selector(|| "insert-list".to_string())
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .children(
                                rows.iter()
                                    .map(|row| insert_row(cx, row, text, secondary, selected)),
                            ),
                    )
                    .child(div().text_color(secondary).child(footer.to_string())),
            )
            .child(library_preview(
                preview_label,
                preview,
                border,
                text,
                secondary,
            )),
    )
}

fn library_preview(
    label: &str,
    preview: &[&str],
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
) -> impl IntoElement {
    div()
        .id("insert-preview")
        .debug_selector(|| "insert-preview".to_string())
        .w(px(248.0))
        .h_full()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .border_l_1()
        .border_color(border)
        .overflow_y_scroll()
        .child(div().text_color(secondary).child("Preview"))
        .when(!label.is_empty(), |col| {
            col.child(div().text_color(text).child(label.to_string()))
        })
        .children(
            preview
                .iter()
                .map(|line| div().text_color(secondary).child((*line).to_string())),
        )
        .when(preview.is_empty(), |col| {
            col.child(
                div()
                    .text_color(secondary)
                    .child("Nothing matches this filter."),
            )
        })
}

fn insert_row(
    cx: &Context<Shell>,
    row: &InsertRow,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
) -> impl IntoElement {
    let index = row.index;
    div()
        .id(("insert-row", index))
        .debug_selector(move || format!("insert-row-{index}"))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .when(row.selected, |line| line.bg(selected))
        .child(div().w(px(88.0)).text_color(secondary).child(row.group))
        .child(div().text_color(text).child(row.label))
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.choose_insert_row(index);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

pub(crate) fn rename_overlay(
    cx: &Context<Shell>,
    title: &str,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    border_active: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    input: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.cancel_rename();
            shell.refocus(window, cx);
        },
        div()
            .id("rename-overlay")
            .debug_selector(|| "rename-overlay".to_string())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .w(px(440.0))
            .p(px(16.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().child("Rename page. Edit and press Enter."))
            .child(
                div()
                    .id("rename-field")
                    .debug_selector(|| "rename-field".to_string())
                    .px(px(8.0))
                    .py(px(6.0))
                    .bg(input)
                    .border_1()
                    .border_color(border_active)
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .child(div().text_color(text).child(title.to_string()))
                    .child(div().ml(px(1.0)).w(px(1.0)).h(px(16.0)).bg(text)),
            )
            .child(
                div()
                    .text_color(secondary)
                    .child("Enter confirms · Esc cancels"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("rename-cancel")
                            .label("Cancel")
                            .debug_selector(|| "rename-cancel".to_string())
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.cancel_rename();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("rename-confirm")
                            .label("Rename")
                            .debug_selector(|| "rename-confirm".to_string())
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.confirm_rename();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    ),
            ),
    )
}

pub(crate) fn delete_page_overlay(
    cx: &Context<Shell>,
    heading: &str,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let heading = heading.to_string();
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.cancel_page_delete();
            shell.refocus(window, cx);
        },
        div()
            .id("page-delete-overlay")
            .debug_selector(|| "page-delete-overlay".to_string())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .w(px(440.0))
            .p(px(16.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().text_color(text).child(heading))
            .child(
                div()
                    .text_color(secondary)
                    .child("Enter deletes · Esc cancels. Ctrl+Z restores the page."),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("page-delete-cancel")
                            .label("Cancel")
                            .debug_selector(|| "page-delete-cancel".to_string())
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.cancel_page_delete();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("page-delete-confirm")
                            .label("Delete")
                            .debug_selector(|| "page-delete-confirm".to_string())
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.confirm_page_delete();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    ),
            ),
    )
}

pub(crate) fn shrink_overlay(
    cx: &Context<Shell>,
    offer: &ShrinkOfferView,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let edge = offer.long_edge;
    let path = offer.path.clone();
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.cancel_shrink();
            shell.refocus(window, cx);
        },
        div()
            .id("shrink-overlay")
            .debug_selector(|| "shrink-overlay".to_string())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .w(px(440.0))
            .p(px(16.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().child(format!("This image is {edge} px on the long edge.")))
            .child(
                img(path)
                    .id("shrink-thumb")
                    .debug_selector(|| "shrink-thumb".to_string())
                    .w(px(120.0))
                    .h(px(72.0))
                    .object_fit(ObjectFit::Contain)
                    .with_fallback(|| {
                        div()
                            .w(px(120.0))
                            .h(px(72.0))
                            .child("Thumbnail")
                            .into_any_element()
                    }),
            )
            .child(div().text_color(secondary).child("Copy as-is"))
            .child(div().text_color(secondary).child("Shrink to 2560"))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("shrink-keep")
                            .debug_selector(|| "shrink-keep".to_string())
                            .px(px(10.0))
                            .py(px(6.0))
                            .border_1()
                            .border_color(border)
                            .rounded(px(4.0))
                            .text_color(text)
                            .child("Keep original")
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.keep_original_image();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("shrink-resize")
                            .debug_selector(|| "shrink-resize".to_string())
                            .px(px(10.0))
                            .py(px(6.0))
                            .border_1()
                            .border_color(border)
                            .rounded(px(4.0))
                            .text_color(text)
                            .child("Resize")
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.resize_offered_image();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    ),
            ),
    )
}

pub(crate) fn expanded_overlay(
    cx: &Context<Shell>,
    field: &ExpandedField,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
    input: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let id = field.id.clone();
    centered(
        cx,
        scrim,
        |shell, window, cx| {
            shell.close_expanded_markdown();
            shell.refocus(window, cx);
        },
        div()
            .id("markdown-overlay")
            .debug_selector(|| "markdown-overlay".to_string())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            .w(px(720.0))
            .max_h(px(560.0))
            .p(px(16.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().child(field.label.clone()))
            .child(
                div()
                    .text_color(secondary)
                    .child("Ctrl+E or Close returns to the inspector"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(markdown_button(cx, &id, "md-h2", "H2", MarkdownInsert::H2))
                    .child(markdown_button(cx, &id, "md-b", "B", MarkdownInsert::Bold))
                    .child(markdown_button(
                        cx,
                        &id,
                        "md-i",
                        "I",
                        MarkdownInsert::Italic,
                    ))
                    .child(markdown_button(
                        cx,
                        &id,
                        "md-link",
                        "Link",
                        MarkdownInsert::Link,
                    ))
                    .child(markdown_button(
                        cx,
                        &id,
                        "md-list",
                        "List",
                        MarkdownInsert::List,
                    )),
            )
            .child(
                div()
                    .id("markdown-body")
                    .debug_selector(|| "markdown-body".to_string())
                    .w_full()
                    .min_h(px(240.0))
                    .p(px(8.0))
                    .bg(input)
                    .border_1()
                    .border_color(border)
                    .rounded(px(4.0))
                    .text_color(text)
                    .whitespace_normal()
                    .child(field.value.clone()),
            )
            .child(
                Button::new("markdown-close")
                    .label("Close")
                    .debug_selector(|| "markdown-close".to_string())
                    .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                        shell.close_expanded_markdown();
                        shell.refocus(window, cx);
                        cx.notify();
                    })),
            ),
    )
}

fn markdown_button(
    cx: &Context<Shell>,
    field_id: &str,
    button_id: &'static str,
    label: &'static str,
    insert: MarkdownInsert,
) -> impl IntoElement {
    let field_id = field_id.to_string();
    div()
        .id(button_id)
        .px(px(8.0))
        .py(px(4.0))
        .border_1()
        .rounded(px(4.0))
        .child(label)
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.apply_markdown_button(&field_id, insert);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

fn centered(
    cx: &Context<Shell>,
    scrim: gpui::Hsla,
    dismiss: impl Fn(&mut Shell, &mut gpui::Window, &mut Context<Shell>) + 'static,
    card: impl IntoElement,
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
