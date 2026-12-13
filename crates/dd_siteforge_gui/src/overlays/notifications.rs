//! Bottom-right notices. Routine text expires. Undo, Retry, and Reveal stay.

use std::time::{Duration, Instant};

use gpui::{ClickEvent, Context, ParentElement, Styled, div, prelude::*, px};
use gpui_component::button::Button;

use crate::publish;
use crate::shell::Shell;

pub(crate) const TOAST_TTL: Duration = Duration::from_secs(5);
const TOAST_CAP: usize = 5;

#[derive(Clone, Debug)]
pub(crate) enum Notice {
    Text(String),
    ExportRun(publish::ExportRunCard),
}

#[derive(Clone, Debug)]
pub(crate) struct LiveNotice {
    pub notice: Notice,
    pub born: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StickyKind {
    Undo,
    Retry,
    Reveal,
    OpenBrowser,
}

pub(crate) struct StickyAction {
    pub selector: &'static str,
    pub button: &'static str,
    pub label: &'static str,
    pub detail: String,
    pub kind: StickyKind,
}

fn holds(toast: &LiveNotice) -> bool {
    matches!(toast.notice, Notice::ExportRun(_))
}

pub(crate) fn push_notice(toasts: &mut Vec<LiveNotice>, notice: Notice) {
    toasts.push(LiveNotice {
        notice,
        born: Instant::now(),
    });
    while toasts.len() > TOAST_CAP {
        let Some(index) = toasts.iter().position(|toast| !holds(toast)) else {
            break;
        };
        toasts.remove(index);
    }
}

/// Drop routine notices older than [`TOAST_TTL`]. Export progress stays.
pub(crate) fn prune_expired(toasts: &mut Vec<LiveNotice>, now: Instant) -> bool {
    let before = toasts.len();
    toasts.retain(|toast| {
        holds(toast) || now.checked_duration_since(toast.born).unwrap_or_default() < TOAST_TTL
    });
    toasts.len() != before
}

pub(crate) fn toast_stack(
    cx: &Context<Shell>,
    toasts: &[LiveNotice],
    sticky: &[StickyAction],
    preview_note: &str,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .debug_selector(|| "toast-stack".to_string())
        .absolute()
        .bottom(px(48.0))
        .right(px(16.0))
        .w(px(360.0))
        .flex()
        .flex_col()
        .items_end()
        .gap(px(8.0))
        .children(
            toasts
                .iter()
                .map(|toast| notice_card(toast, panel, border, text)),
        )
        .children(
            sticky
                .iter()
                .map(|action| sticky_card(cx, action, panel, border, secondary)),
        )
        .when(!preview_note.is_empty(), |col| {
            col.child(card(panel, border).child(preview_note.to_string()))
        })
}

fn card(panel: gpui::Hsla, border: gpui::Hsla) -> gpui::Div {
    div()
        .w(px(320.0))
        .px(px(12.0))
        .py(px(8.0))
        .bg(panel)
        .border_1()
        .border_color(border)
        .rounded(px(4.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
}

fn notice_card(
    toast: &LiveNotice,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
) -> gpui::Div {
    match &toast.notice {
        Notice::Text(body) => card(panel, border).text_color(text).child(body.clone()),
        Notice::ExportRun(run) => card(panel, border)
            .w(px(run.width_px))
            .child(run.title)
            .child(run.sentence.clone())
            .child(div().h(px(4.0)).w_full().child(run.bar)),
    }
}

fn sticky_card(
    cx: &Context<Shell>,
    action: &StickyAction,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    let kind = action.kind;
    let selector = action.selector;
    card(panel, border)
        .child(div().text_color(secondary).child(action.detail.clone()))
        .child(
            Button::new(action.button)
                .label(action.label)
                .debug_selector(move || selector.to_string())
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    match kind {
                        StickyKind::Undo => shell.undo_delete_toast(),
                        StickyKind::Retry => shell.retry_save(),
                        StickyKind::Reveal => shell.reveal_export(cx),
                        StickyKind::OpenBrowser => shell.open_browser_fallback(),
                    }
                    shell.refocus(window, cx);
                    cx.notify();
                })),
        )
}
