//! Floating overlays. The shell stays the coordinator and calls these views.
//!
//! Command palette, Find, insert, rename, shrink, expanded markdown, and
//! toasts paint in an absolute layer so the editor footer does not move.

mod command_palette;
mod history;
mod insert_component;
mod media;
mod notifications;
mod sections;

pub(crate) use command_palette::{FindRow, PaletteRow, find_overlay, palette_overlay};
pub(crate) use history::{HistoryRow, history_overlay};
pub(crate) use insert_component::{
    ExpandedField, InsertRow, ShrinkOfferView, delete_page_overlay, expanded_overlay,
    insert_overlay, rename_overlay, shrink_overlay,
};
pub(crate) use media::{MediaRow, media_overlay};
#[cfg(test)]
pub(crate) use notifications::TOAST_TTL;
pub(crate) use notifications::{
    LiveNotice, Notice, StickyAction, StickyKind, prune_expired, push_notice, toast_stack,
};
pub(crate) use sections::{SectionCopyRow, sections_overlay};
