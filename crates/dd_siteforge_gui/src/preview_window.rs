//! Companion preview window. The page itself opens in the default browser.
//! Refresh is the button and F5. Ctrl+R stays redo in the main window.

use gpui::{
    App, ClipboardItem, Context, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent,
    ParentElement, Render, Styled, Window, div, prelude::*, px,
};
use gpui_component::button::Button;

use crate::publish::PreviewWidth;
use crate::shell::{Shell, chord};
use crate::windows;

pub struct PreviewPane {
    shell: Entity<Shell>,
    focus: FocusHandle,
}

impl PreviewPane {
    fn new(shell: Entity<Shell>, focus: FocusHandle) -> Self {
        Self { shell, focus }
    }
}

impl Focusable for PreviewPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PreviewPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (chrome, base, text, secondary, border) = {
            let shell = self.shell.read(cx);
            let (base, text, secondary, border) = shell.preview_colors();
            (shell.preview_chrome(), base, text, secondary, border)
        };
        let title = windows::preview_title(&chrome.site_name);
        window.set_window_title(&title);
        let follow = if chrome.follow {
            "Follow editor on"
        } else {
            "Follow editor"
        };
        let url = chrome.url.clone();
        div()
            .id("preview-window")
            .debug_selector(|| "preview-window".to_string())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|pane, event: &KeyDownEvent, _, cx| {
                if chord(event) == "f5" {
                    pane.shell.update(cx, |shell, cx| {
                        shell.refresh_preview();
                        cx.notify();
                    });
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .p(px(16.0))
            .gap(px(8.0))
            .bg(base)
            .text_color(text)
            .border_1()
            .border_color(border)
            .child(div().child(title))
            .child(
                div()
                    .id("preview-url")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_grow(1.0)
                            .text_color(secondary)
                            .child(url.clone()),
                    )
                    .child(
                        Button::new("preview-open")
                            .label("Open in browser")
                            .debug_selector(|| "preview-open".to_string())
                            .on_click(cx.listener(|pane, _: &gpui::ClickEvent, _, cx| {
                                pane.shell.update(cx, |shell, cx| {
                                    shell.open_current_preview();
                                    cx.notify();
                                });
                            })),
                    )
                    .child(
                        Button::new("preview-copy")
                            .label("Copy URL")
                            .debug_selector(|| "preview-copy".to_string())
                            .on_click({
                                let url = url.clone();
                                cx.listener(move |_pane, _: &gpui::ClickEvent, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                                    cx.notify();
                                })
                            }),
                    ),
            )
            .child(div().id("preview-state").child(chrome.status))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(width_button(PreviewWidth::Desktop, chrome.width, cx))
                    .child(width_button(PreviewWidth::Tablet, chrome.width, cx))
                    .child(width_button(PreviewWidth::Mobile, chrome.width, cx)),
            )
            .child(
                Button::new("follow-editor")
                    .label(follow)
                    .on_click(cx.listener(|pane, _: &gpui::ClickEvent, _, cx| {
                        pane.shell.update(cx, |shell, cx| {
                            shell.toggle_follow();
                            cx.notify();
                        });
                    })),
            )
            .child(
                Button::new("preview-refresh")
                    .label("Refresh")
                    .debug_selector(|| "preview-refresh".to_string())
                    .on_click(cx.listener(|pane, _: &gpui::ClickEvent, _, cx| {
                        pane.shell.update(cx, |shell, cx| {
                            shell.refresh_preview();
                            cx.notify();
                        });
                    })),
            )
            .child(div().child(windows::preview_hint()))
    }
}

fn width_button(
    width: PreviewWidth,
    current: PreviewWidth,
    cx: &mut Context<PreviewPane>,
) -> impl IntoElement {
    let id = match width {
        PreviewWidth::Desktop => "preview-desktop",
        PreviewWidth::Tablet => "preview-tablet",
        PreviewWidth::Mobile => "preview-mobile",
    };
    let label = if width == current {
        format!("{} \u{00B7} {}", width.label(), width.px())
    } else {
        width.label().to_string()
    };
    Button::new(id)
        .label(label)
        .debug_selector(|| id.to_string())
        .on_click(cx.listener(move |pane, _: &gpui::ClickEvent, _, cx| {
            pane.shell.update(cx, |shell, cx| {
                shell.set_preview_width(width);
                cx.notify();
            });
        }))
}

pub fn open(shell: Entity<Shell>, cx: &mut App) -> bool {
    let title = shell.read(cx).preview_window_title();
    let opened = cx.open_window(
        windows::preview_window_options(cx, &title),
        move |window, cx| {
            let view = cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                PreviewPane::new(shell, focus)
            });
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        },
    );
    opened.is_ok()
}
