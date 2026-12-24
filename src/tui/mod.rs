use std::collections::HashSet;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

pub(super) use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
pub(super) use dd_siteforge_core::model::{PageNode, SectionColumn, Site};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
pub(super) use ratatui::layout::{Constraint, Direction, Layout, Rect};
pub(super) use ratatui::style::{Color, Modifier, Style};
pub(super) use ratatui::widgets::{
    Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
pub(super) const AUTOSAVE_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
pub(super) const TOAST_TTL: std::time::Duration = std::time::Duration::from_secs(5);
pub(super) const TEXTAREA_MAX_DISPLAY_ROWS: u16 = 35;
pub(super) const DOUBLE_CLICK_THRESHOLD_MS: u128 = 420;

/// One-level text undo for the open FormEdit field.
pub(super) struct FormTextUndo {
    pub(super) field_id: String,
    pub(super) value: String,
    pub(super) cursor_pos: usize,
    pub(super) selection_anchor: Option<usize>,
}

mod busy;
mod details;
mod draw;
pub use dd_siteforge_core::cursor;
pub use dd_siteforge_core::editform;
mod events;
mod find;
mod form_textarea;
mod grunt;
mod help;
mod keys;
mod modals;
mod open_site;
mod pages;
mod palette;
mod scrollbar;
mod settings;
mod terminal;
#[cfg(test)]
mod tests;
mod theme;
mod toast_chrome;
mod tree;
mod util;

use dd_siteforge_core::component_kind::ComponentKind;
use details::*;
use form_textarea::*;
use help::*;
use modals::*;
use scrollbar::*;
use theme::*;
use tree::*;
use util::*;

#[allow(dead_code)]
pub fn run_tui(site: Site, path: Option<PathBuf>) -> anyhow::Result<()> {
    let (theme, theme_source, load_warning) = AppTheme::load();
    let app = App::new(site, path, theme, theme_source, load_warning.clone());
    launch_app(app, load_warning)
}

pub fn run_tui_restored(
    site: Site,
    path: PathBuf,
    page: usize,
    tree_row: usize,
    region: &str,
) -> anyhow::Result<()> {
    let (theme, theme_source, load_warning) = AppTheme::load();
    let mut app = App::new(site, Some(path), theme, theme_source, load_warning.clone());
    app.restore_selection(page, tree_row, open_site::region_from_name(region));
    launch_app(app, load_warning)
}

pub fn run_tui_open_picker() -> anyhow::Result<()> {
    let (theme, theme_source, load_warning) = AppTheme::load();
    let mut app = App::new(
        Site::starter(),
        None,
        theme,
        theme_source,
        load_warning.clone(),
    );
    app.awaiting_site = true;
    app.open_site_picker();
    launch_app(app, load_warning)
}

fn launch_app(mut app: App, load_warning: Option<String>) -> anyhow::Result<()> {
    let guard = terminal::TerminalGuard::enter()?;
    app.input_mode = guard.input_mode();
    let mut stdout = io::stdout();
    let backend = CrosstermBackend::new(stdout.by_ref());
    let mut terminal = Terminal::new(backend)?;

    if let Some(msg) = load_warning {
        app.push_toast(ToastLevel::Warning, msg);
    }
    let run_res = app.run(&mut terminal);
    app.persist_session();
    let _ = terminal.show_cursor();
    drop(guard);

    run_res
}

fn detect_tmux() -> bool {
    if cfg!(test) {
        return false;
    }
    dd_siteforge_core::commands::tmux_var_is_set(std::env::var("TMUX").ok().as_deref())
}

fn load_gui_window() -> (bool, bool) {
    if cfg!(test) {
        return (true, false);
    }
    let path = dd_siteforge_core::scaffold::config_scaffold_dir().join("gui.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return (true, false);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (true, false);
    };
    let vim = value
        .get("vim_keys")
        .and_then(|flag| flag.as_bool())
        .unwrap_or(true);
    let compact = value
        .get("density")
        .and_then(|density| density.as_str())
        .is_some_and(|density| density.eq_ignore_ascii_case("compact"));
    (vim, compact)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SidebarSection {
    Regions,
    Pages,
    Layouts,
    Details,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectedRegion {
    Page,
    Site,
    Header,
    Footer,
}

/// F1 Settings. Theme and shortcuts share one sheet. F2 opens the same
/// sheet. It lives beside `modal`, never inside it, so Esc cannot drop
/// ImagePicker or a paused FormEdit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Overlay {
    Theme { scroll: u16 },
}

/// A drawn hex field. `prefix` is the column count of `Hex: ` before the draft.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct HexLine {
    area: Rect,
    prefix: u16,
}

pub(super) struct App {
    site: Site,
    theme: AppTheme,
    theme_source: String,
    header_copy: String,
    /// Char index inside the open single-line prompt.
    prompt_caret: usize,
    /// Last drawn frame width. Narrow layout labels use this.
    frame_cols: u16,
    selected_page: usize,
    selected_node: usize,
    selected_tree_row: usize,
    selected_column: usize,
    selected_component: usize,
    selected_nested_item: usize,
    selected_sidebar_section: SidebarSection,
    selected_region: SelectedRegion,
    selected_header_section: usize,
    selected_header_column: usize,
    selected_header_component: usize,
    /// True when the `[HEAD]` row is the active tree selection. Needed
    /// because page-head has no `selected_*` index of its own; without this
    /// flag, `sync_tree_row_with_selection` would always fall back to the
    /// first Hero/Section row and make `[HEAD]` unreachable via j/k.
    page_head_selected: bool,
    /// True when the header `dd-alert` slot row is selected.
    header_alert_selected: bool,
    /// Session trash — deleted pages pushed here for `u` undo.
    /// Not persisted. Capped at 20 entries (oldest drops off).
    deleted_pages: Vec<dd_siteforge_core::model::Page>,
    /// Site snapshots taken before structural tree edits. `u` in Layout pops.
    /// Capped at 20.
    undo_stack: Vec<dd_siteforge_core::model::Site>,
    /// Snapshots undone with `u`; `Ctrl+R` pops. Cleared on a new `push_undo`.
    redo_stack: Vec<dd_siteforge_core::model::Site>,
    /// Last successful insert kind, repeated with `.`.
    last_insert_kind: Option<ComponentKind>,
    /// Background `lando grunt build` / `npx grunt build`.
    build_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// True until the OpenSite picker loads a JSON file. Blocks layout editing.
    awaiting_site: bool,
    /// Copied tree grain for `y` / `p`. Session-only, not persisted.
    clipboard: Option<Clipboard>,
    /// Copied subform item for `y` / `p` inside a list. Separate from the tree grain.
    item_clipboard: Option<dd_siteforge_core::editform::EditFormState>,
    /// Index of a page inserted by the add-page flow and not yet confirmed
    /// with Ctrl+S on the HEAD form. Esc discards it.
    creating_page_idx: Option<usize>,
    /// Ephemeral bottom-right notifications; expire ~5s after `shown_at`.
    toasts: Vec<Toast>,
    /// True when in-memory site differs from `last_saved_json`.
    dirty: bool,
    /// Instant of the first mutation since `last_saved_json` was synced.
    /// `None` while clean.
    dirty_since: Option<std::time::Instant>,
    /// JSON snapshot of the site at the most recent successful disk write.
    /// Used both for dirty detection and for skipping no-op autosaves.
    last_saved_json: String,
    /// Hash of `site.json` at the last load or successful save.
    /// `None` means the file was absent. A mismatch blocks the next write.
    disk_hash: Option<dd_siteforge_core::storage::ContentHash>,
    /// Autosave already reported an external change. Ctrl+S keeps ours.
    disk_conflict: bool,
    list_area: Rect,
    details_area: Rect,
    details_scroll_row: usize,
    /// Draw-time hit segments for the Details pane, one row per painted line.
    /// Each segment is `(x0, x1, col, comp)` in content-cell coordinates.
    details_hits: Vec<Vec<(usize, usize, usize, usize)>>,
    details_scrollbar_track: ScrollbarTrack,
    layout_scrollbar_track: ScrollbarTrack,
    help_scrollbar_track: ScrollbarTrack,
    theme_scrollbar_track: ScrollbarTrack,
    form_scrollbar_track: std::cell::RefCell<ScrollbarTrack>,
    scrollbar_drag: Option<ScrollbarDrag>,
    regions_area: Rect,
    pages_area: Rect,
    pages_list_state: ListState,
    layout_list_state: ListState,
    last_mouse_click: Option<(u16, u16, std::time::Instant)>,
    path: Option<PathBuf>,
    preview_server: Option<dd_siteforge_core::serve::StaticServer>,
    should_quit: bool,
    modal: Option<Modal>,
    component_kind: ComponentKind,
    overlay: Option<Overlay>,
    /// Settings page. 0 is Themes, 1 is Window, 2 is Help.
    settings_nav: u8,
    settings_row: usize,
    /// The next paint scrolls the highlighted settings row into view.
    settings_follow: bool,
    settings_nav_area: Rect,
    hex_line: HexLine,
    theme_editor: Option<ldnddev_theme::ThemeEditor>,
    theme_picker: Option<ldnddev_theme::ThemePicker>,
    /// Host Omarchy theme directories. Tests point this at a missing root.
    omarchy_paths: ldnddev_theme::OmarchyPaths,
    /// `theme.name` plus colors mtime when the live link is `follow`.
    follow_stamp: Option<String>,
    /// Maximum legal overlay scroll, recomputed every render from the
    /// current overlay area + line count so key/wheel handlers can clamp.
    overlay_scroll_max: u16,
    theme_status: Option<String>,
    /// Per-frame cache of (field_idx, input_area_rect) for whichever
    /// multi-field modal is currently rendered. Click-to-focus lookups
    /// search this cache; render writes it. Empty when no eligible modal
    /// is open.
    modal_field_areas: std::cell::RefCell<Vec<(usize, Rect)>>,
    /// FormEdit modal that was paused when the image picker opened on top
    /// of it. Restored when the picker closes (Esc or after a commit).
    paused_form_edit_modal: Option<Modal>,
    /// When true, FormEdit paints the focused textarea full-size. Esc
    /// returns to the compact form; Ctrl+S still saves the component.
    form_textarea_expanded: bool,
    /// Independent vertical offset inside a focused textarea. Paint follows
    /// the caret only while `form_textarea_follow_cursor` is true.
    form_textarea_vscroll: std::cell::RefCell<usize>,
    form_textarea_follow_cursor: std::cell::Cell<bool>,
    form_textarea_view_field: std::cell::Cell<Option<usize>>,
    textarea_scrollbar_track: std::cell::RefCell<ScrollbarTrack>,
    /// Last text-field mutation in the open FormEdit, for Ctrl+Z.
    form_text_undo: Option<FormTextUndo>,
    /// Required field ids that failed the last Ctrl+S. Their input borders
    /// use the theme error color until focus leaves a filled field, or until
    /// the next Ctrl+S replaces the set.
    form_invalid_field_ids: Vec<String>,
    /// True while the pointer is dragging a text selection inside FormEdit.
    form_text_drag: bool,
    /// Draw-time hit targets for `[Expand]` on textarea field labels.
    form_expand_hits: std::cell::RefCell<Vec<(usize, Rect)>>,
    /// Draw-time hit targets for Browse on file-picker URL fields.
    form_browse_hits: std::cell::RefCell<Vec<(usize, Rect)>>,
    expanded_sections: HashSet<(usize, usize)>,
    expanded_accordion_items: HashSet<(usize, usize, usize, usize)>,
    expanded_alternating_items: HashSet<(usize, usize, usize, usize)>,
    expanded_card_items: HashSet<(usize, usize, usize, usize)>,
    expanded_filmstrip_items: HashSet<(usize, usize, usize, usize)>,
    expanded_milestones_items: HashSet<(usize, usize, usize, usize)>,
    expanded_slider_items: HashSet<(usize, usize, usize, usize)>,
    expanded_tabs_items: HashSet<(usize, usize, usize, usize)>,
    expanded_timeline_items: HashSet<(usize, usize, usize, usize)>,
    expanded_data_table_rows: HashSet<(usize, usize, usize, usize)>,
    header_column_expanded: bool,
    /// Page ids whose children are shown in `[2] Pages`. Empty starts every branch collapsed.
    expanded_page_ids: HashSet<String>,
    /// Kitty, legacy, or tmux. Tests stay on legacy unless they set this.
    input_mode: dd_siteforge_core::commands::InputMode,
    /// `TMUX` is set and non-empty. Tests set this instead of the environment.
    in_tmux: bool,
    /// Shared with the GUI `gui.json` `vim_keys` flag. On by default.
    vim_keys: bool,
    /// Shared with the GUI `gui.json` `density` flag. Comfortable is the default.
    density_compact: bool,
    regions_open: bool,
    details_open: bool,
    /// One-time alias hint currently sitting in the status line.
    alias_hint: Option<&'static str>,
    seen_alias_hints: HashSet<&'static str>,
}

impl App {
    pub(super) fn new(
        mut site: Site,
        path: Option<PathBuf>,
        theme: AppTheme,
        theme_source: String,
        theme_status: Option<String>,
    ) -> Self {
        for page in &mut site.pages {
            ensure_page_section_ids(page);
        }
        let last_saved_json = serde_json::to_string(&site).unwrap_or_default();

        let header_copy = choose_header_copy(&theme.header_quotes);
        // Test builds hide the host Omarchy install so F2 opens the hex editor.
        let omarchy_paths = if cfg!(test) {
            ldnddev_theme::OmarchyPaths::from_root(std::path::Path::new(
                "/nonexistent/dd_siteforge_omarchy",
            ))
        } else {
            ldnddev_theme::OmarchyPaths::system()
        };
        let follow_stamp = match &theme.omarchy {
            Some(ldnddev_theme::OmarchyChoice::Follow) => {
                ldnddev_theme::follow_stamp(&omarchy_paths)
            }
            _ => None,
        };

        let disk_hash = path
            .as_ref()
            .and_then(|p| dd_siteforge_core::storage::file_hash(p).ok().flatten());
        let (vim_keys, density_compact) = load_gui_window();
        let mut app = Self {
            site,
            theme,
            theme_source,
            header_copy,
            prompt_caret: 0,
            frame_cols: 120,
            selected_page: 0,
            selected_node: 0,
            selected_tree_row: 0,
            selected_column: 0,
            selected_component: 0,
            selected_nested_item: 0,
            selected_sidebar_section: SidebarSection::Layouts,
            selected_region: SelectedRegion::Page,
            selected_header_section: 0,
            selected_header_column: 0,
            selected_header_component: 0,
            page_head_selected: false,
            header_alert_selected: false,
            deleted_pages: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_insert_kind: None,
            build_rx: None,
            awaiting_site: false,
            clipboard: None,
            item_clipboard: None,
            creating_page_idx: None,
            toasts: Vec::new(),
            list_area: Rect::default(),
            details_area: Rect::default(),
            details_scroll_row: 0,
            details_hits: Vec::new(),
            details_scrollbar_track: ScrollbarTrack::default(),
            layout_scrollbar_track: ScrollbarTrack::default(),
            help_scrollbar_track: ScrollbarTrack::default(),
            theme_scrollbar_track: ScrollbarTrack::default(),
            form_scrollbar_track: std::cell::RefCell::new(ScrollbarTrack::default()),
            scrollbar_drag: None,
            regions_area: Rect::default(),
            pages_area: Rect::default(),
            pages_list_state: ListState::default(),
            layout_list_state: ListState::default(),
            last_mouse_click: None,
            path,
            preview_server: None,
            should_quit: false,
            modal: None,
            component_kind: ComponentKind::Banner,
            overlay: None,
            settings_nav: 0,
            settings_row: 0,
            settings_follow: false,
            settings_nav_area: Rect::default(),
            hex_line: HexLine::default(),
            theme_editor: None,
            theme_picker: None,
            omarchy_paths,
            follow_stamp,
            overlay_scroll_max: 0,
            theme_status,
            modal_field_areas: std::cell::RefCell::new(Vec::new()),
            paused_form_edit_modal: None,
            form_textarea_expanded: false,
            form_textarea_vscroll: std::cell::RefCell::new(0),
            form_textarea_follow_cursor: std::cell::Cell::new(true),
            form_textarea_view_field: std::cell::Cell::new(None),
            textarea_scrollbar_track: std::cell::RefCell::new(ScrollbarTrack::default()),
            form_text_undo: None,
            form_invalid_field_ids: Vec::new(),
            form_text_drag: false,
            form_expand_hits: std::cell::RefCell::new(Vec::new()),
            form_browse_hits: std::cell::RefCell::new(Vec::new()),
            expanded_sections: HashSet::new(),
            expanded_accordion_items: HashSet::new(),
            expanded_alternating_items: HashSet::new(),
            expanded_card_items: HashSet::new(),
            expanded_filmstrip_items: HashSet::new(),
            expanded_milestones_items: HashSet::new(),
            expanded_slider_items: HashSet::new(),
            expanded_tabs_items: HashSet::new(),
            expanded_timeline_items: HashSet::new(),
            expanded_data_table_rows: HashSet::new(),
            header_column_expanded: true,
            expanded_page_ids: HashSet::new(),
            input_mode: dd_siteforge_core::commands::InputMode::Legacy,
            in_tmux: detect_tmux(),
            vim_keys,
            density_compact,
            regions_open: true,
            details_open: true,
            alias_hint: None,
            seen_alias_hints: HashSet::new(),
            dirty: false,
            dirty_since: None,
            last_saved_json,
            disk_hash,
            disk_conflict: false,
        };

        if let Some(p) = app.path.as_ref() {
            let backup = backup_path_for(p);
            if backup.exists() && p.exists() {
                if let (Ok(main), Ok(bak)) =
                    (std::fs::read_to_string(p), std::fs::read_to_string(&backup))
                {
                    if main != bak {
                        let mtime = std::fs::metadata(&backup).and_then(|m| m.modified()).ok();
                        let when = mtime
                            .and_then(chrono_like_format)
                            .unwrap_or_else(|| "unknown".into());
                        app.push_toast(
                            ToastLevel::Info,
                            format!("Loaded state differs from last manual save ({}).", when),
                        );
                    }
                }
            }
        }

        app
    }

    pub(super) fn run<B: ratatui::backend::Backend>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> anyhow::Result<()>
    where
        B::Error: Send + Sync + 'static,
    {
        terminal.draw(|f| self.draw(f))?;
        while !self.should_quit {
            let mut redraw = self.poll_asset_build();
            match self.next_idle_timeout() {
                Some(timeout) => {
                    if event::poll(timeout)? {
                        redraw |= self.drain_pending_events()?;
                    } else if self.is_busy() {
                        redraw = true;
                    }
                }
                None => {
                    redraw |= self.drain_pending_events()?;
                }
            }
            redraw |= self.prune_toasts();
            redraw |= self.tick_autosave(std::time::Instant::now());
            if redraw {
                terminal.draw(|f| self.draw(f))?;
            }
        }

        Ok(())
    }

    /// Events that never change pixels: skip the following frame.
    /// Mouse Up still clears `scrollbar_drag` in `handle_event`; the last Drag already painted.
    pub(super) fn is_idle_event(evt: &Event) -> bool {
        match evt {
            Event::Key(k) => k.kind == KeyEventKind::Release,
            Event::FocusGained | Event::FocusLost => true,
            Event::Mouse(m) => matches!(m.kind, MouseEventKind::Moved | MouseEventKind::Up(_)),
            _ => false,
        }
    }

    /// Soonest deadline for autosave, toast expiry, or the busy frame.
    /// `None` means block on the next event.
    pub(super) fn next_idle_timeout(&self) -> Option<Duration> {
        let now = std::time::Instant::now();
        let mut wait: Option<Duration> = None;
        let consider = |wait: &mut Option<Duration>, d: Duration| {
            *wait = Some(wait.map(|w| w.min(d)).unwrap_or(d));
        };

        if self.dirty && self.path.is_some() {
            match self.dirty_since {
                Some(since) => {
                    let elapsed = now.saturating_duration_since(since);
                    if elapsed >= AUTOSAVE_DEBOUNCE {
                        consider(&mut wait, Duration::ZERO);
                    } else {
                        consider(&mut wait, AUTOSAVE_DEBOUNCE - elapsed);
                    }
                }
                None => consider(&mut wait, AUTOSAVE_DEBOUNCE),
            }
        }

        for toast in &self.toasts {
            let elapsed = now.saturating_duration_since(toast.shown_at);
            if elapsed >= TOAST_TTL {
                consider(&mut wait, Duration::ZERO);
            } else {
                consider(&mut wait, TOAST_TTL - elapsed);
            }
        }
        if self.is_busy() {
            consider(&mut wait, Duration::from_millis(busy::BUSY_FRAME_MS as u64));
        }
        wait
    }

    fn drain_pending_events(&mut self) -> anyhow::Result<bool> {
        let mut check_dirty = false;
        let mut redraw = false;
        loop {
            let evt = event::read()?;
            let idle = Self::is_idle_event(&evt);
            if self.handle_event(evt)? {
                check_dirty = true;
                redraw = true;
            } else if !idle {
                redraw = true;
            }
            if !event::poll(Duration::ZERO)? {
                break;
            }
        }
        if check_dirty {
            self.mark_dirty_if_changed();
        }
        Ok(redraw)
    }

    pub(in crate::tui) fn arm_prompt(&mut self, text: &str) {
        self.prompt_caret = text.chars().count();
    }

    pub(super) fn begin_save_prompt(&mut self) {
        if let Some(path) = self.path.clone() {
            match self.commit_save_with_backup(&path) {
                SaveOutcome::Saved => {
                    self.push_toast(ToastLevel::Success, format!("Saved {}", path.display()));
                }
                SaveOutcome::Conflict => {
                    self.note_disk_conflict();
                }
                SaveOutcome::Failed(e) => {
                    self.push_toast(ToastLevel::Error, format!("Failed to save: {}", e));
                }
            }
            return;
        }
        let path = "site.json".to_string();
        self.arm_prompt(&path);
        self.modal = Some(Modal::SavePrompt { path });
    }

    pub(super) fn current_page(&self) -> &dd_siteforge_core::model::Page {
        &self.site.pages[self.selected_page]
    }

    pub(super) fn current_page_mut(&mut self) -> Option<&mut dd_siteforge_core::model::Page> {
        self.site.pages.get_mut(self.selected_page)
    }

    pub(super) fn selected_index_for_page(
        page: &dd_siteforge_core::model::Page,
        selected_node: usize,
    ) -> Option<usize> {
        if page.nodes.is_empty() {
            None
        } else {
            Some(selected_node.min(page.nodes.len() - 1))
        }
    }

    /// Recompute the JSON snapshot of `self.site` and set `dirty` if it
    /// differs from `last_saved_json`. Idempotent: re-calling on an already
    /// dirty app does NOT advance `dirty_since`, preserving the original
    /// debounce anchor.
    pub(super) fn mark_dirty_if_changed(&mut self) {
        let current = match serde_json::to_string(&self.site) {
            Ok(s) => s,
            Err(_) => return,
        };
        if current != self.last_saved_json {
            if !self.dirty {
                self.dirty_since = Some(std::time::Instant::now());
            }
            self.dirty = true;
        }
    }

    /// Write `self.site` to `path` AND to `<path>.backup`. Both writes share
    /// a single serialization so the two files are guaranteed byte-identical.
    /// Refuses when the file changed since it was loaded. A second Ctrl+S
    /// while that refusal is showing keeps the in-memory site.
    pub(super) fn commit_save_with_backup(&mut self, path: &std::path::Path) -> SaveOutcome {
        use dd_siteforge_core::storage::{SiteSave, checkpoint_overwriting, checkpoint_site};
        if self.disk_conflict {
            return match checkpoint_overwriting(path, &self.site) {
                Ok(hash) => {
                    self.note_saved(path, hash);
                    SaveOutcome::Saved
                }
                Err(e) => SaveOutcome::Failed(e),
            };
        }
        match checkpoint_site(path, &self.site, self.disk_hash) {
            Ok(SiteSave::Written { hash }) => {
                self.note_saved(path, hash);
                SaveOutcome::Saved
            }
            Ok(SiteSave::Conflict { .. }) => SaveOutcome::Conflict,
            Err(e) => SaveOutcome::Failed(e),
        }
    }

    fn note_saved(
        &mut self,
        path: &std::path::Path,
        hash: dd_siteforge_core::storage::ContentHash,
    ) {
        self.last_saved_json = serde_json::to_string(&self.site).unwrap_or_default();
        self.dirty = false;
        self.dirty_since = None;
        self.disk_hash = Some(hash);
        self.disk_conflict = false;
        self.path = Some(path.to_path_buf());
    }

    pub(super) fn note_disk_conflict(&mut self) {
        if self.disk_conflict {
            return;
        }
        self.disk_conflict = true;
        self.push_toast(
            ToastLevel::Warning,
            "Changed on disk. Not overwritten. Ctrl+S keeps yours.".to_string(),
        );
    }

    /// If the site is dirty, has a path, and the debounce window has elapsed,
    /// write `self.site` to the active path and refresh the saved snapshot.
    /// Errors are surfaced as an error toast and leave `dirty` set so the
    /// next tick can retry.
    pub(super) fn tick_autosave(&mut self, now: std::time::Instant) -> bool {
        if !self.dirty {
            return false;
        }
        let Some(since) = self.dirty_since else {
            // Defensive: dirty without a timestamp shouldn't happen; treat as
            // freshly dirty.
            self.dirty_since = Some(now);
            return false;
        };
        if now.duration_since(since) < AUTOSAVE_DEBOUNCE {
            return false;
        }
        let Some(path) = self.path.clone() else {
            return false;
        };
        if self.disk_conflict {
            return false;
        }
        match dd_siteforge_core::storage::save_site_checked(&path, &self.site, self.disk_hash) {
            Ok(dd_siteforge_core::storage::SiteSave::Written { hash }) => {
                self.last_saved_json = serde_json::to_string(&self.site).unwrap_or_default();
                self.dirty = false;
                self.dirty_since = None;
                self.disk_hash = Some(hash);
                true
            }
            Ok(dd_siteforge_core::storage::SiteSave::Conflict { .. }) => {
                self.note_disk_conflict();
                true
            }
            Err(e) => {
                let msg = format!("Autosave failed: {}", e);
                self.push_toast(ToastLevel::Error, msg);
                true
            }
        }
    }
}

pub(super) enum SaveOutcome {
    Saved,
    Conflict,
    Failed(anyhow::Error),
}
