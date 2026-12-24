//! Dispatch and FormEdit painting.
use super::super::*;
use ratatui::layout::Alignment;
use ratatui::text::{Line, Span};

/// `Label:` plus a bold asterisk when the field is required.
/// The mark keeps `required_fg` (theme error) so it stays distinct from the label color.
pub(super) fn form_field_label_line(
    label: &str,
    required: bool,
    label_style: Style,
    required_fg: Color,
) -> Line<'static> {
    let mut spans = vec![Span::styled(format!("{label}:"), label_style)];
    if required {
        spans.push(Span::styled(
            " *",
            label_style.fg(required_fg).add_modifier(Modifier::BOLD),
        ));
    }
    Line::from(spans)
}

impl App {
    /// Check if any modal is currently open
    #[allow(dead_code)]
    pub(in crate::tui) fn is_modal_open(&self) -> bool {
        self.modal.is_some()
    }

    pub(in crate::tui) fn render_modal(&self, frame: &mut ratatui::Frame) {
        *self.form_scrollbar_track.borrow_mut() = ScrollbarTrack::default();
        *self.textarea_scrollbar_track.borrow_mut() = ScrollbarTrack::default();
        if let Some(modal) = &self.modal {
            self.render_unified_modal(frame, modal);
        }
    }

    pub(in crate::tui) fn render_unified_modal(&self, frame: &mut ratatui::Frame, modal: &Modal) {
        match modal {
            Modal::ComponentPicker { query, selected } => {
                self.render_component_picker_unified(frame, query, *selected);
            }
            Modal::SavePrompt { path } => {
                self.render_save_prompt_unified(frame, path);
            }
            Modal::FormEdit {
                state,
                cursor_pos,
                selection_anchor,
                scroll_offset,
                ..
            } => {
                self.render_form_edit_modal(
                    frame,
                    state,
                    *cursor_pos,
                    *selection_anchor,
                    *scroll_offset,
                );
            }
            Modal::TemplatePicker { selected } => {
                self.render_template_picker_modal(frame, *selected);
            }
            Modal::ExportPathPrompt { path } => {
                self.render_export_path_prompt(frame, path);
            }
            Modal::PreviewPathPrompt { path } => {
                self.render_preview_path_prompt(frame, path);
            }
            Modal::RenamePagePrompt { title, page_idx } => {
                self.render_rename_page_prompt(frame, title, *page_idx);
            }
            Modal::ConfirmPrompt { message, .. } => {
                self.render_confirm_prompt(frame, message);
            }
            Modal::ValidationErrors {
                errors,
                scroll_offset,
            } => {
                self.render_validation_errors_modal(frame, errors, *scroll_offset);
            }
            Modal::ImagePicker { state } => self.render_image_picker_modal(frame, state),
            Modal::PagePicker { state } => self.render_page_picker_modal(frame, state),
            Modal::OpenSite { query, selected } => {
                let items = self.open_site_item_labels(query);
                self.render_filter_list_modal(
                    frame,
                    "Open site",
                    query,
                    &items,
                    *selected,
                    "Type a path | Up/Down: select | Enter: open | Esc: quit",
                );
            }
            Modal::Find { query, selected } => {
                let items = self.find_item_labels(query);
                self.render_filter_list_modal(
                    frame,
                    "Find in site",
                    query,
                    &items,
                    *selected,
                    "Type to search | Up/Down: select | Enter: jump | Esc: cancel",
                );
            }
            Modal::Palette { query, selected } => {
                let items = self.palette_item_labels(query);
                self.render_filter_list_modal(
                    frame,
                    "Command palette",
                    query,
                    &items,
                    *selected,
                    "Type to filter | Up/Down: select | Enter: run | Esc: cancel",
                );
            }
            Modal::PageHealth {
                items,
                scroll_offset,
            } => self.render_page_health_modal(frame, items, *scroll_offset),
        }
    }

    /// Nested collection edits show Home › Section 2 › Column 1 › Card › Item 3.
    fn form_window_title(&self, state: &editform::EditFormState) -> String {
        let Some(Modal::FormEdit { drill_stack, .. }) = &self.modal else {
            return format!("Edit Item -- {}", state.form.title);
        };
        if drill_stack.is_empty() || self.site.pages.is_empty() {
            return format!("Edit Item -- {}", state.form.title);
        }
        let page = self.current_page();
        let page_title = {
            let title = page.head.title.trim();
            if title.is_empty() {
                page.slug.clone()
            } else {
                title.to_string()
            }
        };
        let mut parts = vec![page_title];
        if self.selected_region == SelectedRegion::Page {
            if let Some(PageNode::Section(_)) = page.nodes.get(self.selected_node) {
                let section_n = page
                    .nodes
                    .iter()
                    .take(self.selected_node + 1)
                    .filter(|node| matches!(node, PageNode::Section(_)))
                    .count();
                parts.push(format!("Section {section_n}"));
                parts.push(format!("Column {}", self.selected_column + 1));
            }
        }
        let component_id = drill_stack
            .first()
            .map(|frame| frame.parent_state.form.title)
            .unwrap_or(state.form.title);
        parts.push(short_framework_name(component_id));
        if let Some(frame) = drill_stack.last() {
            parts.push(format!("Item {}", frame.item_idx + 1));
        }
        parts.join(" › ")
    }

    pub(in crate::tui) fn render_form_edit_modal(
        &self,
        frame: &mut ratatui::Frame,
        state: &editform::EditFormState,
        cursor_pos: usize,
        selection_anchor: Option<usize>,
        scroll_offset: u16,
    ) {
        self.form_expand_hits.borrow_mut().clear();
        self.form_browse_hits.borrow_mut().clear();
        if self.form_textarea_expanded {
            self.render_textarea_expand_modal(frame, state, cursor_pos, selection_anchor);
            return;
        }

        // 80% keeps `Left/Right: choices` and `* required` on one help row at 120 columns.
        let area = centered_rect(80, 80, frame.area());
        frame.render_widget(Clear, area);

        // Outer border + title with solid modal background.
        let outer = Block::default()
            .title(format!(" {} ", self.form_window_title(state)))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.theme.modal_labels))
            .title_style(
                Style::default()
                    .fg(self.theme.modal_labels)
                    .add_modifier(Modifier::BOLD),
            )
            .style(Style::default().bg(self.theme.modal_background));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);
        if inner.height < 3 || inner.width < 6 {
            return;
        }

        // Help row at the very top of the content area.
        let help_rect = Rect::new(inner.x, inner.y, inner.width, 1);
        let focused_kind = state
            .form
            .fields
            .get(state.focused_field)
            .map(|field| &field.kind);
        let focused_is_textarea =
            matches!(focused_kind, Some(editform::FieldKind::Textarea { .. }));
        let focused_is_enum = matches!(focused_kind, Some(editform::FieldKind::Enum { .. }));
        let focused_is_subform = matches!(focused_kind, Some(editform::FieldKind::SubForm { .. }));
        let help_text = if focused_is_subform {
            "Ctrl+A: add | Ctrl+D: delete | Ctrl+J/K: move | y: yank | p: paste | Enter: edit | Esc: cancel"
        } else if focused_is_textarea {
            "Tab: fields | Ctrl+E: expand | Ctrl+S: save | Ctrl+Z: undo | Esc: cancel"
        } else if focused_is_enum {
            "Tab: fields | Left/Right: choices | Ctrl+S: save | Ctrl+Z: undo | Esc: cancel"
        } else {
            "Tab: fields | Ctrl+S: save | Ctrl+Z: undo | Esc: cancel"
        };
        let help_style = Style::default()
            .fg(self.theme.modal_labels)
            .bg(self.theme.modal_background)
            .add_modifier(Modifier::BOLD);
        let show_required_legend = state
            .form
            .fields
            .iter()
            .any(|field| field.required && state.field_visible(field));
        let legend = "* required";
        let help_width = help_rect.width as usize;
        let help_len = help_text.chars().count();
        let mut help_spans = vec![Span::styled(help_text, help_style)];
        if show_required_legend && help_width > help_len + legend.chars().count() + 2 {
            let gap = help_width - help_len - legend.chars().count();
            help_spans.push(Span::styled(" ".repeat(gap), help_style));
            help_spans.push(Span::styled("*", help_style.fg(self.theme.error)));
            help_spans.push(Span::styled(" required", help_style));
        }
        frame.render_widget(Paragraph::new(Line::from(help_spans)), help_rect);

        // Content area begins 2 rows below (help + spacer). Reserve 1 col for scrollbar.
        if inner.height < 4 {
            return;
        }
        let content_top = inner.y.saturating_add(2);
        let content_height = inner.height.saturating_sub(2);
        let scrollbar_col = inner.x.saturating_add(inner.width.saturating_sub(1));
        let content_rect = Rect::new(
            inner.x,
            content_top,
            inner.width.saturating_sub(1),
            content_height,
        );

        // Build virtual field layout: each entry holds (field_idx, label_y, box_y, box_height).
        #[derive(Clone, Copy)]
        struct Slot {
            idx: usize,
            label_y: u16,
            box_y: u16,
            box_height: u16,
        }
        let mut slots: Vec<Slot> = Vec::new();
        let mut virt_y: u16 = 0;
        for (idx, field) in state.form.fields.iter().enumerate() {
            if !state.field_visible(field) {
                continue;
            }
            let content_rows: u16 = match &field.kind {
                editform::FieldKind::Textarea { rows, .. } => {
                    let max_rows = textarea_max_rows_for_window(content_height);
                    textarea_display_rows(
                        state.get(field.id),
                        (*rows).max(1),
                        Some(content_rect.width.saturating_sub(2)),
                        max_rows,
                    )
                }
                editform::FieldKind::SubForm { .. } => {
                    let items_len = state.sub_state.get(field.id).map(|v| v.len()).unwrap_or(0);
                    // header line + one row per item (at least 1 placeholder row)
                    (1 + items_len.max(1)) as u16
                }
                _ => 1,
            };
            let box_height = content_rows.saturating_add(2); // +2 for borders
            let label_y = virt_y;
            let box_y = virt_y.saturating_add(1);
            slots.push(Slot {
                idx,
                label_y,
                box_y,
                box_height,
            });
            virt_y = virt_y.saturating_add(1 + box_height + 1); // label + box + blank separator
        }
        let total_height = virt_y;
        let max_scroll = total_height.saturating_sub(content_height);
        let scroll = scroll_offset.min(max_scroll);

        // Refresh the per-frame click-to-focus cache for this modal.
        self.modal_field_areas.borrow_mut().clear();

        for slot in &slots {
            let field = &state.form.fields[slot.idx];
            let focused = slot.idx == state.focused_field;
            let label_screen = slot.label_y as i32 - scroll as i32;
            let box_top_screen = slot.box_y as i32 - scroll as i32;
            let box_bottom_screen = box_top_screen + slot.box_height as i32;
            // Skip entries entirely outside the content window.
            if box_bottom_screen <= 0 || label_screen >= content_height as i32 {
                continue;
            }

            // Label row.
            if label_screen >= 0 && label_screen < content_height as i32 {
                let label_rect = Rect::new(
                    content_rect.x,
                    content_rect.y + label_screen as u16,
                    content_rect.width,
                    1,
                );
                let label_color = if focused {
                    self.theme.text_active_focus
                } else {
                    self.theme.text_labels
                };
                let label_mod = if focused {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                };
                let is_textarea = matches!(field.kind, editform::FieldKind::Textarea { .. });
                let expand = "[Expand]";
                let expand_len = expand.len() as u16;
                let label_style = Style::default()
                    .fg(label_color)
                    .bg(self.theme.modal_background)
                    .add_modifier(label_mod);
                let label_line = form_field_label_line(
                    field.label,
                    field.required,
                    label_style,
                    self.theme.error,
                );
                if is_textarea && content_rect.width > expand_len + 2 {
                    let expand_x = content_rect
                        .x
                        .saturating_add(content_rect.width.saturating_sub(expand_len));
                    let label_width = content_rect.width.saturating_sub(expand_len + 1);
                    frame.render_widget(
                        Paragraph::new(label_line.clone()),
                        Rect {
                            width: label_width,
                            ..label_rect
                        },
                    );
                    frame.render_widget(
                        Paragraph::new(expand).style(
                            Style::default()
                                .fg(self.theme.modal_labels)
                                .bg(self.theme.modal_background)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Rect {
                            x: expand_x,
                            y: label_rect.y,
                            width: expand_len,
                            height: 1,
                        },
                    );
                    self.form_expand_hits.borrow_mut().push((
                        slot.idx,
                        Rect {
                            x: expand_x,
                            y: label_rect.y,
                            width: expand_len,
                            height: 1,
                        },
                    ));
                } else {
                    frame.render_widget(Paragraph::new(label_line), label_rect);
                }
            }

            // Input box. Textareas may be taller than the current viewport, so
            // clamp the drawn box instead of dropping it entirely.
            if box_top_screen >= 0 && box_top_screen < content_height as i32 {
                let border_color = if self.form_invalid_field_ids.iter().any(|id| id == field.id) {
                    self.theme.error
                } else if focused {
                    self.theme.input_border_focus
                } else {
                    self.theme.input_border_default
                };
                let visible_box_height = slot
                    .box_height
                    .min(content_height.saturating_sub(box_top_screen as u16));
                if visible_box_height < 3 {
                    continue;
                }
                let box_rect = Rect::new(
                    content_rect.x,
                    content_rect.y + box_top_screen as u16,
                    content_rect.width,
                    visible_box_height,
                );
                let show_browse = matches!(field.kind, editform::FieldKind::Url { .. })
                    && App::url_field_opens_file_picker(field.id)
                    && box_rect.width >= 20;
                let (input_rect, browse_rect) = if show_browse {
                    let chunks = Layout::default()
                        .direction(Direction::Horizontal)
                        .constraints([Constraint::Min(8), Constraint::Length(10)])
                        .split(box_rect);
                    (chunks[0], Some(chunks[1]))
                } else {
                    (box_rect, None)
                };
                let field_block = Block::default()
                    .borders(Borders::ALL)
                    .border_style(
                        Style::default()
                            .fg(border_color)
                            .bg(self.theme.modal_background),
                    )
                    .style(Style::default().bg(self.theme.modal_background));
                let inner_rect = field_block.inner(input_rect);
                frame.render_widget(field_block, input_rect);
                self.modal_field_areas
                    .borrow_mut()
                    .push((slot.idx, input_rect));
                self.render_form_field_value(
                    frame,
                    field,
                    state,
                    cursor_pos,
                    selection_anchor,
                    focused,
                    inner_rect,
                );
                if let Some(browse) = browse_rect {
                    let browse_widget = Paragraph::new(Line::from(Span::styled(
                        "…",
                        Style::default().fg(self.theme.input_text_default),
                    )))
                    .alignment(Alignment::Center)
                    .style(Style::default().bg(self.theme.modal_background))
                    .block(
                        Block::default()
                            .title(Line::from(vec![Span::styled(
                                " Browse ",
                                Style::default().fg(self.theme.modal_labels),
                            )]))
                            .borders(Borders::ALL)
                            .border_style(
                                Style::default()
                                    .fg(self.theme.input_border_default)
                                    .bg(self.theme.modal_background),
                            )
                            .style(Style::default().bg(self.theme.modal_background)),
                    );
                    frame.render_widget(browse_widget, browse);
                    self.form_browse_hits.borrow_mut().push((slot.idx, browse));
                }
            }
        }

        // Scrollbar on the right column when content exceeds window.
        if total_height > content_height {
            let track = Rect::new(scrollbar_col, content_top, 1, content_height);
            *self.form_scrollbar_track.borrow_mut() = ScrollbarTrack {
                rect: track,
                total: total_height as usize,
                visible: content_height as usize,
            };
            paint_scrollbar(
                frame,
                track,
                scroll as usize,
                total_height as usize,
                content_height as usize,
                self.theme.scrollbar,
                self.theme.scrollbar_hover,
                self.theme.modal_background,
            );
        }
    }

    pub(in crate::tui) fn render_textarea_expand_modal(
        &self,
        frame: &mut ratatui::Frame,
        state: &editform::EditFormState,
        cursor_pos: usize,
        selection_anchor: Option<usize>,
    ) {
        let Some(field) = state.form.fields.get(state.focused_field) else {
            return;
        };
        let area = centered_rect(94, 90, frame.area());
        frame.render_widget(Clear, area);
        let title_style = Style::default()
            .fg(self.theme.modal_labels)
            .add_modifier(Modifier::BOLD);
        let label_line =
            form_field_label_line(field.label, field.required, title_style, self.theme.error);
        let mut title_spans = vec![Span::styled(" ", title_style)];
        title_spans.extend(label_line.spans);
        title_spans.push(Span::styled(" -- expanded ", title_style));
        let outer = Block::default()
            .title(Line::from(title_spans))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.theme.modal_labels))
            .title_style(title_style)
            .style(Style::default().bg(self.theme.modal_background));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);
        if inner.height < 4 || inner.width < 8 {
            return;
        }

        let help_rect = Rect::new(inner.x, inner.y, inner.width, 1);
        frame.render_widget(
            Paragraph::new(
                "Esc: back to form | Ctrl+S: save | Ctrl+Z: undo | Shift+arrows/drag: select | Ctrl+A: all | Enter: newline",
            )
            .style(
                Style::default()
                    .fg(self.theme.modal_labels)
                    .bg(self.theme.modal_background)
                    .add_modifier(Modifier::BOLD),
            ),
            help_rect,
        );

        let box_rect = Rect::new(
            inner.x,
            inner.y.saturating_add(2),
            inner.width,
            inner.height.saturating_sub(2),
        );
        if box_rect.height < 3 {
            return;
        }
        let border_fg = if self.form_invalid_field_ids.iter().any(|id| id == field.id) {
            self.theme.error
        } else {
            self.theme.input_border_focus
        };
        let field_block = Block::default()
            .borders(Borders::ALL)
            .border_style(
                Style::default()
                    .fg(border_fg)
                    .bg(self.theme.modal_background),
            )
            .style(Style::default().bg(self.theme.modal_background));
        let inner_rect = field_block.inner(box_rect);
        frame.render_widget(field_block, box_rect);
        self.modal_field_areas.borrow_mut().clear();
        self.modal_field_areas
            .borrow_mut()
            .push((state.focused_field, box_rect));
        self.render_form_field_value(
            frame,
            field,
            state,
            cursor_pos,
            selection_anchor,
            true,
            inner_rect,
        );
    }

    pub(in crate::tui) fn render_form_field_value(
        &self,
        frame: &mut ratatui::Frame,
        field: &editform::FormField,
        state: &editform::EditFormState,
        cursor_pos: usize,
        selection_anchor: Option<usize>,
        focused: bool,
        rect: Rect,
    ) {
        let text_color = if focused {
            self.theme.input_text_focus
        } else {
            self.theme.input_text_default
        };
        let value_style = Style::default()
            .fg(text_color)
            .bg(self.theme.modal_background);
        let selected_style = Style::default()
            .fg(self.theme.text_inverse)
            .bg(self.theme.selection);
        let sel = if focused {
            selection_range(selection_anchor, cursor_pos)
        } else {
            None
        };

        match &field.kind {
            editform::FieldKind::Text { .. } | editform::FieldKind::Url { .. } => {
                let value = state.get(field.id);
                let pos = if focused { cursor_pos } else { 0 };
                let (scroll, visible) = single_line_visible(value, pos, rect.width);
                let line = Line::from(spans_with_selection(
                    &visible,
                    scroll,
                    sel,
                    value_style,
                    selected_style,
                ));
                frame.render_widget(Paragraph::new(line), rect);
            }
            editform::FieldKind::Textarea { .. } => {
                let value = state.get(field.id);
                if focused {
                    if self.form_textarea_view_field.get() != Some(state.focused_field) {
                        self.form_textarea_view_field.set(Some(state.focused_field));
                        *self.form_textarea_vscroll.borrow_mut() = 0;
                        self.form_textarea_follow_cursor.set(true);
                    }
                }
                let vscroll = *self.form_textarea_vscroll.borrow();
                let follow = focused && self.form_textarea_follow_cursor.get();
                let layout = textarea_layout(
                    value,
                    cursor_pos,
                    focused,
                    rect.width,
                    rect.height,
                    vscroll,
                    follow,
                );
                if focused {
                    *self.form_textarea_vscroll.borrow_mut() = layout.first_visible_row;
                }
                let text_rect = if layout.has_scrollbar {
                    Rect {
                        width: rect.width.saturating_sub(1),
                        ..rect
                    }
                } else {
                    rect
                };
                let rows = textarea_visual_rows(value, Some(layout.wrap_width));
                let mut lines: Vec<Line> = rows
                    .iter()
                    .skip(layout.first_visible_row)
                    .take(layout.visible_rows)
                    .map(|row| {
                        let row_text = value
                            .chars()
                            .skip(row.start)
                            .take(row.len)
                            .collect::<String>();
                        Line::from(spans_with_selection(
                            &row_text,
                            row.start,
                            sel,
                            value_style,
                            selected_style,
                        ))
                    })
                    .collect();
                while lines.len() < layout.visible_rows {
                    lines.push(Line::from(""));
                }
                frame.render_widget(Paragraph::new(lines), text_rect);
                if layout.has_scrollbar {
                    let track = Rect {
                        x: rect.x + rect.width.saturating_sub(1),
                        y: rect.y,
                        width: 1,
                        height: rect.height,
                    };
                    if focused {
                        *self.textarea_scrollbar_track.borrow_mut() = ScrollbarTrack {
                            rect: track,
                            total: layout.total_rows,
                            visible: layout.visible_rows,
                        };
                    }
                    render_textarea_scrollbar(
                        frame,
                        track,
                        layout.first_visible_row,
                        layout.visible_rows,
                        layout.total_rows,
                        self.theme.scrollbar,
                        self.theme.modal_background,
                    );
                }
            }
            editform::FieldKind::Enum { options, .. } => {
                let value = state.get(field.id);
                let display = format!("< {} >", value);
                let mut style = value_style;
                if !options.iter().any(|o| *o == value) {
                    style = Style::default()
                        .fg(self.theme.error)
                        .bg(self.theme.modal_background);
                }
                frame.render_widget(Paragraph::new(display).style(style), rect);
            }
            editform::FieldKind::OptionalLinkTriple { .. } => {
                // Reserved — hero migration uses 3 flat fields instead.
            }
            editform::FieldKind::SubForm {
                summary_field_id, ..
            } => {
                let items = state.sub_state.get(field.id).cloned().unwrap_or_default();
                let selected = state.selected_sub_item.get(field.id).copied().unwrap_or(0);
                let mut lines: Vec<String> = Vec::new();
                lines.push(format!("{} item(s) — Ctrl+A add · Enter edit", items.len()));
                if items.is_empty() {
                    lines.push("  (Ctrl+A to add)".to_string());
                } else {
                    for (i, item) in items.iter().enumerate() {
                        let summary = item
                            .values
                            .get(*summary_field_id)
                            .cloned()
                            .unwrap_or_default();
                        let summary = if summary.trim().is_empty() {
                            "(untitled)".to_string()
                        } else {
                            summary
                        };
                        let marker = if focused && i == selected { ">" } else { " " };
                        lines.push(format!("  {} {}. {}", marker, i + 1, summary));
                    }
                }
                frame.render_widget(Paragraph::new(lines.join("\n")).style(value_style), rect);
            }
        }
    }
}
