//! EditForm data model — the backbone of the unified component editor.
//!
//! Each editable component is described by a single `EditForm` literal
//! (a pure data value). One render function draws any form; one dispatch
//! applies field values back to the model. Adding a new component is a
//! data-only change — write an `EditForm`, wire its variant in the save
//! dispatch, and it gains the same editor UX as every other component.
//!
//! Future phases remain additive:
//!   - runtime-loaded specs → `EditForm` parsed at app startup
//!   - user-authored components → `SectionComponent::Dynamic` variant
//! No further TUI logic is required for those phases; only data plumbing.

use std::collections::HashMap;

mod blocks;
mod collections;
mod layout;

pub use blocks::*;
pub use collections::*;
pub use layout::*;

/// Static description of an editable component's fields. One instance per
/// component type, stored as a `static` item and referenced by the editor.
#[derive(Debug, Clone, Copy)]
pub struct EditForm {
    pub title: &'static str,
    pub fields: &'static [FormField],
}

/// One editable field inside an `EditForm`.
#[derive(Debug, Clone, Copy)]
pub struct FormField {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    pub visible_when: Option<FieldPredicate>,
}

/// Shape of a field. The editor renders differently for each variant and
/// the save dispatch decodes values back into typed model fields.
#[derive(Debug, Clone, Copy)]
pub enum FieldKind {
    /// Single-line text input.
    Text { default: &'static str },
    /// Multi-line text area. `rows` is the rendered height in rows.
    Textarea { rows: u16, default: &'static str },
    /// Single-line text input validated as URL at save time.
    Url { default: &'static str },
    /// Cyclable enum. `options` carries the serde-wire strings (e.g. `-top-left`).
    Enum {
        options: &'static [&'static str],
        default: &'static str,
    },
    /// Three-in-one optional link: url + target + label, rendered as one
    /// logical field with three child inputs. Submits the triple together
    /// only when all three non-empty.
    #[allow(dead_code)]
    OptionalLinkTriple {
        url_id: &'static str,
        target_id: &'static str,
        label_id: &'static str,
    },
    /// Collection of sub-items. Each item follows `template`'s shape. The
    /// editor renders the collection as a summary list and drills into a
    /// nested FormEdit for individual-item editing. `summary_field_id` tells
    /// the parent renderer which field of the item to surface as the row
    /// summary (usually `child_title` or equivalent).
    SubForm {
        template: &'static EditForm,
        min_items: usize,
        /// `None` means no cap. Hero links use `Some(2)`; CTA / alternating /
        /// slider use `Some(4)`.
        max_items: Option<usize>,
        summary_field_id: &'static str,
    },
}

/// Predicate that gates whether a field is visible. The editor skips hidden
/// fields during Tab traversal and the renderer draws them dimmed or not at
/// all.
#[derive(Debug, Clone, Copy)]
pub enum FieldPredicate {
    FieldEquals {
        other_id: &'static str,
        value: &'static str,
    },
    FieldNotEquals {
        other_id: &'static str,
        value: &'static str,
    },
    /// Visible when `other_id` equals any value in `values`.
    FieldOneOf {
        other_id: &'static str,
        values: &'static [&'static str],
    },
}

/// Live editor state for one form. Held inside `Modal::FormEdit`.
#[derive(Debug, Clone)]
pub struct EditFormState {
    pub form: &'static EditForm,
    pub values: HashMap<String, String>,
    /// For each `SubForm` field (keyed by its id), the live state of every
    /// item in the collection. Each item is itself an `EditFormState` whose
    /// `form` is the SubForm's item template.
    pub sub_state: HashMap<String, Vec<EditFormState>>,
    /// For each `SubForm` field, which item index is currently highlighted
    /// in the summary list. j/k and the arrows move the highlight. Ctrl+A adds,
    /// Ctrl+D deletes, Ctrl+J/K reorder, and y/p copy an item.
    pub selected_sub_item: HashMap<String, usize>,
    pub focused_field: usize,
    /// (row, col) cursor inside a `Textarea` field; only meaningful when
    /// `focused_field` points at a Textarea.
    pub textarea_cursor: (usize, usize),
}

impl EditFormState {
    /// Build a fresh state with every field initialised to its declared default.
    pub fn new(form: &'static EditForm) -> Self {
        let mut values = HashMap::new();
        let mut sub_state: HashMap<String, Vec<EditFormState>> = HashMap::new();
        let mut selected_sub_item: HashMap<String, usize> = HashMap::new();
        for field in form.fields {
            match &field.kind {
                FieldKind::Text { default } | FieldKind::Url { default } => {
                    values.insert(field.id.to_string(), default.to_string());
                }
                FieldKind::Textarea { default, .. } => {
                    values.insert(field.id.to_string(), default.to_string());
                }
                FieldKind::Enum { default, .. } => {
                    values.insert(field.id.to_string(), default.to_string());
                }
                FieldKind::OptionalLinkTriple {
                    url_id,
                    target_id,
                    label_id,
                } => {
                    values.insert(url_id.to_string(), String::new());
                    values.insert(target_id.to_string(), "_self".to_string());
                    values.insert(label_id.to_string(), String::new());
                }
                FieldKind::SubForm { .. } => {
                    sub_state.insert(field.id.to_string(), Vec::new());
                    selected_sub_item.insert(field.id.to_string(), 0);
                }
            }
        }
        Self {
            form,
            values,
            sub_state,
            selected_sub_item,
            focused_field: 0,
            textarea_cursor: (0, 0),
        }
    }

    /// Make an item-level state for adding a new item to the given SubForm.
    /// Returns None if the field isn't a SubForm.
    pub fn new_sub_item(&self, subform_field_id: &str) -> Option<EditFormState> {
        for field in self.form.fields {
            if field.id == subform_field_id {
                if let FieldKind::SubForm { template, .. } = &field.kind {
                    return Some(EditFormState::new(*template));
                }
            }
        }
        None
    }

    pub fn get(&self, id: &str) -> &str {
        self.values.get(id).map(String::as_str).unwrap_or("")
    }

    pub fn set(&mut self, id: &str, value: impl Into<String>) {
        self.values.insert(id.to_string(), value.into());
    }

    pub fn field_visible(&self, field: &FormField) -> bool {
        match &field.visible_when {
            None => true,
            Some(FieldPredicate::FieldEquals { other_id, value }) => self.get(other_id) == *value,
            Some(FieldPredicate::FieldNotEquals { other_id, value }) => {
                self.get(other_id) != *value
            }
            Some(FieldPredicate::FieldOneOf { other_id, values }) => {
                values.iter().any(|value| self.get(other_id) == *value)
            }
        }
    }

    /// Indices of visible fields in tab order.
    pub fn visible_field_indices(&self) -> Vec<usize> {
        self.form
            .fields
            .iter()
            .enumerate()
            .filter_map(|(idx, field)| self.field_visible(field).then_some(idx))
            .collect()
    }

    /// Advance `focused_field` to the next visible field, wrapping.
    pub fn focus_next(&mut self) {
        let visible = self.visible_field_indices();
        if visible.is_empty() {
            return;
        }
        let current_pos = visible
            .iter()
            .position(|&i| i == self.focused_field)
            .unwrap_or(0);
        let next_pos = (current_pos + 1) % visible.len();
        self.focused_field = visible[next_pos];
        self.textarea_cursor = (0, 0);
    }

    /// Retreat `focused_field` to the previous visible field, wrapping.
    pub fn focus_prev(&mut self) {
        let visible = self.visible_field_indices();
        if visible.is_empty() {
            return;
        }
        let current_pos = visible
            .iter()
            .position(|&i| i == self.focused_field)
            .unwrap_or(0);
        let prev_pos = if current_pos == 0 {
            visible.len() - 1
        } else {
            current_pos - 1
        };
        self.focused_field = visible[prev_pos];
        self.textarea_cursor = (0, 0);
    }

    pub fn focused(&self) -> Option<&FormField> {
        self.form.fields.get(self.focused_field)
    }

    /// True when a visible required field has nothing an author can save.
    /// Text, URL, textarea, and enum values are empty after trim. A required
    /// subform is empty when it has fewer items than `min_items` (at least one).
    pub fn field_value_empty(&self, field: &FormField) -> bool {
        match field.kind {
            FieldKind::Text { .. }
            | FieldKind::Url { .. }
            | FieldKind::Textarea { .. }
            | FieldKind::Enum { .. } => self.get(field.id).trim().is_empty(),
            FieldKind::OptionalLinkTriple {
                url_id, label_id, ..
            } => self.get(url_id).trim().is_empty() || self.get(label_id).trim().is_empty(),
            FieldKind::SubForm { min_items, .. } => {
                let count = self
                    .sub_state
                    .get(field.id)
                    .map(|items| items.len())
                    .unwrap_or(0);
                count < min_items.max(1)
            }
        }
    }

    /// Visible required fields that cannot be saved, in tab order.
    /// `(field index, id, label)`.
    pub fn empty_required_fields(&self) -> Vec<(usize, &'static str, &'static str)> {
        self.form
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| {
                field.required && self.field_visible(field) && self.field_value_empty(field)
            })
            .map(|(idx, field)| (idx, field.id, field.label))
            .collect()
    }

    /// Drop `leaving_idx` from the invalid set when that field now has a value.
    /// An empty field stays outlined. Call this before focus moves away.
    pub fn clear_invalid_on_leave(&self, leaving_idx: usize, invalid: &mut Vec<String>) {
        let Some(field) = self.form.fields.get(leaving_idx) else {
            return;
        };
        if self.field_value_empty(field) {
            return;
        }
        let id = field.id;
        invalid.retain(|existing| existing != id);
    }

    /// Cycle the focused enum field forward (`forward = true`) or backward.
    /// No-op when the focused field is not an enum.
    pub fn cycle_enum(&mut self, forward: bool) {
        let Some(field) = self.focused() else { return };
        let FieldKind::Enum { options, .. } = &field.kind else {
            return;
        };
        if options.is_empty() {
            return;
        }
        let current = self.get(field.id).to_string();
        let idx = options
            .iter()
            .position(|opt| *opt == current.as_str())
            .unwrap_or(0);
        let next = if forward {
            (idx + 1) % options.len()
        } else if idx == 0 {
            options.len() - 1
        } else {
            idx - 1
        };
        let new_value = options[next].to_string();
        let field_id = field.id;
        self.set(field_id, new_value);
    }

    /// Add a subform item after the highlighted one.
    pub fn add_selected_sub_item(&mut self, field_id: &str) -> SubChange {
        let Some(field) = self.form.fields.iter().find(|field| field.id == field_id) else {
            return SubChange::Ignored;
        };
        let FieldKind::SubForm { max_items, .. } = field.kind else {
            return SubChange::Ignored;
        };
        let items_len = self
            .sub_state
            .get(field_id)
            .map(|items| items.len())
            .unwrap_or(0);
        if let Some(max) = max_items {
            if items_len >= max {
                return SubChange::AtMax(max);
            }
        }
        let Some(new_item) = self.new_sub_item(field_id) else {
            return SubChange::Ignored;
        };
        let items = self.sub_state.entry(field_id.to_string()).or_default();
        let selected = self.selected_sub_item.get(field_id).copied().unwrap_or(0);
        let insert_at = if items.is_empty() {
            0
        } else {
            (selected + 1).min(items.len())
        };
        items.insert(insert_at, new_item);
        self.selected_sub_item
            .insert(field_id.to_string(), insert_at);
        SubChange::Added
    }

    /// Remove the highlighted subform item.
    pub fn remove_selected_sub_item(&mut self, field_id: &str) -> SubChange {
        let Some(field) = self.form.fields.iter().find(|field| field.id == field_id) else {
            return SubChange::Ignored;
        };
        let FieldKind::SubForm { min_items, .. } = field.kind else {
            return SubChange::Ignored;
        };
        let items = self.sub_state.entry(field_id.to_string()).or_default();
        if items.len() > min_items {
            let selected = self.selected_sub_item.get(field_id).copied().unwrap_or(0);
            if selected < items.len() {
                items.remove(selected);
                let new_sel = selected.min(items.len().saturating_sub(1));
                self.selected_sub_item.insert(field_id.to_string(), new_sel);
                return SubChange::Removed;
            }
        }
        SubChange::AtMin(min_items)
    }

    /// Swap the highlighted item with its neighbor. The highlight follows it.
    pub fn move_selected_sub_item(&mut self, field_id: &str, down: bool) -> SubChange {
        let selected = self.selected_sub_item.get(field_id).copied().unwrap_or(0);
        let len = self
            .sub_state
            .get(field_id)
            .map(|items| items.len())
            .unwrap_or(0);
        if len < 2 || selected >= len {
            return SubChange::Ignored;
        }
        let dest = if down {
            selected + 1
        } else {
            selected.wrapping_sub(1)
        };
        if dest >= len {
            return SubChange::Ignored;
        }
        self.sub_state
            .get_mut(field_id)
            .expect("subform items")
            .swap(selected, dest);
        self.selected_sub_item.insert(field_id.to_string(), dest);
        if down {
            SubChange::MovedDown
        } else {
            SubChange::MovedUp
        }
    }

    /// Move a subform item from `from` to `to`. Drag uses this; keys swap one step.
    pub fn drag_sub_item(&mut self, field_id: &str, from: usize, to: usize) -> bool {
        let Some(items) = self.sub_state.get_mut(field_id) else {
            return false;
        };
        if from >= items.len() || to >= items.len() || from == to {
            return false;
        }
        let item = items.remove(from);
        items.insert(to, item);
        self.selected_sub_item.insert(field_id.to_string(), to);
        true
    }

    /// Move the highlight one row. At either end the caller leaves the field.
    pub fn step_selected_sub_item(&mut self, field_id: &str, down: bool) -> SubStep {
        let len = self
            .sub_state
            .get(field_id)
            .map(|items| items.len())
            .unwrap_or(0);
        if len == 0 {
            return SubStep::Empty;
        }
        let selected = self.selected_sub_item.get(field_id).copied().unwrap_or(0);
        if selected >= len {
            self.selected_sub_item.insert(field_id.to_string(), len - 1);
            return SubStep::Moved;
        }
        if down {
            if selected + 1 >= len {
                return SubStep::AtEnd;
            }
            self.selected_sub_item
                .insert(field_id.to_string(), selected + 1);
        } else if selected == 0 {
            return SubStep::AtStart;
        } else {
            self.selected_sub_item
                .insert(field_id.to_string(), selected - 1);
        }
        SubStep::Moved
    }

    /// Copy of the highlighted item. The caller keeps the session clipboard.
    pub fn yank_selected_sub_item(&self, field_id: &str) -> Option<EditFormState> {
        let selected = self.selected_sub_item.get(field_id).copied().unwrap_or(0);
        self.sub_state.get(field_id)?.get(selected).cloned()
    }

    /// Insert a clone of `item` after the highlight. The item's form must be
    /// this list's template. Yank can be pasted more than once.
    pub fn paste_sub_item(&mut self, field_id: &str, item: &EditFormState) -> SubChange {
        let Some(field) = self.form.fields.iter().find(|field| field.id == field_id) else {
            return SubChange::Ignored;
        };
        let FieldKind::SubForm {
            template,
            max_items,
            ..
        } = field.kind
        else {
            return SubChange::Ignored;
        };
        if !std::ptr::eq(item.form, template) {
            return SubChange::WrongList;
        }
        let items_len = self
            .sub_state
            .get(field_id)
            .map(|items| items.len())
            .unwrap_or(0);
        if let Some(max) = max_items {
            if items_len >= max {
                return SubChange::AtMax(max);
            }
        }
        let selected = self.selected_sub_item.get(field_id).copied().unwrap_or(0);
        let insert_at = if items_len == 0 {
            0
        } else {
            (selected + 1).min(items_len)
        };
        self.sub_state
            .entry(field_id.to_string())
            .or_default()
            .insert(insert_at, item.clone());
        self.selected_sub_item
            .insert(field_id.to_string(), insert_at);
        SubChange::Pasted
    }
}

/// Highlight moved, or the caller should leave the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubStep {
    Moved,
    AtStart,
    AtEnd,
    Empty,
}

/// Result of a collection add, remove, or move. Toasts stay in the frontend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubChange {
    Added,
    Removed,
    MovedDown,
    MovedUp,
    Pasted,
    AtMax(usize),
    AtMin(usize),
    /// The yanked item belongs to a different list template.
    WrongList,
    Ignored,
}

pub const ITEM_COPIED: &str = "Item copied.";
pub const NOTHING_TO_COPY: &str = "Nothing to copy.";
pub const NOTHING_TO_PASTE: &str = "Nothing to paste.";

/// Toast text for a collection change. `None` stays quiet.
pub fn sub_change_message(change: SubChange) -> Option<String> {
    Some(match change {
        SubChange::Added => "Item added.".to_string(),
        SubChange::Removed => "Item removed.".to_string(),
        SubChange::MovedDown => "Moved item down.".to_string(),
        SubChange::MovedUp => "Moved item up.".to_string(),
        SubChange::Pasted => "Item pasted.".to_string(),
        SubChange::AtMax(max) => format!("Maximum {max} item(s)."),
        SubChange::AtMin(min) => format!("Must keep at least {min} item(s)."),
        SubChange::WrongList => "That item belongs to a different list.".to_string(),
        SubChange::Ignored => return None,
    })
}

// Shared option lists reused by several forms.
pub(super) const SAL_OPTIONS: &[&str] = &[
    "no-animation",
    "fade",
    "slide-up",
    "slide-down",
    "slide-left",
    "slide-right",
    "zoom-in",
    "zoom-out",
    "flip-up",
    "flip-down",
    "flip-left",
    "flip-right",
];

/// CSS-valid `data-sal-duration` steps (200–2000 ms).
pub(super) const SAL_DURATION_OPTIONS: &[&str] = &[
    "200", "250", "300", "350", "400", "450", "500", "550", "600", "650", "700", "750", "800",
    "850", "900", "950", "1000", "1050", "1100", "1150", "1200", "1250", "1300", "1350", "1400",
    "1450", "1500", "1550", "1600", "1650", "1700", "1750", "1800", "1850", "1900", "1950", "2000",
];

/// CSS-valid `data-sal-delay` steps (0–1000 ms).
pub(super) const SAL_DELAY_OPTIONS: &[&str] = &[
    "0", "50", "100", "150", "200", "250", "300", "350", "400", "450", "500", "550", "600", "650",
    "700", "750", "800", "850", "900", "950", "1000",
];

/// Clone-style SAL field pack: style, duration, delay. Duration/delay hide when
/// style is `no-animation`. Compose these three into each SAL-capable form.
pub(super) static SAL_STYLE_FIELD: FormField = FormField {
    id: "sal",
    label: "Animation",
    kind: FieldKind::Enum {
        options: SAL_OPTIONS,
        default: "no-animation",
    },
    required: true,
    visible_when: None,
};
pub(super) static SAL_DURATION_FIELD: FormField = FormField {
    id: "sal_duration",
    label: "Duration (ms)",
    kind: FieldKind::Enum {
        options: SAL_DURATION_OPTIONS,
        default: "400",
    },
    required: false,
    visible_when: Some(FieldPredicate::FieldNotEquals {
        other_id: "sal",
        value: "no-animation",
    }),
};
pub(super) static SAL_DELAY_FIELD: FormField = FormField {
    id: "sal_delay",
    label: "Delay (ms)",
    kind: FieldKind::Enum {
        options: SAL_DELAY_OPTIONS,
        default: "0",
    },
    required: false,
    visible_when: Some(FieldPredicate::FieldNotEquals {
        other_id: "sal",
        value: "no-animation",
    }),
};

pub(super) const LINK_TARGET_OPTIONS: &[&str] = &["_self", "_blank"];

pub(super) const BUTTON_STYLE_OPTIONS: &[&str] = &["-primary", "-secondary", "-tertiary", "-ghost"];

pub(super) const MEDIA_KIND_OPTIONS: &[&str] = &["none", "image", "oembed", "local-video"];
pub(super) const BOOL_OPTIONS: &[&str] = &["false", "true"];

pub(super) static MEDIA_KIND_FIELD: FormField = FormField {
    id: "media_kind",
    label: "Media",
    kind: FieldKind::Enum {
        options: MEDIA_KIND_OPTIONS,
        default: "image",
    },
    required: true,
    visible_when: None,
};
pub(super) static MEDIA_IMAGE_URL_FIELD: FormField = FormField {
    id: "media_image_url",
    label: "Image URL",
    kind: FieldKind::Url { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "image",
    }),
};
pub(super) static MEDIA_IMAGE_ALT_FIELD: FormField = FormField {
    id: "media_image_alt",
    label: "Image Alt",
    kind: FieldKind::Text { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "image",
    }),
};
pub(super) static MEDIA_OEMBED_URL_FIELD: FormField = FormField {
    id: "media_oembed_url",
    label: "YouTube or Vimeo URL",
    kind: FieldKind::Url { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "oembed",
    }),
};
pub(super) static MEDIA_LG_MP4_FIELD: FormField = FormField {
    id: "media_lg_mp4",
    label: "Large MP4",
    kind: FieldKind::Url { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "local-video",
    }),
};
pub(super) static MEDIA_SM_MP4_FIELD: FormField = FormField {
    id: "media_sm_mp4",
    label: "Small MP4 (optional)",
    kind: FieldKind::Url { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "local-video",
    }),
};
pub(super) static MEDIA_POSTER_FIELD: FormField = FormField {
    id: "media_poster",
    label: "Poster image",
    kind: FieldKind::Url { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "local-video",
    }),
};
pub(super) static MEDIA_NAME_FIELD: FormField = FormField {
    id: "media_name",
    label: "Accessible name",
    kind: FieldKind::Text { default: "" },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "local-video",
    }),
};
pub(super) static MEDIA_LOOP_FIELD: FormField = FormField {
    id: "media_loop",
    label: "Loop",
    kind: FieldKind::Enum {
        options: BOOL_OPTIONS,
        default: "false",
    },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "local-video",
    }),
};
pub(super) static MEDIA_AUTOPLAY_FIELD: FormField = FormField {
    id: "media_autoplay",
    label: "Autoplay",
    kind: FieldKind::Enum {
        options: BOOL_OPTIONS,
        default: "false",
    },
    required: false,
    visible_when: Some(FieldPredicate::FieldEquals {
        other_id: "media_kind",
        value: "local-video",
    }),
};

pub(super) const ROBOTS_OPTIONS: &[&str] = &[
    "index, follow",
    "noindex, follow",
    "index, nofollow",
    "noindex, nofollow",
];

pub(super) const SCHEMA_OPTIONS: &[&str] = &[
    "WebPage",
    "Article",
    "BlogPosting",
    "AboutPage",
    "ContactPage",
    "CollectionPage",
    "Organization",
    "LocalBusiness",
    "Product",
    "Service",
];

pub(super) const DATED_SCHEMA_OPTIONS: &[&str] = &["Article", "BlogPosting"];

pub(super) const HERO_CLASS_OPTIONS: &[&str] = &[
    "-contained",
    "-contained-md",
    "-contained-lg",
    "-contained-xl",
    "-contained-xxl",
    "-full-full",
    "-full-contained",
    "-full-contained-md",
    "-full-contained-lg",
    "-full-contained-xl",
    "-full-contained-xxl",
];

pub(super) const SECTION_CLASS_OPTIONS: &[&str] = &[
    "-full-full",
    "-full-contained",
    "-full-xxl",
    "-full-xl",
    "-full-lg",
    "-full-md",
    "-xxl",
    "-xl",
    "-lg",
    "-md",
];

pub(super) const ITEM_BOX_CLASS_OPTIONS: &[&str] = &["no-box", "l-box", "ll-box"];

pub(super) const SECTION_BG_OPTIONS: &[&str] = &["none", "-bg-muted"];
pub(super) const SECTION_PADDING_OPTIONS: &[&str] = &["default", "-no-padding"];

pub(super) const HERO_OVERLAY_OPTIONS: &[&str] = &["none", "-overlay-light", "-overlay-dark"];
pub(super) const HERO_COPY_POSITION_OPTIONS: &[&str] = &["-left", "-center", "-right"];

pub(super) const SPACER_SIZE_OPTIONS: &[&str] = &["-sm", "-md", "-lg", "-xl", "-xxl", "-xxxl"];
pub(super) const TABS_ORIENTATION_OPTIONS: &[&str] = &["-horizontal", "-vertical"];
pub(super) const HEADING_LEVEL_OPTIONS: &[&str] = &["2", "3", "4", "5", "6"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_options_follow_the_model_enum() {
        let labels: Vec<_> = crate::model::SchemaType::ALL
            .iter()
            .map(|kind| kind.as_str())
            .collect();
        assert_eq!(labels, SCHEMA_OPTIONS);
    }

    #[test]
    fn publish_date_shows_for_article_and_blog_posting_only() {
        let mut state = EditFormState::new(&PAGE_HEAD_FORM);
        let visible = |form: &EditFormState, id: &str| {
            form.form
                .fields
                .iter()
                .find(|field| field.id == id)
                .map(|field| form.field_visible(field))
                .unwrap_or(false)
        };
        state.set("schema_type", "WebPage");
        assert!(!visible(&state, "publish_date"));
        assert!(!visible(&state, "modified_date"));
        state.set("schema_type", "BlogPosting");
        assert!(visible(&state, "publish_date"));
        assert!(visible(&state, "modified_date"));
        state.set("schema_type", "Article");
        assert!(visible(&state, "publish_date"));
        state.set("schema_type", "AboutPage");
        assert!(!visible(&state, "publish_date"));
    }

    #[test]
    fn sal_duration_and_delay_hide_when_no_animation() {
        let mut state = EditFormState::new(&IMAGE_FORM);
        let visible = |s: &EditFormState, id: &str| {
            s.form
                .fields
                .iter()
                .find(|f| f.id == id)
                .map(|f| s.field_visible(f))
                .unwrap_or(false)
        };
        assert!(visible(&state, "sal"));
        assert!(!visible(&state, "sal_duration"));
        assert!(!visible(&state, "sal_delay"));
        state.set("sal", "fade");
        assert!(visible(&state, "sal"));
        assert!(visible(&state, "sal_duration"));
        assert!(visible(&state, "sal_delay"));
        state.set("sal", "no-animation");
        assert!(!visible(&state, "sal_duration"));
        assert!(!visible(&state, "sal_delay"));
    }

    #[test]
    fn yank_paste_stays_on_the_same_list_and_step_stops_at_the_ends() {
        let mut card = EditFormState::new(&CARD_FORM);
        assert_eq!(card.add_selected_sub_item("items"), SubChange::Added);
        card.sub_state.get_mut("items").unwrap()[0].set("child_title", "Alpha");
        assert_eq!(card.add_selected_sub_item("items"), SubChange::Added);
        card.sub_state.get_mut("items").unwrap()[1].set("child_title", "Beta");
        assert_eq!(card.step_selected_sub_item("items", true), SubStep::AtEnd);
        assert_eq!(card.step_selected_sub_item("items", false), SubStep::Moved);
        assert_eq!(card.selected_sub_item["items"], 0);
        assert_eq!(
            card.step_selected_sub_item("items", false),
            SubStep::AtStart
        );
        let yanked = card.yank_selected_sub_item("items").unwrap();
        assert_eq!(yanked.get("child_title"), "Alpha");
        assert_eq!(card.paste_sub_item("items", &yanked), SubChange::Pasted);
        assert_eq!(card.paste_sub_item("items", &yanked), SubChange::Pasted);
        let titles: Vec<_> = card.sub_state["items"]
            .iter()
            .map(|item| item.get("child_title").to_string())
            .collect();
        assert_eq!(titles, vec!["Alpha", "Alpha", "Alpha", "Beta"]);

        let mut accordion = EditFormState::new(&ACCORDION_FORM);
        assert_eq!(
            accordion.paste_sub_item("items", &yanked),
            SubChange::WrongList
        );
        assert!(accordion.sub_state["items"].is_empty());
        assert_eq!(
            sub_change_message(SubChange::WrongList).as_deref(),
            Some("That item belongs to a different list.")
        );
        assert_eq!(
            sub_change_message(SubChange::Pasted).as_deref(),
            Some("Item pasted.")
        );
        assert_eq!(sub_change_message(SubChange::Ignored), None);
    }

    #[test]
    fn media_fields_follow_kind() {
        let mut state = EditFormState::new(&BANNER_FORM);
        let visible = |s: &EditFormState, id: &str| {
            s.form
                .fields
                .iter()
                .find(|f| f.id == id)
                .map(|f| s.field_visible(f))
                .unwrap_or(false)
        };
        assert!(visible(&state, "media_kind"));
        assert!(visible(&state, "media_image_url"));
        assert!(!visible(&state, "media_oembed_url"));
        assert!(!visible(&state, "media_lg_mp4"));
        state.set("media_kind", "oembed");
        assert!(!visible(&state, "media_image_url"));
        assert!(visible(&state, "media_oembed_url"));
        state.set("media_kind", "local-video");
        assert!(visible(&state, "media_lg_mp4"));
        assert!(visible(&state, "media_name"));
        assert!(!visible(&state, "media_image_url"));
        state.set("media_kind", "none");
        assert!(!visible(&state, "media_image_url"));
        assert!(!visible(&state, "media_oembed_url"));
        assert!(!visible(&state, "media_lg_mp4"));
    }

    #[test]
    fn empty_required_fields_name_visible_blanks_only() {
        let mut cta = EditFormState::new(&CTA_FORM);
        cta.set("parent_image_url", "  ");
        cta.set("parent_image_alt", "");
        cta.set("parent_title", "Title");
        cta.set("parent_subtitle", "");
        cta.set("parent_copy", " ");
        let ids: Vec<_> = cta
            .empty_required_fields()
            .into_iter()
            .map(|(_, id, label)| (id, label))
            .collect();
        assert_eq!(
            ids,
            vec![
                ("parent_image_url", "Image URL"),
                ("parent_image_alt", "Image Alt"),
            ]
        );

        let mut hero = EditFormState::new(&HERO_FORM);
        hero.set("parent_subtitle", "   ");
        hero.set("media_kind", "none");
        hero.set("parent_image_class", "");
        let ids: Vec<_> = hero
            .empty_required_fields()
            .into_iter()
            .map(|(_, id, _)| id)
            .collect();
        assert_eq!(ids, vec!["parent_title"]);

        let card = EditFormState::new(&CARD_FORM);
        let ids: Vec<_> = card
            .empty_required_fields()
            .into_iter()
            .map(|(_, id, _)| id)
            .collect();
        assert_eq!(ids, vec!["items"]);
    }

    #[test]
    fn copyright_field_tells_authors_to_use_the_year_token() {
        let label = FOOTER_FORM
            .fields
            .iter()
            .find(|field| field.id == "copyright")
            .map(|field| field.label)
            .expect("copyright field");
        assert!(label.contains("enter the year as [[YYYY]]"), "{label}");
        assert!(label.contains("dynamically replaced"), "{label}");
    }

    #[test]
    fn hero_form_visual_fields_follow_links() {
        let ids: Vec<&str> = HERO_FORM.fields.iter().map(|f| f.id).collect();
        let links = ids.iter().position(|id| *id == "links").expect("links");
        assert_eq!(
            &ids[links + 1..],
            &["overlay", "copy_position", "id", "aria_label"]
        );
    }
}
