//! Headless GUI editor. The window calls this; tests do too.
//!
//! Drafts are `EditFormState` values. A valid draft commits through
//! `apply_edit_form_to_component`. An invalid draft stays on its node.
//! Structural edits are live: they snapshot the site, then Ctrl+Z restores it.

use std::collections::BTreeMap;

use crate::component_kind::{ComponentKind, InsertRegion};
use crate::controls::{MarkdownInsert, apply_markdown_insert};
use crate::cursor::{self, Cursor};
use crate::editform::{EditFormState, FieldKind, SubChange, SubStep};
use crate::edits;
use crate::history::GuiUndoHistory;
use crate::model::{Site, slug_from_title};

#[derive(Clone, Debug)]
struct DrillFrame {
    parent: EditFormState,
    field_id: String,
    item_idx: usize,
    /// Item as it was before the drill, so Esc can put it back.
    original: EditFormState,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub state: EditFormState,
    pub cursor: Cursor,
    drill: Vec<DrillFrame>,
    /// Field ids that failed the last explicit commit.
    pub invalid: Vec<String>,
    /// One previous value for the field last typed in. Ctrl+Z uses it first.
    text_undo: Option<(String, String)>,
    pub expanded: bool,
    /// Character index in the focused text, URL, or textarea value.
    caret: usize,
    /// Anchor of a range selection. Equal to the caret when the range is empty.
    selection: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Commit {
    Applied,
    /// "{label} is required." The draft stays and the checkpoint must not run.
    Blocked(String),
    /// Drilled item written back to its parent. The site is unchanged.
    ItemSaved,
    Failed(String),
}

#[derive(Clone)]
pub struct GuiEdit {
    history: GuiUndoHistory,
    drafts: BTreeMap<String, Draft>,
    active: Option<String>,
    pub last_insert: Option<ComponentKind>,
    /// Set after a delete so the toast can offer Undo.
    pub delete_toast: Option<String>,
}

impl Default for GuiEdit {
    fn default() -> Self {
        Self::new()
    }
}

impl GuiEdit {
    pub fn new() -> Self {
        Self {
            history: GuiUndoHistory::new(),
            drafts: BTreeMap::new(),
            active: None,
            last_insert: None,
            delete_toast: None,
        }
    }

    pub fn undo_len(&self) -> usize {
        self.history.undo_len()
    }

    pub fn redo_len(&self) -> usize {
        self.history.redo_len()
    }

    pub fn active_key(&self) -> Option<&str> {
        self.active.as_deref()
    }

    pub fn active(&self) -> Option<&Draft> {
        self.active.as_ref().and_then(|key| self.drafts.get(key))
    }

    pub fn draft(&self, key: &str) -> Option<&Draft> {
        self.drafts.get(key)
    }

    pub fn invalid_keys(&self) -> impl Iterator<Item = &str> {
        self.drafts.iter().filter_map(|(key, draft)| {
            if draft.invalid.is_empty() {
                None
            } else {
                Some(key.as_str())
            }
        })
    }

    pub fn has_invalid(&self) -> bool {
        self.drafts.values().any(|draft| !draft.invalid.is_empty())
    }

    pub fn activate(&mut self, key: impl Into<String>) -> bool {
        let key = key.into();
        if self.drafts.contains_key(&key) {
            self.active = Some(key);
            true
        } else {
            false
        }
    }

    pub fn drilled_index(&self) -> Option<usize> {
        self.active()?.drill.last().map(|frame| frame.item_idx)
    }

    pub fn back_label(&self) -> Option<String> {
        let draft = self.active()?;
        let frame = draft.drill.last()?;
        let label = frame
            .parent
            .form
            .fields
            .iter()
            .find(|field| field.id == frame.field_id)
            .map(|field| field.label)
            .unwrap_or("Item");
        Some(format!(
            "‹ {label} · {} · Ctrl+S · Esc",
            frame.parent.form.title
        ))
    }

    pub fn open(&mut self, key: impl Into<String>, cursor: Cursor, fresh: EditFormState) {
        let key = key.into();
        let created = !self.drafts.contains_key(&key);
        self.drafts.entry(key.clone()).or_insert(Draft {
            state: fresh,
            cursor,
            drill: Vec::new(),
            invalid: Vec::new(),
            text_undo: None,
            expanded: false,
            caret: 0,
            selection: None,
        });
        self.active = Some(key);
        if created {
            if let Some(draft) = self.active_mut() {
                snap_caret_to_end(draft);
            }
        }
    }

    pub fn select_item(&mut self, index: usize) {
        let Some(draft) = self.active_mut() else {
            return;
        };
        let Some(id) = focused_subform_id(&draft.state) else {
            return;
        };
        draft.state.selected_sub_item.insert(id, index);
    }

    pub fn focus_field(&mut self, id: &str) -> bool {
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let Some(index) = draft
            .state
            .form
            .fields
            .iter()
            .position(|field| field.id == id)
        else {
            return false;
        };
        let already = draft.state.focused_field == index;
        draft.state.focused_field = index;
        if !already {
            snap_caret_to_end(draft);
        }
        true
    }

    pub fn focused_id(&self) -> Option<&str> {
        self.active()?.state.focused().map(|field| field.id)
    }

    pub fn caret(&self) -> usize {
        self.active().map(|draft| draft.caret).unwrap_or(0)
    }

    pub fn set_field(&mut self, id: &str, value: impl Into<String>) -> bool {
        let value = value.into();
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let previous = draft.state.get(id).to_string();
        if previous == value {
            return true;
        }
        let focused_here = draft.state.focused().is_some_and(|field| field.id == id);
        draft.text_undo = Some((id.to_string(), previous));
        draft.state.set(id, value);
        draft.invalid.retain(|existing| existing != id);
        if focused_here {
            let len = draft.state.get(id).chars().count();
            draft.caret = draft.caret.min(len);
            draft.selection = None;
        }
        true
    }

    pub fn type_char(&mut self, ch: char) -> bool {
        self.insert_at_caret(&ch.to_string())
    }

    /// Insert a clipboard or bracketed paste at the caret in one undo step.
    /// A textarea keeps newlines. A single-line field collapses them.
    pub fn paste_text(&mut self, raw: &str) -> bool {
        let text = crate::paste::sanitize_paste(raw, self.focused_is_textarea());
        if text.is_empty() {
            return false;
        }
        self.insert_at_caret(&text)
    }

    fn insert_at_caret(&mut self, text: &str) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let current = self
            .active()
            .map(|draft| draft.state.get(&id).to_string())
            .unwrap_or_default();
        let len = current.chars().count();
        let caret = self.caret().min(len);
        let (start, end) = self.selection().unwrap_or((caret, caret));
        if start == end && text.is_empty() {
            return false;
        }
        let (next, new_caret) = splice_range(&current, start, end, text);
        if !self.set_field(&id, next) {
            return false;
        }
        if let Some(draft) = self.active_mut() {
            draft.caret = new_caret;
            draft.selection = None;
        }
        true
    }

    pub fn backspace_field(&mut self) -> bool {
        if self.selection().is_some() {
            return self.insert_at_caret("");
        }
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let current = self
            .active()
            .map(|draft| draft.state.get(&id).to_string())
            .unwrap_or_default();
        let caret = self.caret().min(current.chars().count());
        if caret == 0 {
            return true;
        }
        let (next, new_caret) = splice_range(&current, caret - 1, caret, "");
        if !self.set_field(&id, next) {
            return false;
        }
        if let Some(draft) = self.active_mut() {
            draft.caret = new_caret;
        }
        true
    }

    pub fn delete_forward(&mut self) -> bool {
        if self.selection().is_some() {
            return self.insert_at_caret("");
        }
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let current = self
            .active()
            .map(|draft| draft.state.get(&id).to_string())
            .unwrap_or_default();
        let len = current.chars().count();
        let caret = self.caret().min(len);
        if caret >= len {
            return true;
        }
        let (next, new_caret) = splice_range(&current, caret, caret + 1, "");
        if !self.set_field(&id, next) {
            return false;
        }
        if let Some(draft) = self.active_mut() {
            draft.caret = new_caret;
        }
        true
    }

    /// Highlighted range, when the anchor and the caret differ.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let draft = self.active()?;
        selection_range(draft.selection, draft.caret)
    }

    pub fn selected_text(&self) -> Option<String> {
        let (from, to) = self.selection()?;
        let id = self.focused_text_id()?;
        let current = self.active()?.state.get(&id);
        Some(current.chars().skip(from).take(to - from).collect())
    }

    /// Move the caret to `index` and drop the highlight.
    pub fn place_caret(&mut self, index: usize) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let len = self
            .active()
            .map(|draft| draft.state.get(&id).chars().count())
            .unwrap_or(0);
        let Some(draft) = self.active_mut() else {
            return false;
        };
        draft.caret = index.min(len);
        draft.selection = None;
        true
    }

    /// Grow the highlight from the current anchor to `index`.
    pub fn extend_selection_to(&mut self, index: usize) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let len = self
            .active()
            .map(|draft| draft.state.get(&id).chars().count())
            .unwrap_or(0);
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let caret = draft.caret.min(len);
        if draft.selection.is_none() {
            draft.selection = Some(caret);
        }
        draft.caret = index.min(len);
        true
    }

    /// Remember the caret as a drag anchor. An empty range stays unpainted.
    pub fn arm_selection(&mut self) -> bool {
        if self.focused_text_id().is_none() {
            return false;
        }
        let Some(draft) = self.active_mut() else {
            return false;
        };
        draft.selection = Some(draft.caret);
        true
    }

    pub fn select_all(&mut self) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let len = self
            .active()
            .map(|draft| draft.state.get(&id).chars().count())
            .unwrap_or(0);
        let Some(draft) = self.active_mut() else {
            return false;
        };
        draft.selection = Some(0);
        draft.caret = len;
        true
    }

    pub fn select_word_at(&mut self, index: usize) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let current = self
            .active()
            .map(|draft| draft.state.get(&id).to_string())
            .unwrap_or_default();
        let (start, end) = word_bounds_at(&current, index);
        let Some(draft) = self.active_mut() else {
            return false;
        };
        draft.selection = Some(start);
        draft.caret = end.min(current.chars().count());
        true
    }

    /// Left or right. A highlight collapses to its start or end.
    pub fn nudge_caret(&mut self, delta: isize) -> bool {
        if let Some((from, to)) = self.selection() {
            return self.place_caret(if delta < 0 { from } else { to });
        }
        self.move_caret(delta)
    }

    /// Ctrl+Left / Ctrl+Right. `extend` keeps a Shift highlight.
    pub fn move_word(&mut self, forward: bool, extend: bool) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let current = self
            .active()
            .map(|draft| draft.state.get(&id).to_string())
            .unwrap_or_default();
        let dest = if forward {
            word_right(&current, self.caret())
        } else {
            word_left(&current, self.caret())
        };
        if extend {
            self.extend_selection_to(dest)
        } else {
            self.place_caret(dest)
        }
    }

    /// Ctrl+Backspace. Deletes the highlight, or the word before the caret.
    pub fn delete_word_backward(&mut self) -> bool {
        if self.selection().is_some() {
            return self.insert_at_caret("");
        }
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let current = self
            .active()
            .map(|draft| draft.state.get(&id).to_string())
            .unwrap_or_default();
        let caret = self.caret().min(current.chars().count());
        let from = word_left(&current, caret);
        if from >= caret {
            return true;
        }
        let (next, new_caret) = splice_range(&current, from, caret, "");
        if !self.set_field(&id, next) {
            return false;
        }
        if let Some(draft) = self.active_mut() {
            draft.caret = new_caret;
            draft.selection = None;
        }
        true
    }

    pub fn cut_selection(&mut self) -> Option<String> {
        let text = self.selected_text()?;
        self.insert_at_caret("").then_some(text)
    }

    /// Move the text caret by `delta` characters and drop any highlight.
    pub fn move_caret(&mut self, delta: isize) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let len = self
            .active()
            .map(|draft| draft.state.get(&id).chars().count())
            .unwrap_or(0);
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let current = draft.caret.min(len);
        draft.selection = None;
        draft.caret = (current as isize + delta).clamp(0, len as isize) as usize;
        true
    }

    pub fn insert_markdown(&mut self, insert: MarkdownInsert) -> bool {
        let Some(id) = self.focused_text_id() else {
            return false;
        };
        let Some(draft) = self.active() else {
            return false;
        };
        let kind_is_markdown = draft
            .state
            .focused()
            .is_some_and(|field| matches!(field.kind, FieldKind::Textarea { .. }));
        if !kind_is_markdown {
            return false;
        }
        let next = apply_markdown_insert(draft.state.get(&id), insert);
        if !self.set_field(&id, next) {
            return false;
        }
        if let Some(draft) = self.active_mut() {
            snap_caret_to_end(draft);
        }
        true
    }

    pub fn focused_is_textarea(&self) -> bool {
        self.active().is_some_and(|draft| {
            draft.state.focused().is_some_and(|field| {
                matches!(field.kind, crate::editform::FieldKind::Textarea { .. })
            })
        })
    }

    pub fn toggle_expanded(&mut self) -> bool {
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let is_markdown = draft
            .state
            .focused()
            .is_some_and(|field| matches!(field.kind, FieldKind::Textarea { .. }));
        if !is_markdown {
            return false;
        }
        draft.expanded = !draft.expanded;
        true
    }

    pub fn cycle_enum(&mut self, forward: bool) {
        if let Some(draft) = self.active_mut() {
            let id = draft.state.focused().map(|field| field.id.to_string());
            let previous = id.as_ref().map(|id| draft.state.get(id).to_string());
            draft.state.cycle_enum(forward);
            if let (Some(id), Some(previous)) = (id, previous) {
                let now = draft.state.get(&id).to_string();
                if now != previous {
                    draft.text_undo = Some((id.clone(), previous));
                    draft.invalid.retain(|existing| existing != &id);
                }
            }
        }
    }

    pub fn focus_next(&mut self) {
        if let Some(draft) = self.active_mut() {
            draft.state.focus_next();
            snap_caret_to_end(draft);
        }
    }

    pub fn focus_prev(&mut self) {
        if let Some(draft) = self.active_mut() {
            draft.state.focus_prev();
            snap_caret_to_end(draft);
        }
    }

    pub fn add_item(&mut self) -> SubChange {
        self.sub_change(|state, id| state.add_selected_sub_item(&id))
    }

    pub fn remove_item(&mut self) -> SubChange {
        self.sub_change(|state, id| state.remove_selected_sub_item(&id))
    }

    pub fn move_item(&mut self, down: bool) -> SubChange {
        self.sub_change(|state, id| state.move_selected_sub_item(&id, down))
    }

    pub fn step_item(&mut self, down: bool) -> SubStep {
        let Some(draft) = self.active_mut() else {
            return SubStep::Empty;
        };
        let Some(id) = focused_subform_id(&draft.state) else {
            return SubStep::Empty;
        };
        draft.state.step_selected_sub_item(&id, down)
    }

    pub fn yank_item(&self) -> Option<EditFormState> {
        let draft = self.active()?;
        let id = focused_subform_id(&draft.state)?;
        draft.state.yank_selected_sub_item(&id)
    }

    pub fn paste_item(&mut self, item: &EditFormState) -> SubChange {
        let item = item.clone();
        self.sub_change(move |state, id| state.paste_sub_item(&id, &item))
    }

    pub fn drag_item(&mut self, from: usize, to: usize) -> bool {
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let Some(id) = focused_subform_id(&draft.state) else {
            return false;
        };
        draft.state.drag_sub_item(&id, from, to)
    }

    pub fn drill(&mut self) -> Result<(), String> {
        let Some(draft) = self.active_mut() else {
            return Err("Nothing selected.".to_string());
        };
        let Some(field_id) = focused_subform_id(&draft.state) else {
            return Err("Nothing selected.".to_string());
        };
        let selected = draft
            .state
            .selected_sub_item
            .get(&field_id)
            .copied()
            .unwrap_or(0);
        let items_len = draft
            .state
            .sub_state
            .get(&field_id)
            .map(|items| items.len())
            .unwrap_or(0);
        if selected >= items_len {
            return Err("Nothing selected.".to_string());
        }
        let original = draft.state.sub_state[&field_id][selected].clone();
        let item = original.clone();
        draft.drill.push(DrillFrame {
            parent: draft.state.clone(),
            field_id,
            item_idx: selected,
            original,
        });
        draft.state = item;
        draft.expanded = false;
        draft.text_undo = None;
        Ok(())
    }

    pub fn drill_cancel(&mut self) -> bool {
        let Some(draft) = self.active_mut() else {
            return false;
        };
        let Some(frame) = draft.drill.pop() else {
            return false;
        };
        draft.state = frame.parent;
        if let Some(items) = draft.state.sub_state.get_mut(&frame.field_id) {
            if frame.item_idx < items.len() {
                items[frame.item_idx] = frame.original;
            }
        }
        true
    }

    /// Ctrl+S while drilled: write the item back, or refuse a required field.
    pub fn save_item(&mut self) -> Commit {
        let Some(draft) = self.active_mut() else {
            return Commit::Failed("Nothing selected.".to_string());
        };
        if draft.drill.is_empty() {
            return Commit::Failed("Not editing an item.".to_string());
        }
        if let Some(message) = required_message(&draft.state) {
            draft.invalid = draft
                .state
                .empty_required_fields()
                .into_iter()
                .map(|(_, id, _)| id.to_string())
                .collect();
            return Commit::Blocked(message);
        }
        let frame = draft.drill.pop().expect("drill");
        let item = draft.state.clone();
        draft.state = frame.parent;
        if let Some(items) = draft.state.sub_state.get_mut(&frame.field_id) {
            if frame.item_idx < items.len() {
                items[frame.item_idx] = item;
            } else {
                items.push(item);
            }
        }
        draft.invalid.clear();
        draft.text_undo = None;
        Commit::ItemSaved
    }

    /// Copy a valid draft onto `site` and leave the draft open.
    ///
    /// Save, preview, export, and quit use this so the focused field is part
    /// of the bytes that hit disk. `commit` still closes the draft.
    pub fn project_active(&mut self, site: &mut Site) -> Commit {
        let Some(key) = self.active.clone() else {
            return Commit::Applied;
        };
        let Some(draft) = self.drafts.get(&key).cloned() else {
            return Commit::Applied;
        };
        if let Some(message) = required_message(&draft.state) {
            self.mark_invalid(&key);
            return Commit::Blocked(message);
        }
        let mut state = draft.state.clone();
        for frame in draft.drill.iter().rev() {
            let mut parent = frame.parent.clone();
            if let Some(items) = parent.sub_state.get_mut(&frame.field_id) {
                if frame.item_idx < items.len() {
                    items[frame.item_idx] = state;
                } else {
                    items.push(state);
                }
            }
            state = parent;
            if let Some(message) = required_message(&state) {
                self.mark_invalid(&key);
                return Commit::Blocked(message);
            }
        }
        match cursor::apply_edit_form_to_component(site, &draft.cursor, &state) {
            Ok(()) => Commit::Applied,
            Err(err) => Commit::Failed(format!("Save failed: {err}")),
        }
    }

    fn mark_invalid(&mut self, key: &str) {
        let Some(draft) = self.drafts.get_mut(key) else {
            return;
        };
        let first = draft
            .state
            .empty_required_fields()
            .first()
            .map(|item| item.0);
        draft.invalid = draft
            .state
            .empty_required_fields()
            .into_iter()
            .map(|(_, id, _)| id.to_string())
            .collect();
        if let Some(index) = first {
            draft.state.focused_field = index;
        }
    }

    /// Commit a valid draft onto `site`. An invalid draft blocks the write.
    pub fn commit(&mut self, site: &mut Site) -> Commit {
        if self.active().is_some_and(|draft| !draft.drill.is_empty()) {
            return self.save_item();
        }
        let Some(key) = self.active.clone() else {
            return Commit::Applied;
        };
        let Some(draft) = self.drafts.get(&key) else {
            return Commit::Applied;
        };
        if let Some(message) = required_message(&draft.state) {
            if let Some(draft) = self.drafts.get_mut(&key) {
                let first = draft
                    .state
                    .empty_required_fields()
                    .first()
                    .map(|item| item.0);
                draft.invalid = draft
                    .state
                    .empty_required_fields()
                    .into_iter()
                    .map(|(_, id, _)| id.to_string())
                    .collect();
                if let Some(index) = first {
                    draft.state.focused_field = index;
                }
            }
            return Commit::Blocked(message);
        }
        let draft = self.drafts.get(&key).expect("draft").clone();
        let before = site.clone();
        match cursor::apply_edit_form_to_component(site, &draft.cursor, &draft.state) {
            Ok(()) => {
                self.history.push(before);
                self.drafts.remove(&key);
                if self.active.as_ref() == Some(&key) {
                    self.active = None;
                }
                Commit::Applied
            }
            Err(err) => {
                if let Some(draft) = self.drafts.get_mut(&key) {
                    draft.invalid.clear();
                }
                Commit::Failed(format!("Save failed: {err}"))
            }
        }
    }

    /// Drop the active draft. A drilled item is cancelled first.
    pub fn discard(&mut self) -> bool {
        if self.active().is_some_and(|draft| draft.expanded) {
            if let Some(draft) = self.active_mut() {
                draft.expanded = false;
            }
            return true;
        }
        if self.drill_cancel() {
            return true;
        }
        if let Some(key) = self.active.take() {
            self.drafts.remove(&key);
            return true;
        }
        false
    }

    /// Leaving a node commits a valid draft and keeps an invalid one.
    pub fn leave(&mut self, site: &mut Site) -> Commit {
        if self.active().is_none() {
            return Commit::Applied;
        }
        if self
            .active()
            .is_some_and(|draft| required_message(&draft.state).is_some())
        {
            if let Some(draft) = self.active_mut() {
                draft.invalid = draft
                    .state
                    .empty_required_fields()
                    .into_iter()
                    .map(|(_, id, _)| id.to_string())
                    .collect();
            }
            let message = self
                .active()
                .and_then(|draft| required_message(&draft.state))
                .unwrap_or_else(|| "This field is required.".to_string());
            self.active = None;
            return Commit::Blocked(message);
        }
        self.commit(site)
    }

    pub fn undo(&mut self, site: &mut Site) -> Result<String, String> {
        if let Some(draft) = self.active_mut() {
            if let Some((id, previous)) = draft.text_undo.take() {
                draft.state.set(&id, previous);
                return Ok("Undid last change.".to_string());
            }
        }
        match self.history.undo(site.clone()) {
            Some(previous) => {
                *site = previous;
                self.delete_toast = None;
                Ok("Undid last change.".to_string())
            }
            None => Err("Nothing to undo.".to_string()),
        }
    }

    pub fn redo(&mut self, site: &mut Site) -> Result<String, String> {
        match self.history.redo(site.clone()) {
            Some(next) => {
                *site = next;
                Ok("Redid last change.".to_string())
            }
            None => Err("Nothing to redo.".to_string()),
        }
    }

    pub fn insert_component(
        &mut self,
        site: &mut Site,
        page: usize,
        node: usize,
        column: usize,
        selected: usize,
        kind: ComponentKind,
        region: InsertRegion,
    ) -> Result<String, String> {
        if !kind.allowed_in(region) {
            let message = if region == InsertRegion::Site {
                "Insert is not available on Site settings.".to_string()
            } else {
                format!("{} can only be inserted on a page.", kind.label())
            };
            return Err(message);
        }
        let before = site.clone();
        let message = match kind {
            ComponentKind::Hero => {
                if region != InsertRegion::Page {
                    return Err(format!("{} can only be inserted on a page.", kind.label()));
                }
                let idx = edits::insert_page_hero(site, page, Some(node))?;
                format!("Inserted dd-hero at position {}.", idx + 1)
            }
            ComponentKind::Section => {
                let idx = edits::insert_page_section(site, page, Some(node))?;
                format!("Inserted dd-section at position {}.", idx + 1)
            }
            ComponentKind::Alert if region == InsertRegion::Header => {
                edits::place_header_alert(site)?;
                "Added dd-alert to the header slot.".to_string()
            }
            _ => {
                if region != InsertRegion::Page {
                    return Err(
                        "No header section available. Add a section first with '/'.".to_string()
                    );
                }
                let (_, message) =
                    edits::insert_page_component(site, page, node, column, selected, kind)?;
                message
            }
        };
        self.history.push(before);
        self.last_insert = Some(kind);
        Ok(message)
    }

    pub fn add_column(
        &mut self,
        site: &mut Site,
        page: usize,
        node: usize,
    ) -> Result<String, String> {
        let before = site.clone();
        let id = edits::add_page_column(site, page, node)?;
        self.history.push(before);
        Ok(format!("Added column to section. {id}"))
    }

    pub fn remove_column(
        &mut self,
        site: &mut Site,
        page: usize,
        node: usize,
        column: usize,
    ) -> Result<String, String> {
        let before = site.clone();
        let page = site
            .pages
            .get_mut(page)
            .ok_or_else(|| "No page.".to_string())?;
        let node = page
            .nodes
            .get_mut(node)
            .ok_or_else(|| "No section.".to_string())?;
        let crate::model::PageNode::Section(section) = node else {
            return Err("Selected node is not a section.".to_string());
        };
        edits::normalize_section_columns(section);
        if section.columns.len() <= 1 {
            return Err("Section must keep at least one column.".to_string());
        }
        if column >= section.columns.len() {
            return Err("No column selected.".to_string());
        }
        section.columns.remove(column);
        self.history.push(before);
        Ok("Removed selected column.".to_string())
    }

    pub fn delete_component(
        &mut self,
        site: &mut Site,
        page: usize,
        node: usize,
        column: usize,
        component: usize,
    ) -> Result<String, String> {
        let before = site.clone();
        edits::remove_page_component(site, page, node, column, component)?;
        self.history.push(before);
        let message = "Deleted component.".to_string();
        self.delete_toast = Some(message.clone());
        Ok(message)
    }

    pub fn move_component(
        &mut self,
        site: &mut Site,
        page: usize,
        node: usize,
        column: usize,
        component: usize,
        delta: isize,
    ) -> Result<usize, String> {
        let before = site.clone();
        let dest = edits::move_page_component(site, page, node, column, component, delta)?;
        self.history.push(before);
        Ok(dest)
    }

    pub fn drag_component(
        &mut self,
        site: &mut Site,
        page: usize,
        node: usize,
        column: usize,
        from: usize,
        to: usize,
    ) -> Result<usize, String> {
        let before = site.clone();
        let dest = edits::drag_page_component(site, page, node, column, from, to)?;
        self.history.push(before);
        Ok(dest)
    }

    fn active_mut(&mut self) -> Option<&mut Draft> {
        let key = self.active.clone()?;
        self.drafts.get_mut(&key)
    }

    fn focused_text_id(&self) -> Option<String> {
        let draft = self.active()?;
        let field = draft.state.focused()?;
        match field.kind {
            FieldKind::Text { .. } | FieldKind::Url { .. } | FieldKind::Textarea { .. } => {
                Some(field.id.to_string())
            }
            _ => None,
        }
    }

    fn sub_change(
        &mut self,
        op: impl FnOnce(&mut EditFormState, String) -> SubChange,
    ) -> SubChange {
        let Some(draft) = self.active_mut() else {
            return SubChange::Ignored;
        };
        let Some(id) = focused_subform_id(&draft.state) else {
            return SubChange::Ignored;
        };
        op(&mut draft.state, id)
    }
}

fn snap_caret_to_end(draft: &mut Draft) {
    let len = draft
        .state
        .focused()
        .map(|field| draft.state.get(field.id).chars().count())
        .unwrap_or(0);
    draft.caret = len;
    draft.selection = None;
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '\'')
}

fn word_left(s: &str, char_pos: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = char_pos.min(chars.len());
    while i > 0 && !is_word_char(chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word_char(chars[i - 1]) {
        i -= 1;
    }
    i
}

fn word_right(s: &str, char_pos: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = char_pos.min(chars.len());
    while i < chars.len() && is_word_char(chars[i]) {
        i += 1;
    }
    while i < chars.len() && !is_word_char(chars[i]) {
        i += 1;
    }
    i
}

fn selection_range(anchor: Option<usize>, caret: usize) -> Option<(usize, usize)> {
    let anchor = anchor?;
    let from = anchor.min(caret);
    let to = anchor.max(caret);
    (from != to).then_some((from, to))
}

fn word_bounds_at(s: &str, char_pos: usize) -> (usize, usize) {
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let idx = char_pos.min(chars.len() - 1);
    let word = is_word_char(chars[idx]);
    let mut start = idx;
    let mut end = idx + 1;
    while start > 0 && is_word_char(chars[start - 1]) == word {
        start -= 1;
    }
    while end < chars.len() && is_word_char(chars[end]) == word {
        end += 1;
    }
    (start, end)
}

/// Replace `current[start..end]` with `insert` and return the caret after the insert.
fn splice_range(current: &str, start: usize, end: usize, insert: &str) -> (String, usize) {
    let chars: Vec<char> = current.chars().collect();
    let start = start.min(chars.len());
    let end = end.clamp(start, chars.len());
    let mut next: String = chars[..start].iter().collect();
    next.push_str(insert);
    let caret = next.chars().count();
    next.extend(chars[end..].iter().copied());
    (next, caret)
}

fn focused_subform_id(state: &EditFormState) -> Option<String> {
    let field = state.focused()?;
    matches!(field.kind, FieldKind::SubForm { .. }).then(|| field.id.to_string())
}

fn required_message(state: &EditFormState) -> Option<String> {
    state
        .empty_required_fields()
        .first()
        .map(|(_, _, label)| format!("{label} is required."))
}

impl GuiEdit {
    /// Rename uses the TUI rule: title changes, and the slug follows unless locked.
    pub fn rename_page_at(
        &mut self,
        site: &mut Site,
        page: usize,
        title: &str,
    ) -> Result<String, String> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err("Title required.".to_string());
        }
        let current = site
            .pages
            .get(page)
            .ok_or_else(|| "Page no longer exists.".to_string())?;
        if current.head.title == trimmed {
            return Ok(format!("Renamed page: {trimmed}"));
        }
        let before = site.clone();
        let page_ref = site
            .pages
            .get_mut(page)
            .ok_or_else(|| "Page no longer exists.".to_string())?;
        page_ref.head.title = trimmed.to_string();
        if !page_ref.slug_locked {
            page_ref.slug = slug_from_title(trimmed);
        }
        let message = format!("Renamed page: {}", page_ref.head.title);
        self.history.push(before);
        Ok(message)
    }

    /// Drop one page and remember the site so Ctrl+Z can put it back.
    /// The last page stays. Open drafts are dropped so they cannot write onto a page that slid into the deleted index.
    pub fn delete_page(&mut self, site: &mut Site, page: usize) -> Result<String, String> {
        if site.pages.len() <= 1 {
            return Err("Cannot delete last page.".to_string());
        }
        let title = site
            .pages
            .get(page)
            .ok_or_else(|| "Page no longer exists.".to_string())?
            .head
            .title
            .clone();
        let before = site.clone();
        site.pages.remove(page);
        self.history.push(before);
        self.drafts.clear();
        self.active = None;
        let shown = title.trim();
        let message = if shown.is_empty() {
            "Deleted this page.".to_string()
        } else {
            format!("Deleted page: {shown}")
        };
        self.delete_toast = Some(message.clone());
        Ok(message)
    }

    /// Remember a site snapshot taken before a structural edit such as adding a page.
    pub fn record(&mut self, before: Site) {
        self.history.push(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::{
        component_to_form_state, footer_to_form_state, hero_to_form_state, page_head_to_form_state,
        site_to_form_state,
    };
    use crate::model::{Page, PageNode, PageTemplate, SectionComponent};

    fn card<'a>(site: &'a Site) -> &'a crate::model::DdCard {
        let PageNode::Section(section) = &site.pages[0].nodes[1] else {
            panic!("section");
        };
        match &section.columns[0].components[0] {
            SectionComponent::Card(card) => card,
            other => panic!("card, got {other:?}"),
        }
    }

    #[test]
    fn delete_page_refuses_the_last_page_and_undoes() {
        let mut site = Site::starter();
        site.pages
            .push(Page::from_template("Contact", PageTemplate::Blank));
        let mut edit = GuiEdit::new();
        let message = edit.delete_page(&mut site, 1).unwrap();
        assert_eq!(message, "Deleted page: Contact");
        assert_eq!(site.pages.len(), 1);
        assert_eq!(
            edit.delete_page(&mut site, 0).unwrap_err(),
            "Cannot delete last page."
        );
        assert_eq!(site.pages.len(), 1);
        edit.undo(&mut site).unwrap();
        assert_eq!(site.pages.len(), 2);
        assert_eq!(site.pages[1].head.title, "Contact");
    }

    #[test]
    fn ctrl_s_blocks_an_invalid_draft_and_keeps_it() {
        let mut site = Site::starter();
        let mut edit = GuiEdit::new();
        let state = hero_to_form_state(match &site.pages[0].nodes[0] {
            PageNode::Hero(hero) => hero,
            _ => panic!("hero"),
        });
        edit.open("hero", Cursor::PageHero { page: 0, node: 0 }, state);
        assert!(edit.set_field("parent_title", ""));
        match edit.commit(&mut site) {
            Commit::Blocked(message) => assert_eq!(message, "Title is required."),
            other => panic!("expected block, got {other:?}"),
        }
        assert_eq!(
            match &site.pages[0].nodes[0] {
                PageNode::Hero(hero) => hero.parent_title.as_str(),
                _ => "",
            },
            "Build with dd-framework"
        );
        assert!(edit.has_invalid());
        assert!(edit.draft("hero").is_some());
        edit.set_field("parent_title", "Kept");
        assert!(matches!(edit.commit(&mut site), Commit::Applied));
        assert!(!edit.has_invalid());
        assert_eq!(
            match &site.pages[0].nodes[0] {
                PageNode::Hero(hero) => hero.parent_title.as_str(),
                _ => "",
            },
            "Kept"
        );
    }

    #[test]
    fn text_undo_happens_before_the_site_stack() {
        let mut site = Site::starter();
        let original = site.name.clone();
        let mut edit = GuiEdit::new();
        edit.open(
            "head",
            Cursor::PageHead { page: 0 },
            page_head_to_form_state(&site.pages[0]),
        );
        edit.set_field("title", "Home!");
        assert_eq!(edit.undo(&mut site).unwrap(), "Undid last change.");
        assert_eq!(edit.active().unwrap().state.get("title"), "Home");
        assert_eq!(site.name, original);
        assert_eq!(edit.undo(&mut site).unwrap_err(), "Nothing to undo.");
    }

    #[test]
    fn paste_text_is_one_undo_and_drops_escape() {
        let mut site = Site::starter();
        let mut edit = GuiEdit::new();
        edit.open(
            "head",
            Cursor::PageHead { page: 0 },
            page_head_to_form_state(&site.pages[0]),
        );
        edit.set_field("title", "Home");
        assert!(edit.paste_text("!\r\nmore\u{1b}"));
        assert_eq!(edit.active().unwrap().state.get("title"), "Home! more");
        assert_eq!(edit.caret(), "Home! more".chars().count());
        assert_eq!(edit.undo(&mut site).unwrap(), "Undid last change.");
        assert_eq!(edit.active().unwrap().state.get("title"), "Home");

        edit.open(
            "hero",
            Cursor::PageHero { page: 0, node: 0 },
            hero_to_form_state(match &site.pages[0].nodes[0] {
                PageNode::Hero(hero) => hero,
                _ => panic!("hero"),
            }),
        );
        assert!(edit.focus_field("parent_copy"));
        edit.set_field("parent_copy", "");
        assert!(edit.paste_text("a\r\nb\u{1b}\tc"));
        assert_eq!(edit.active().unwrap().state.get("parent_copy"), "a\nb\tc");
        assert_eq!(edit.undo(&mut site).unwrap(), "Undid last change.");
        assert_eq!(edit.active().unwrap().state.get("parent_copy"), "");
        assert!(!edit.paste_text("\u{1b}"));
    }

    #[test]
    fn every_field_kind_commits_through_the_shared_apply_path() {
        let mut site = Site::starter();
        let mut edit = GuiEdit::new();

        edit.open(
            "head",
            Cursor::PageHead { page: 0 },
            page_head_to_form_state(&site.pages[0]),
        );
        edit.set_field("title", "Text kind");
        assert!(matches!(edit.commit(&mut site), Commit::Applied));
        assert_eq!(site.pages[0].head.title, "Text kind");

        edit.open(
            "footer",
            Cursor::FooterRoot,
            footer_to_form_state(&site.footer),
        );
        edit.set_field("blurb", "A paragraph.");
        assert!(matches!(edit.commit(&mut site), Commit::Applied));
        assert_eq!(site.footer.blurb.as_deref(), Some("A paragraph."));

        edit.open("site", Cursor::Site, site_to_form_state(&site));
        edit.focus_field("pretty_urls");
        edit.cycle_enum(true);
        assert!(matches!(edit.commit(&mut site), Commit::Applied));
        assert!(site.pretty_urls);

        edits::insert_page_component(&mut site, 0, 1, 0, 0, ComponentKind::Card).unwrap();
        let cursor = Cursor::PageComponent {
            page: 0,
            node: 1,
            col: 0,
            comp: 0,
            items: Vec::new(),
        };
        let state = component_to_form_state(&site.pages[0].nodes[1].clone().section_component(0))
            .expect("card form");
        edit.open("card", cursor, state);
        edit.set_field("parent_width", "dd-u-1-2");
        edit.focus_field("items");
        assert_eq!(edit.add_item(), SubChange::Added);
        assert_eq!(edit.move_item(false), SubChange::MovedUp);
        assert_eq!(edit.remove_item(), SubChange::Removed);
        edit.focus_field("parent_type");
        edit.cycle_enum(true);
        assert!(matches!(edit.commit(&mut site), Commit::Applied));
        assert_eq!(card(&site).parent_width, "dd-u-1-2");

        edits::insert_page_component(&mut site, 0, 1, 0, 0, ComponentKind::Cta).unwrap();
        let cta = component_to_form_state(match &site.pages[0].nodes[1] {
            PageNode::Section(section) => &section.columns[0].components[1],
            _ => panic!("section"),
        })
        .unwrap();
        edit.open(
            "cta",
            Cursor::PageComponent {
                page: 0,
                node: 1,
                col: 0,
                comp: 1,
                items: Vec::new(),
            },
            cta,
        );
        edit.focus_field("parent_class");
        edit.cycle_enum(true);
        assert!(matches!(edit.commit(&mut site), Commit::Applied));

        edits::insert_page_component(&mut site, 0, 1, 0, 1, ComponentKind::Alternating).unwrap();
        let alt = component_to_form_state(match &site.pages[0].nodes[1] {
            PageNode::Section(section) => section.columns[0].components.last().unwrap(),
            _ => panic!("section"),
        })
        .unwrap();
        edit.open(
            "alt",
            Cursor::PageComponent {
                page: 0,
                node: 1,
                col: 0,
                comp: 2,
                items: Vec::new(),
            },
            alt,
        );
        edit.focus_field("items");
        edit.drill().expect("alternating item");
        edit.focus_field("media_kind");
        edit.set_field("media_kind", "oembed");
        edit.set_field("media_oembed_url", "https://example.com/watch");
        assert!(matches!(edit.commit(&mut site), Commit::ItemSaved));
        assert!(matches!(edit.commit(&mut site), Commit::Applied));

        edit.open(
            "hero",
            Cursor::PageHero { page: 0, node: 0 },
            hero_to_form_state(match &site.pages[0].nodes[0] {
                PageNode::Hero(hero) => hero,
                _ => panic!("hero"),
            }),
        );
        edit.set_field("media_kind", "image");
        edit.set_field("media_image_url", "assets/images/hero-2.jpg");
        edit.focus_field("parent_copy");
        assert!(edit.insert_markdown(MarkdownInsert::Bold));
        assert!(matches!(edit.commit(&mut site), Commit::Applied));
        match &site.pages[0].nodes[0] {
            PageNode::Hero(hero) => {
                assert_eq!(hero.parent_image_url, "assets/images/hero-2.jpg");
                assert!(hero.parent_copy.as_deref().unwrap_or("").contains("**"));
            }
            _ => panic!("hero"),
        }
    }

    #[test]
    fn yank_and_paste_follow_the_focused_list() {
        let mut site = Site::starter();
        edits::insert_page_component(&mut site, 0, 1, 0, 0, ComponentKind::Card).unwrap();
        let mut edit = GuiEdit::new();
        let state = component_to_form_state(&site.pages[0].nodes[1].clone().section_component(0))
            .expect("card form");
        edit.open(
            "card",
            Cursor::PageComponent {
                page: 0,
                node: 1,
                col: 0,
                comp: 0,
                items: Vec::new(),
            },
            state,
        );
        assert!(edit.focus_field("items"));
        let yanked = edit.yank_item().expect("card item");
        assert_eq!(edit.paste_item(&yanked), SubChange::Pasted);
        assert_eq!(edit.paste_item(&yanked), SubChange::Pasted);
        assert_eq!(edit.active().unwrap().state.sub_state["items"].len(), 3);
        assert_eq!(edit.step_item(false), SubStep::Moved);
        assert_eq!(edit.step_item(false), SubStep::Moved);
        assert_eq!(edit.step_item(false), SubStep::AtStart);

        edits::insert_page_component(&mut site, 0, 1, 0, 0, ComponentKind::Accordion).unwrap();
        let PageNode::Section(section) = &site.pages[0].nodes[1] else {
            panic!("section");
        };
        let accordion_component = section.columns[0]
            .components
            .iter()
            .find(|component| matches!(component, SectionComponent::Accordion(_)))
            .expect("accordion");
        let accordion = component_to_form_state(accordion_component).unwrap();
        edit.open(
            "accordion",
            Cursor::PageComponent {
                page: 0,
                node: 1,
                col: 0,
                comp: 0,
                items: Vec::new(),
            },
            accordion,
        );
        assert!(edit.focus_field("items"));
        assert_eq!(edit.paste_item(&yanked), SubChange::WrongList);
    }

    #[test]
    fn text_caret_inserts_and_deletes_in_the_middle() {
        let site = Site::starter();
        let PageNode::Hero(hero) = &site.pages[0].nodes[0] else {
            panic!("hero");
        };
        let mut edit = GuiEdit::new();
        edit.open(
            "hero",
            Cursor::PageHero { page: 0, node: 0 },
            hero_to_form_state(hero),
        );
        assert!(edit.focus_field("parent_title"));
        let original = edit.active().unwrap().state.get("parent_title").to_string();
        assert_eq!(edit.caret(), original.chars().count());
        assert!(edit.move_caret(-4));
        assert!(edit.type_char('X'));
        assert_eq!(
            edit.active().unwrap().state.get("parent_title"),
            "Build with dd-frameXwork"
        );
        assert!(edit.backspace_field());
        assert_eq!(edit.active().unwrap().state.get("parent_title"), original);
        assert!(edit.type_char('Y'));
        assert!(edit.move_caret(-1));
        assert!(edit.delete_forward());
        assert_eq!(edit.active().unwrap().state.get("parent_title"), original);
        assert!(edit.move_caret(isize::MIN));
        assert_eq!(edit.caret(), 0);
        assert!(edit.extend_selection_to(5));
        assert_eq!(edit.selection(), Some((0, 5)));
        assert!(edit.type_char('Q'));
        assert!(
            edit.active()
                .unwrap()
                .state
                .get("parent_title")
                .starts_with('Q')
        );
        assert!(edit.selection().is_none());
        assert!(edit.select_all());
        assert!(edit.delete_word_backward());
        assert_eq!(edit.active().unwrap().state.get("parent_title"), "");
        assert!(edit.paste_text("Build with dd-framework"));
        assert!(edit.move_caret(isize::MIN));
        assert!(edit.move_word(true, false));
        assert_eq!(edit.caret(), "Build ".chars().count());
        assert!(edit.delete_word_backward());
        assert_eq!(
            edit.active().unwrap().state.get("parent_title"),
            "with dd-framework"
        );
        assert!(edit.type_char('Q'));
        assert!(
            edit.active()
                .unwrap()
                .state
                .get("parent_title")
                .starts_with('Q')
        );
    }

    #[test]
    fn undo_depth_twenty_on_live_inserts() {
        let mut site = Site::starter();
        let mut edit = GuiEdit::new();
        for _ in 0..25 {
            edit.insert_component(
                &mut site,
                0,
                1,
                0,
                0,
                ComponentKind::Spacer,
                InsertRegion::Page,
            )
            .unwrap();
        }
        assert_eq!(edit.undo_len(), 20);
        for _ in 0..20 {
            edit.undo(&mut site).unwrap();
        }
        assert_eq!(edit.undo(&mut site).unwrap_err(), "Nothing to undo.");
        let PageNode::Section(section) = &site.pages[0].nodes[1] else {
            panic!("section");
        };
        // 25 inserts, 20 undos: 5 spacers remain.
        assert_eq!(section.columns[0].components.len(), 5);
        edit.redo(&mut site).unwrap();
        let PageNode::Section(section) = &site.pages[0].nodes[1] else {
            panic!("section");
        };
        assert_eq!(section.columns[0].components.len(), 6);
    }

    trait SectionAt {
        fn section_component(&self, index: usize) -> SectionComponent;
    }

    impl SectionAt for PageNode {
        fn section_component(&self, index: usize) -> SectionComponent {
            match self {
                PageNode::Section(section) => section.columns[0].components[index].clone(),
                PageNode::Hero(_) => panic!("hero"),
            }
        }
    }
}
