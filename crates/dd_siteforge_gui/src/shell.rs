//! Phase 2 window: Welcome, new site, load states, and the read-only shell.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use dd_siteforge_core::anchor::{self, PreviewAnchor};
use dd_siteforge_core::component_kind::{ComponentKind, InsertRegion};
use dd_siteforge_core::controls::MarkdownInsert;
use dd_siteforge_core::cursor::Cursor;
use dd_siteforge_core::editform::SubChange;
use dd_siteforge_core::export::join_inside;
use dd_siteforge_core::gui_edit::{Commit, GuiEdit};
use dd_siteforge_core::health::page_health;
use dd_siteforge_core::issue::{Issue, IssueNode};
use dd_siteforge_core::model::{
    PAGE_TEMPLATE_LABELS, Page, PageTemplate, Site, page_file_name, page_parent_index,
};
use dd_siteforge_core::serve::{self, StaticServer};
use dd_siteforge_core::session;
use dd_siteforge_core::storage::{self, checkpoint_path};
use dd_siteforge_core::validate::validate_site_with_root;
use gpui::{
    Animation, AnimationExt, App, ClickEvent, ClipboardItem, Context, FocusHandle, Focusable,
    FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement, Render, ScrollHandle, StatefulInteractiveElement,
    Styled, StyledImage, Window, div, img, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use std::sync::mpsc::Receiver;
use std::time::SystemTime;

use crate::brand;
use crate::commands::{self, CommandId, KeyHit, Motion, Scope, Verb};
use crate::document::{self, Document, SaveKind, SavePhase};
use crate::find_site::{self, FindTarget};
use crate::keys::{self, show_inspector_tooltip, show_sidebar_tooltip};
use crate::new_site::{self, CreatedSite, SiteStarter};
use crate::overlays::{self, LiveNotice, Notice, StickyAction, StickyKind};
use crate::paint::{self, token};
use crate::present::{
    BlueprintFace, FieldChrome, InspTab, InspectorView, NARROW_COLUMN_MIN, OutlineBlock,
    OutlineRow, SideRow, SideTarget, Target, WelcomeAction, WelcomeRow, blueprint_image_file,
    column_layout, default_target, form_state, inspector, inspector_draft, load_error_message,
    outline_blocks, outline_caption, outline_rows, sidebar_rows, status_meta, title_crumb,
    welcome_rows, width_share,
};
use crate::preview;
use crate::publish::{self, PreviewChrome, PreviewView};
use crate::settings::GuiSettings;
use crate::theme_load::LiveTheme;

pub struct ShellOptions {
    pub path: Option<PathBuf>,
    pub session_path: PathBuf,
    pub cwd: PathBuf,
    /// Open `./site.json` when no path argument was given.
    pub open_cwd: bool,
    pub tick: bool,
    pub quit_runtime: bool,
    /// Test override for the starter-kit overlay directory.
    pub overlay: Option<PathBuf>,
    /// GUI preferences. Production uses `settings::settings_path()`.
    pub settings_file: PathBuf,
    /// `dd_wcag` binary. Tests point this at a fake script.
    pub wcag_bin: PathBuf,
}

impl ShellOptions {
    pub fn production(path: Option<PathBuf>) -> Self {
        Self {
            path,
            session_path: session::session_file(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            open_cwd: true,
            tick: true,
            quit_runtime: true,
            overlay: None,
            settings_file: crate::settings::settings_path(),
            wcag_bin: brand::default_bin(),
        }
    }
}

struct QueryUi {
    query: String,
    selected: usize,
}

struct Appearance {
    picker: ldnddev_theme::ThemePicker,
    editor: Option<ldnddev_theme::ThemeEditor>,
    direct_editor: bool,
    snapshot: LiveTheme,
    hex_error: Option<String>,
}

struct SettingsDrawer {
    density: &'static str,
    vim_on: bool,
    reduced_motion: bool,
    source: String,
    status: String,
    save_label: String,
    themes: Vec<SettingsThemeRow>,
    colors: Option<SettingsColors>,
    /// 0 Themes, 1 Window, 2 Help.
    nav: u8,
    page: String,
    query: String,
    query_on: bool,
    row: usize,
}

const SETTINGS_NAV: [&str; 3] = ["Themes", "Window", "Help"];

struct SettingsThemeRow {
    index: usize,
    label: String,
    selected: bool,
}

struct SettingsColors {
    rows: Vec<SettingsColorRow>,
    hex_draft: String,
    hex_cursor: usize,
    editing_hex: bool,
    hex_error: Option<String>,
}

struct SettingsColorRow {
    index: usize,
    label: String,
    selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Sidebar,
    Outline,
    Inspector,
}

struct ShrinkOffer {
    source: PathBuf,
    field_id: String,
    /// The test text dump reads this. The sheet copy lives in that dump.
    #[cfg_attr(not(test), allow(dead_code))]
    long_edge: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShrinkChoice {
    AsIs,
    Shrink,
    Cancel,
}

pub(crate) fn shrink_choice(key: &str) -> Option<ShrinkChoice> {
    match key {
        "enter" => Some(ShrinkChoice::AsIs),
        "2" => Some(ShrinkChoice::Shrink),
        "escape" => Some(ShrinkChoice::Cancel),
        _ => None,
    }
}

pub(crate) fn go_to_field_visible(has_target: bool, selected: bool, hovered: bool) -> bool {
    has_target && (selected || hovered)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Welcome,
    Loading,
    Error,
    Editor,
}

struct LoadFailure {
    path: PathBuf,
    message: String,
    folder: String,
}

struct PathSheet {
    preview: bool,
    path: String,
    error: Option<String>,
}

struct IssuesPane {
    open: bool,
    health: bool,
    index: usize,
    hover: Option<usize>,
    validation: Vec<Issue>,
    health_items: Vec<dd_siteforge_core::health::HealthItem>,
    page: String,
}

struct PendingExport {
    preview: bool,
    refresh: bool,
    edits_at_start: u64,
}

struct NewSiteForm {
    open: bool,
    folder: String,
    /// Public site name. The folder name is the project slug.
    project: String,
    template: SiteStarter,
    error: Option<String>,
    field: u8,
}

struct TitleHover {
    index: usize,
    since: Instant,
}

struct TitleScroll {
    index: Option<usize>,
    elapsed_ms: u64,
    reduced_motion: bool,
}

pub struct Shell {
    focus: FocusHandle,
    theme: LiveTheme,
    settings: GuiSettings,
    paths: ldnddev_theme::OmarchyPaths,
    session_path: PathBuf,
    cwd: PathBuf,
    overlay: Option<PathBuf>,
    quit_runtime: bool,
    screen: Screen,
    document: Option<Document>,
    load_error: Option<LoadFailure>,
    loading_label: String,
    region: SideTarget,
    page_index: usize,
    target: Target,
    tab: Option<InspTab>,
    filter: String,
    welcome_query: String,
    welcome_index: usize,
    sidebar_index: usize,
    outline_index: usize,
    sidebar_open: bool,
    inspector_open: bool,
    pin_sidebar: bool,
    pin_inspector: bool,
    new_site: NewSiteForm,
    template_open: bool,
    template_index: usize,
    switcher: bool,
    switcher_index: usize,
    quit_dialog: bool,
    restore_open: bool,
    backup_note: Option<String>,
    toasts: Vec<LiveNotice>,
    /// Last theme warning already sent to the toast stack.
    theme_warning_shown: Option<String>,
    preview_note: String,
    revealed: Option<PathBuf>,
    pub quit: bool,
    /// Set when Ctrl+R is handled. Redo itself arrives with phase 3's stack.
    pub redo_handled: bool,
    /// Last window width, so key toggles use the same width as the title-bar buttons.
    last_width: f32,
    edit: GuiEdit,
    zone: Zone,
    /// Field id whose enum dropdown is open.
    enum_open: Option<String>,
    rename: Option<String>,
    /// Page index waiting for a delete confirmation.
    page_delete: Option<usize>,
    insert_open: bool,
    insert_query: String,
    insert_index: usize,
    /// Image field that opened the media library.
    media_field: Option<String>,
    media_index: usize,
    /// Library file waiting for a replacement picked from disk.
    media_replace: Option<String>,
    /// Saved-section library is open.
    sections_open: bool,
    sections_index: usize,
    /// Revision list is open. Confirm asks before a restore replaces the site.
    history_open: bool,
    history_index: usize,
    history_confirm: bool,
    shrink: Option<ShrinkOffer>,
    drag_arm: Option<Target>,
    last_theme_check: Instant,
    awaiting_choose: bool,
    awaiting_save_as: bool,
    awaiting_image: Option<String>,
    build_status: String,
    build_rx: Option<Receiver<Result<String, String>>>,
    export_rx: Option<Receiver<Result<publish::RanExport, String>>>,
    export_job: Option<PendingExport>,
    export_progress: String,
    export_again: Option<(String, bool)>,
    path_sheet: Option<PathSheet>,
    export_failure: Option<String>,
    export_done: Option<publish::ExportDone>,
    export_reveal: Option<PathBuf>,
    preview_server: Option<StaticServer>,
    preview_window_open: bool,
    preview_follow: bool,
    preview_building: bool,
    preview_failed: bool,
    preview_rendered_edits: u64,
    preview_refresh_at: Option<Instant>,
    preview_width: crate::publish::PreviewWidth,
    preview_at: SystemTime,
    browser_urls: Vec<String>,
    open_companion: bool,
    browser_fallback: bool,
    issues_open: bool,
    issues_health: bool,
    issues_index: usize,
    issues_keys: bool,
    validation: Vec<Issue>,
    init_rx: Option<Receiver<Result<Vec<String>, String>>>,
    settings_file: PathBuf,
    wcag_bin: PathBuf,
    palette: Option<QueryUi>,
    find: Option<QueryUi>,
    appearance: Option<Appearance>,
    /// Settings page. 0 is Themes, 1 is Window, 2 is Help.
    settings_nav: u8,
    settings_row: usize,
    settings_query: String,
    settings_query_on: bool,
    /// Scroll port for the Settings page. Theme rows are children of this port.
    settings_scroll: ScrollHandle,
    brand: Option<brand::BrandView>,
    collapsed_sections: HashSet<usize>,
    /// Page ids whose children are shown. Empty starts every branch collapsed.
    expanded_pages: HashSet<String>,
    theme_repaint: bool,
    keyboard_focus: bool,
    issues_height: f32,
    last_height: f32,
    issues_drag: Option<(f32, f32)>,
    issues_hover: Option<usize>,
    /// Sidebar page title currently under the pointer, for hover-scroll.
    title_hover: Option<TitleHover>,
    title_hover_gen: u64,
    motion_id: Option<&'static str>,
    motion_started: Option<Instant>,
    motion_gen: u64,
    save_rx: Option<
        Receiver<(
            SaveKind,
            Result<dd_siteforge_core::storage::SiteSave, String>,
        )>,
    >,
    /// Path and revision of the write currently in `save_rx`.
    save_path: Option<PathBuf>,
    save_revision: u64,
    /// A save that arrived while `save_rx` was still running.
    pending_save: Option<SaveKind>,
    /// Quit once the open document's latest revision is on disk.
    quit_after_save: bool,
    /// Why quit could not save the open draft. Shown in the quit dialog.
    quit_block: Option<String>,
    /// Page-link menu open for this field id.
    page_open: Option<String>,
    /// Image field under an active file drag.
    image_drop: Option<String>,
    /// Pointer drag that is growing a text selection.
    caret_drag: Option<CaretDrag>,
    /// The click that ends a drag must not collapse the range.
    caret_suppress_click: bool,
    /// Copied collection item for y / p. Session-only.
    item_clip: Option<dd_siteforge_core::editform::EditFormState>,
}

struct CaretDrag {
    field: String,
    moved: bool,
}

impl Shell {
    pub fn open(opts: ShellOptions, cx: &mut Context<Self>) -> Self {
        let settings = if opts.settings_file.is_file() {
            crate::settings::load_from(&opts.settings_file)
        } else {
            let settings = crate::settings::GuiSettings::default();
            let _ = crate::settings::save_to(&opts.settings_file, &settings);
            settings
        };
        let paths = ldnddev_theme::OmarchyPaths::system();
        let theme = LiveTheme::load(&paths, settings.reduced_motion);
        paint::apply_component_theme(&theme, cx);
        let mut shell = Self {
            focus: cx.focus_handle(),
            theme,
            settings,
            paths,
            session_path: opts.session_path,
            cwd: opts.cwd.clone(),
            overlay: opts.overlay,
            quit_runtime: opts.quit_runtime,
            screen: Screen::Welcome,
            document: None,
            load_error: None,
            loading_label: String::new(),
            region: SideTarget::Page(0),
            page_index: 0,
            target: Target::PageHead,
            tab: None,
            filter: String::new(),
            welcome_query: String::new(),
            welcome_index: 0,
            sidebar_index: 3,
            outline_index: 0,
            sidebar_open: true,
            inspector_open: true,
            pin_sidebar: false,
            pin_inspector: false,
            new_site: NewSiteForm {
                open: false,
                folder: String::new(),
                project: String::new(),
                template: SiteStarter::Blank,
                error: None,
                field: 0,
            },
            template_open: false,
            template_index: 0,
            switcher: false,
            switcher_index: 0,
            quit_dialog: false,
            restore_open: false,
            backup_note: None,
            toasts: Vec::new(),
            theme_warning_shown: None,
            preview_note: String::new(),
            revealed: None,
            quit: false,
            redo_handled: false,
            last_width: 1280.0,
            edit: GuiEdit::new(),
            zone: Zone::Outline,
            enum_open: None,
            rename: None,
            page_delete: None,
            insert_open: false,
            insert_query: String::new(),
            insert_index: 0,
            media_field: None,
            media_index: 0,
            media_replace: None,
            sections_open: false,
            sections_index: 0,
            history_open: false,
            history_index: 0,
            history_confirm: false,
            shrink: None,
            drag_arm: None,
            last_theme_check: Instant::now(),
            awaiting_choose: false,
            awaiting_save_as: false,
            awaiting_image: None,
            build_status: publish::BUILD_IDLE.to_string(),
            build_rx: None,
            export_rx: None,
            export_job: None,
            export_progress: String::new(),
            export_again: None,
            path_sheet: None,
            export_failure: None,
            export_done: None,
            export_reveal: None,
            preview_server: None,
            preview_window_open: false,
            preview_follow: true,
            preview_building: false,
            preview_failed: false,
            preview_rendered_edits: 0,
            preview_refresh_at: None,
            preview_width: crate::publish::PreviewWidth::Desktop,
            preview_at: SystemTime::UNIX_EPOCH,
            browser_urls: Vec::new(),
            open_companion: false,
            browser_fallback: false,
            issues_open: false,
            issues_health: false,
            issues_index: 0,
            issues_keys: false,
            validation: Vec::new(),
            init_rx: None,
            settings_file: opts.settings_file,
            wcag_bin: opts.wcag_bin,
            palette: None,
            find: None,
            appearance: None,
            settings_nav: 0,
            settings_row: 0,
            settings_query: String::new(),
            settings_query_on: false,
            settings_scroll: ScrollHandle::new(),
            brand: None,
            collapsed_sections: HashSet::new(),
            expanded_pages: HashSet::new(),
            theme_repaint: false,
            keyboard_focus: false,
            issues_height: crate::density::ISSUES_DEFAULT,
            last_height: 800.0,
            issues_drag: None,
            issues_hover: None,
            title_hover: None,
            title_hover_gen: 0,
            motion_id: None,
            motion_started: None,
            motion_gen: 0,
            save_rx: None,
            save_path: None,
            save_revision: 0,
            pending_save: None,
            quit_after_save: false,
            quit_block: None,
            page_open: None,
            image_drop: None,
            caret_drag: None,
            caret_suppress_click: false,
            item_clip: None,
        };
        if let Some(path) = opts.path {
            shell.open_site(&path);
        } else if opts.open_cwd {
            let here = opts.cwd.join("site.json");
            if here.is_file() {
                shell.open_site(&here);
            }
        }
        if opts.tick {
            shell.spawn_tick(cx);
        }
        shell
    }

    fn spawn_tick(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                let alive = this
                    .update(cx, |shell, cx| {
                        if shell.tick() {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        if now.duration_since(self.last_theme_check) >= std::time::Duration::from_secs(2) {
            self.last_theme_check = now;
            // Skip the re-read while Settings is open so a live preview stays.
            if self.appearance.is_none() && self.theme.refresh(&self.paths) {
                // Spec 06 §7: theme apply is instant. No color tween.
                self.theme_repaint = true;
                self.play("theme-apply");
                changed = true;
            }
        }
        let saving = self.save_rx.is_some();
        self.enqueue_autosave(now);
        if self.save_rx.is_some() != saving {
            changed = true;
        }
        if self.poll_jobs() {
            changed = true;
        }
        if self.enqueue_preview_refresh(now) {
            changed = true;
        }
        if self.take_preview_pick() {
            changed = true;
        }
        self.sync_preview_focus();
        let notices = self.toasts.len();
        self.take_notice();
        self.note_theme_warning();
        if self.toasts.len() != notices {
            changed = true;
        }
        if overlays::prune_expired(&mut self.toasts, now) {
            changed = true;
        }
        if self.advance_motion(now) {
            changed = true;
        }
        if self.title_hover.is_some() && !self.settings.reduced_motion {
            changed = true;
        }
        changed
    }

    fn advance_motion(&mut self, now: Instant) -> bool {
        let Some(id) = self.motion_id else {
            return false;
        };
        let ms = crate::motion::plan(id, self.settings.reduced_motion).duration_ms;
        let started = self.motion_started.unwrap_or(now);
        if ms == 0 || now.duration_since(started).as_millis() >= u128::from(ms) {
            self.motion_id = None;
            self.motion_started = None;
        }
        true
    }

    fn play(&mut self, id: &'static str) {
        self.motion_id = Some(id);
        self.motion_started = Some(Instant::now());
        self.motion_gen = self.motion_gen.wrapping_add(1);
    }

    fn enqueue_autosave(&mut self, now: Instant) {
        if self.save_rx.is_some() {
            if self.document.as_ref().is_some_and(|doc| doc.dirty) {
                self.remember_pending(SaveKind::Autosave);
            }
            return;
        }
        let due = self.document.as_ref().is_some_and(|doc| {
            doc.dirty
                && !doc.conflict
                && doc
                    .dirty_since
                    .is_some_and(|since| now.duration_since(since) >= document::AUTOSAVE_AFTER)
        });
        if !due {
            return;
        }
        if !self.project_draft_for_write(false) {
            return;
        }
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        let Some(job) = doc.take_autosave_job(now) else {
            return;
        };
        self.spawn_save(job);
    }

    fn enqueue_save(&mut self, kind: SaveKind) {
        if self.save_rx.is_some() {
            self.remember_pending(kind);
            return;
        }
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        let job = doc.prepare_job(kind);
        self.spawn_save(job);
    }

    fn remember_pending(&mut self, kind: SaveKind) {
        let current = self.pending_save.take();
        self.pending_save = Some(match (current, kind) {
            (Some(SaveKind::Overwrite), _) | (_, SaveKind::Overwrite) => SaveKind::Overwrite,
            (Some(SaveKind::Checkpoint), _) | (_, SaveKind::Checkpoint) => SaveKind::Checkpoint,
            _ => SaveKind::Autosave,
        });
    }

    fn spawn_save(&mut self, job: document::SaveJob) {
        self.save_path = Some(job.path.clone());
        self.save_revision = job.revision;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let kind = job.kind;
            let result = document::run_job(&job);
            let _ = tx.send((kind, result));
        });
        self.save_rx = Some(rx);
    }

    /// Re-export a running preview after a valid edit has sat for a second.
    fn enqueue_preview_refresh(&mut self, now: Instant) -> bool {
        if self.preview_server.is_none() || self.export_rx.is_some() || self.preview_building {
            return false;
        }
        let stale =
            self.document.as_ref().map(|doc| doc.edits).unwrap_or(0) > self.preview_rendered_edits;
        if !stale {
            self.preview_refresh_at = None;
            return false;
        }
        let since = *self.preview_refresh_at.get_or_insert(now);
        if now.duration_since(since) < std::time::Duration::from_secs(1) {
            return false;
        }
        self.preview_refresh_at = None;
        let saved_block = self.quit_block.clone();
        if !self.project_draft_for_write(false) {
            self.quit_block = saved_block;
            return false;
        }
        let Some(root) = self.site_root_of() else {
            return false;
        };
        let valid = self
            .document
            .as_ref()
            .is_some_and(|doc| validate_site_with_root(&doc.site, Some(&root)).is_empty());
        if !valid {
            return false;
        }
        let Some(dir) = self
            .document
            .as_ref()
            .and_then(|doc| doc.site.export_dir.clone())
            .filter(|dir| !dir.trim().is_empty())
        else {
            return false;
        };
        self.start_export(dir, true, true);
        true
    }

    /// Wait until a background save or export has been applied. Tests use this
    /// so a temp directory is not removed while a worker still has it open.
    #[cfg(test)]
    pub fn drain_background(&mut self) {
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        while self.save_rx.is_some()
            || self.export_rx.is_some()
            || self.build_rx.is_some()
            || self.init_rx.is_some()
        {
            self.poll_jobs();
            if Instant::now() > deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    pub fn set_issues_height(&mut self, height: f32) {
        self.play("panel-resize");
        self.issues_height = crate::density::clamp_issues_height(height, self.last_height);
    }

    pub fn issues_handle_click(&mut self, click_count: usize) {
        if click_count >= 2 {
            self.issues_drag = None;
            self.issues_height = crate::density::issues_height_after_double_click(
                click_count,
                self.issues_height,
                self.last_height,
            );
        }
    }

    #[cfg(test)]
    pub fn hover_issue_row(&mut self, index: Option<usize>) {
        self.issues_hover = index;
    }

    /// What the sidebar and Inspector will do with long text. The views paint
    /// these same layouts.
    #[cfg(test)]
    pub fn overflow_report(&self) -> Vec<String> {
        let metrics = crate::density::metrics(self.settings.density);
        let reduced = self.settings.reduced_motion;
        let mut lines = Vec::new();
        if let Some(doc) = &self.document {
            let (rows, _) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
            for row in &rows {
                let clip = crate::overflow::sidebar_row_layout(
                    &row.label,
                    row.depth,
                    &row.badges,
                    matches!(row.target, SideTarget::Page(_)),
                    metrics,
                );
                let page = matches!(row.target, SideTarget::Page(_));
                let scroll = crate::overflow::sidebar_scrolls(page, clip.truncated, reduced);
                lines.push(format!(
                    "side:{}|height:{}|shown:{}|tip:{}|scroll:{}",
                    row.label,
                    clip.height,
                    clip.shown,
                    clip.tooltip.as_deref().unwrap_or("-"),
                    if scroll { "yes" } else { "no" }
                ));
            }
        }
        if self.screen == Screen::Editor {
            for field in &self.inspector_view().fields {
                let label =
                    crate::overflow::field_label_layout(&field.label, field.required, metrics);
                lines.push(format!(
                    "label:{}|lines:{}|text:{}|truncated:{}|row:{}",
                    field.label,
                    label.lines,
                    label.text,
                    if label.truncated { "yes" } else { "no" },
                    label.row_height
                ));
                if single_line_field(field.chrome) {
                    let value = crate::overflow::field_value_layout(&field.value, metrics);
                    lines.push(format!(
                        "value:{}|height:{}|shown:{}|tip:{}|scroll:{}",
                        field.id,
                        value.clip.height,
                        value.clip.shown,
                        value.clip.tooltip.as_deref().unwrap_or("-"),
                        if value.scrolls { "yes" } else { "no" }
                    ));
                }
            }
        }
        lines
    }

    fn arm_title_scroll(&mut self, index: usize, cx: &mut Context<Self>) {
        if self
            .title_hover
            .as_ref()
            .is_some_and(|hover| hover.index == index)
        {
            return;
        }
        self.title_hover_gen = self.title_hover_gen.wrapping_add(1);
        let generation = self.title_hover_gen;
        self.title_hover = Some(TitleHover {
            index,
            since: Instant::now(),
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(
                    crate::overflow::HOVER_SCROLL_DELAY_MS,
                ))
                .await;
            this.update(cx, |shell, cx| {
                if shell.title_hover_gen == generation {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn clear_title_scroll(&mut self) {
        if self.title_hover.is_none() {
            return;
        }
        self.title_hover = None;
        self.title_hover_gen = self.title_hover_gen.wrapping_add(1);
    }

    pub fn preview_window_title(&self) -> String {
        crate::windows::preview_title(&self.title_name())
    }

    pub fn note_pointer(&mut self) {
        self.keyboard_focus = false;
    }

    #[cfg(test)]
    pub fn set_page_filter(&mut self, query: &str) {
        self.filter = query.to_string();
    }

    #[cfg(test)]
    pub fn testing_load_theme(&mut self, toml: &str) {
        let colors = ldnddev_theme::colors_from_str(toml).expect("theme toml");
        self.theme.gui = ldnddev_theme::resolve_gui_theme(&colors);
        self.theme_repaint = true;
        self.play("theme-apply");
    }

    #[cfg(test)]
    pub fn testing_fail_preview(&mut self) {
        self.preview_failed = true;
        self.preview_window_open = true;
        self.play("status-crossfade");
    }

    #[cfg(test)]
    fn push_outline_line(&self, lines: &mut Vec<String>, row: &OutlineRow) {
        lines.push(format!("outline:{}:{}", row.depth, row.label));
        lines.push(row.label.clone());
        if !row.detail.is_empty() {
            lines.push(row.detail.clone());
        }
        push_face_lines(lines, &row.face);
        let issues = row.issues + usize::from(self.draft_issue(&row.target));
        if issues > 0 {
            lines.push(format!(
                "{} issue{}",
                issues,
                if issues == 1 { "" } else { "s" }
            ));
            lines.push("Issue".to_string());
        }
        if !row.columns.is_empty() {
            let shares = row
                .columns
                .iter()
                .map(|column| format!("{}/{}", column.parts, column.whole))
                .collect::<Vec<_>>()
                .join(" ");
            lines.push(format!("column-row {shares}"));
            for column in &row.columns {
                let state = if column.target == self.target {
                    "selected"
                } else if column.empty {
                    "empty"
                } else {
                    "filled"
                };
                lines.push(format!("{} {} {state}", column.label, column.md_class));
                if column.empty {
                    lines.push("Empty · / to add".to_string());
                }
                lines.extend(column.chips.iter().cloned());
            }
        }
    }

    #[cfg(test)]
    fn push_outline_block(
        &self,
        lines: &mut Vec<String>,
        outline: &[OutlineRow],
        block: &OutlineBlock,
    ) {
        match block {
            OutlineBlock::Row(index) => self.push_outline_line(lines, &outline[*index]),
            OutlineBlock::Cards(visual_rows) => {
                for visual in visual_rows {
                    for index in visual {
                        self.push_outline_line(lines, &outline[*index]);
                    }
                    if let Some(index) = visual.first() {
                        let (parts, whole) = outline[*index].card_span.unwrap_or((1, 1));
                        lines.push(format!("card-row:{parts}/{whole}:{}", visual.len()));
                    }
                }
            }
            OutlineBlock::Section { header, columns } => {
                let row = &outline[*header];
                let state = if row.collapsed { "closed" } else { "open" };
                lines.push(format!("frame:{state}:{}", row.label));
                lines.push(format!("section-columns:{}", columns.len()));
                lines.push(column_count_label(columns.len()));
                self.push_outline_line(lines, row);
                for column in columns {
                    self.push_outline_line(lines, &outline[column.header]);
                    for child in &column.body {
                        self.push_outline_block(lines, outline, child);
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub fn visible_text(&self) -> String {
        self.lines().join("\n")
    }

    #[cfg(test)]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push(match self.screen {
            Screen::Welcome => "screen:welcome".to_string(),
            Screen::Loading => "screen:loading".to_string(),
            Screen::Error => "screen:error".to_string(),
            Screen::Editor => "screen:editor".to_string(),
        });
        lines.push(format!("title:{}", self.title_name()));
        if matches!(self.screen, Screen::Editor | Screen::Welcome) {
            lines.push("title-search:240".to_string());
            lines.push("Run a command…".to_string());
        }
        if self.screen == Screen::Editor {
            if let Some(doc) = &self.document {
                lines.push(format!(
                    "crumb:{}",
                    title_crumb(&doc.site, &self.region, self.page_index)
                ));
            }
        }
        match self.screen {
            Screen::Welcome => {
                lines.push("Welcome".to_string());
                lines.push("dd_siteforge".to_string());
                for row in self.welcome_items() {
                    lines.push(row.label);
                }
                lines.push("Open…".to_string());
                lines.push("New site…".to_string());
                if self.recents().is_empty() && self.welcome_query.is_empty() {
                    lines.push("No recent sites".to_string());
                }
                lines.push("↑↓ select · Enter open · Esc quit".to_string());
            }
            Screen::Loading => {
                lines.push(format!("Loading {}", self.loading_label));
                lines.push("Reading site.json…".to_string());
            }
            Screen::Error => {
                if let Some(err) = &self.load_error {
                    lines.push(format!("Couldn't load {}", err.folder));
                    lines.push(err.message.clone());
                    lines.push(format!(
                        "{}/site.json · the file was not changed",
                        err.folder
                    ));
                }
                lines.push("Retry".to_string());
                lines.push("Choose file…".to_string());
                lines.push("Reveal in folder".to_string());
                if self.backup_available() {
                    lines.push("Open backup".to_string());
                }
                lines.push("Couldn't load site.json".to_string());
            }
            Screen::Editor => {
                if let Some(doc) = &self.document {
                    let (rows, count) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
                    lines.push(format!("pages:{count}"));
                    if doc.site.pages.is_empty() && self.filter.is_empty() {
                        lines.push("No pages".to_string());
                        lines.push("Use + to add the first page.".to_string());
                        lines.push("No pages yet".to_string());
                        lines.push(
                            "This site.json has no pages. Add one to start editing.".to_string(),
                        );
                    }
                    if !self.filter.is_empty()
                        && !rows
                            .iter()
                            .any(|row| matches!(row.target, SideTarget::Page(_)))
                    {
                        lines.push(format!("No pages match “{}”", self.filter));
                        lines.push(
                            "Search looks at page titles and slugs. Esc clears it.".to_string(),
                        );
                    }
                    for row in &rows {
                        let mut label = row.label.clone();
                        for badge in &row.badges {
                            label.push(' ');
                            label.push_str(badge);
                        }
                        lines.push(label);
                        if matches!(row.target, SideTarget::Page(_)) {
                            let state = if !row.expandable {
                                "leaf"
                            } else if row.expanded {
                                "open"
                            } else {
                                "closed"
                            };
                            lines.push(format!("tree:{state}:depth:{}:{}", row.depth, row.label));
                        }
                    }
                    let outline = self.outline();
                    let (heading, caption) =
                        outline_caption(&doc.site, &self.region, self.page_index);
                    lines.push(heading);
                    lines.push(caption);
                    if outline.is_empty() && matches!(self.region, SideTarget::Page(_)) {
                        lines.push("No nodes on this page.".to_string());
                    }
                    for block in outline_blocks(&outline) {
                        self.push_outline_block(&mut lines, &outline, &block);
                    }
                    let view = self.inspector_view();
                    if view.empty {
                        lines.push("Nothing selected".to_string());
                        lines.push(
                            "Select a block in the Outline, or press Enter on a row, to edit its fields here."
                                .to_string(),
                        );
                    } else {
                        lines.push(view.breadcrumb);
                        lines.push(view.title);
                        if view.tabs.len() > 1 {
                            for tab in &view.tabs {
                                lines.push(tab.label().to_string());
                            }
                        }
                        let editing_id = if self.zone == Zone::Inspector {
                            self.edit.focused_id().map(str::to_string)
                        } else {
                            None
                        };
                        for field in &view.fields {
                            let star = if field.required { " *" } else { "" };
                            lines.push(format!("{}{star}", field.label));
                            if editing_id.as_deref() == Some(field.id.as_str()) {
                                lines.push(format!("editing {}", field.id));
                            }
                            lines.push(field.value.clone());
                            if field.chrome == FieldChrome::Image {
                                if let Some((width, height)) =
                                    blueprint_image_file(&doc.path, &field.stored)
                                        .as_ref()
                                        .and_then(|path| crate::images::pixel_size(path))
                                {
                                    lines.push(format!("{width} × {height}"));
                                }
                            }
                            if let Some(meta) = &field.meta {
                                lines.push(meta.clone());
                            }
                            if let Some(error) = &field.error {
                                lines.push(error.clone());
                            }
                            if field.toolbar {
                                lines.push("H2".to_string());
                                lines.push("B".to_string());
                                lines.push("I".to_string());
                                lines.push("Link".to_string());
                                lines.push("List".to_string());
                            }
                            if !field.options.is_empty() {
                                lines.push(format!(
                                    "dropdown:{}:{}",
                                    field.id,
                                    field.options.len()
                                ));
                                if self.enum_open.as_deref() == Some(field.id.as_str()) {
                                    for option in &field.options {
                                        let mark = if option == &field.value { "> " } else { "  " };
                                        lines.push(format!("option:{mark}{option}"));
                                    }
                                }
                            }
                        }
                        if let Some(back) = &view.back {
                            lines.push(back.clone());
                        }
                    }
                    lines.push("History".to_string());
                    lines.push(status_meta(&doc.site, &self.region, self.page_index));
                    lines.push(format!("Issues {}", self.issue_count()));
                    lines.push(format!(
                        "title-actions:{}",
                        commands::TITLE_BAR_ACTIONS.join(",")
                    ));
                    if self.target == Target::SiteSettings {
                        if let Some(view) = &self.brand {
                            lines.extend(brand::view_lines(view));
                        }
                    }
                }
            }
        }
        if self.screen == Screen::Editor || self.screen == Screen::Welcome {
            lines.push(self.preview_status_text());
        }
        if self.preview_server.is_some() || self.preview_window_open {
            lines.push(format!("preview-width:{}", self.preview_width.label()));
            lines.push(format!("preview-focus:{}", self.preview_anchor_id()));
        }
        if self.screen == Screen::Editor {
            lines.push(self.build_status.clone());
            if self.issues_open {
                self.push_issue_lines(&mut lines);
            }
            if let Some(sheet) = &self.path_sheet {
                lines.push(if sheet.preview {
                    "Preview — output directory".to_string()
                } else {
                    "Export — output directory".to_string()
                });
                lines.push(sheet.path.clone());
                if let Some(err) = &sheet.error {
                    lines.push(err.clone());
                }
                lines.push("Cancel".to_string());
                lines.push(if sheet.preview {
                    "Build preview".to_string()
                } else {
                    "Export".to_string()
                });
            }
            if let Some(err) = &self.export_failure {
                lines.push("Export failed".to_string());
                lines.push(err.clone());
                lines.push("Close".to_string());
                lines.push("Retry".to_string());
            }
            if self.export_reveal.is_some() {
                lines.push("Reveal".to_string());
            }
            if let Some(done) = &self.export_done {
                lines.push("Website exported".to_string());
                lines.push(format!("{} pages written", done.pages_written));
                lines.push(format!("{} images", done.images_copied));
                lines.push(format!("{} obsolete removed", done.obsolete_removed));
                let count = done.broken_links.len();
                lines.push(format!(
                    "{count} broken link{}",
                    if count == 1 { "" } else { "s" }
                ));
                if done.wrote_404 {
                    lines.push("wrote 404.html".to_string());
                }
                lines.push(format!("Output {}", done.display));
                for link in done.broken_links.iter().take(8) {
                    lines.push(format!("broken:{link}"));
                }
                lines.push("Open folder".to_string());
                lines.push("Preview".to_string());
                lines.push("Close".to_string());
            }
            if self.browser_fallback {
                lines.push("Open in browser".to_string());
            }
        }
        if let Some(doc) = &self.document {
            if self.screen == Screen::Editor {
                lines.push(doc.indicator_text());
            }
        }
        if let Some(note) = &self.backup_note {
            lines.push(note.clone());
            lines.push("Restore checkpoint…".to_string());
            lines.push("Keep current".to_string());
        }
        if let Some(err) = self
            .document
            .as_ref()
            .and_then(|doc| doc.save_error.clone())
        {
            lines.push("Autosave failed".to_string());
            lines.push(err);
            lines.push("Save as…".to_string());
            lines.push("Retry".to_string());
        }
        if self.document.as_ref().is_some_and(|doc| doc.conflict) {
            lines.push("Changed on disk. Not overwritten. Reload, or keep yours.".to_string());
            lines.push("Reload".to_string());
            lines.push("Keep mine".to_string());
        }
        if self.new_site.open {
            lines.push("New site".to_string());
            lines.push("Ctrl Shift N".to_string());
            lines.push(format!("Folder {}", self.new_site.folder));
            lines.push(format!("Site name {}", self.new_site.project));
            lines.push(format!("new-site-field:{}", self.new_site.field));
            lines.push(format!("Slug: {}", self.slug_preview()));
            lines.push(format!("Template: {}", self.new_site.template.label()));
            lines.push(
                "Creates site.json and the starter kit (Gruntfile.js, package.json, .lando.yml, .ddev/config.yaml, source/, templates)."
                    .to_string(),
            );
            lines.push("The site name is public. The folder name is the project slug.".to_string());
            lines.push("Cancel".to_string());
            lines.push("Create".to_string());
            if let Some(err) = &self.new_site.error {
                lines.push(err.clone());
                if err.contains("already exists") {
                    lines.push("Open it".to_string());
                }
            }
        }
        if self.template_open {
            lines.push("New page — choose template".to_string());
            for name in PAGE_TEMPLATE_LABELS {
                lines.push(name.to_string());
            }
        }
        if self.switcher {
            lines.push("Recent sites".to_string());
            for recent in self.recents() {
                lines.push(recent.summary());
            }
            lines.push("Open…".to_string());
            lines.push("New site…".to_string());
            if self.recents().is_empty() {
                lines.push("No recent sites".to_string());
            }
        }
        if self.quit_dialog {
            lines.push("Unsaved changes. Quit anyway?".to_string());
            lines.push(self.quit_body());
            lines.push("Cancel".to_string());
            lines.push("Quit anyway".to_string());
        }
        if self.restore_open {
            lines.push("Restore from checkpoint?".to_string());
            lines.push(self.restore_body());
            lines.push("Cancel".to_string());
            lines.push("Restore".to_string());
        }
        if self.sidebar_collapsed_for(1280.0) {
            // Width-specific tooltips are added by `dock_notes` from render.
        }
        lines.extend(self.dock_notes(self.last_width));
        if self.insert_open {
            lines.push("Insert block…".to_string());
            lines
                .push("Type to filter | Up/Down: select | Enter: insert | Esc: cancel".to_string());
            for kind in self.filtered_kinds() {
                lines.push(dd_siteforge_core::edits::insert_group(kind).to_string());
                lines.push(kind.label().to_string());
            }
            let after = self
                .edit
                .last_insert
                .map(|kind| kind.label())
                .unwrap_or("the selection");
            let kinds = self.insert_kind_count();
            lines.push(format!("Enter inserts after {after} · {kinds} kinds"));
            if let Some(kind) = self.filtered_kinds().get(self.insert_index) {
                for line in kind.preview() {
                    lines.push(format!("library:{line}"));
                }
            }
        }
        if self.media_field.is_some() {
            lines.push("Media library".to_string());
            lines
                .push("Replace keeps the file name, so every use stays pointed at it.".to_string());
            let files = self.media_files();
            let selected = self.media_index_clamped(files.len());
            for (index, file) in files.iter().enumerate() {
                lines.push(format!("media:{}", file.name));
                if index == selected {
                    lines.push(format!("media-selected:{}", file.name));
                    if let (Some(width), Some(height)) = (file.width, file.height) {
                        lines.push(format!("media-size:{width} × {height}"));
                    }
                    if file.uses.is_empty() {
                        lines.push("media-where:unused".to_string());
                    } else {
                        for place in &file.uses {
                            lines.push(format!("media-where:{place}"));
                        }
                    }
                }
            }
        }
        if self.sections_open {
            lines.push("Saved sections".to_string());
            lines.push("Insert puts an independent copy on this page.".to_string());
            if let Some(doc) = &self.document {
                let len = doc.site.section_library.len();
                let selected = if len == 0 {
                    0
                } else {
                    self.sections_index.min(len - 1)
                };
                for (index, item) in doc.site.section_library.iter().enumerate() {
                    lines.push(format!("section-copy:{}", item.name));
                    if index == selected {
                        lines.push(format!("section-selected:{}", item.name));
                    }
                }
            }
        }
        if self.history_open {
            if self.history_confirm {
                lines.push("Replace the open site?".to_string());
                lines.push("This overwrites site.json.".to_string());
            } else {
                lines.push("Revision history".to_string());
                lines.push("Ctrl+S keeps a snapshot. Restore replaces the open site.".to_string());
            }
            let revisions = self.revisions();
            let selected = if revisions.is_empty() {
                0
            } else {
                self.history_index.min(revisions.len() - 1)
            };
            for (index, revision) in revisions.iter().enumerate() {
                lines.push(format!("revision:{}", revision.label));
                if index == selected {
                    lines.push(format!("revision-selected:{}", revision.label));
                }
            }
            if revisions.is_empty() {
                lines.push("No saved revisions yet.".to_string());
            }
        }
        if let Some(title) = &self.rename {
            lines.push("Rename page. Edit and press Enter.".to_string());
            lines.push(title.clone());
        }
        if let Some(index) = self.page_delete {
            let title = self
                .document
                .as_ref()
                .and_then(|doc| doc.site.pages.get(index))
                .map(|page| page.head.title.clone())
                .unwrap_or_default();
            lines.push(delete_page_heading(&title));
            lines.push("Enter deletes · Esc cancels. Ctrl+Z restores the page.".to_string());
        }
        // Spec 07 P3d: Enter copies as-is, 2 shrinks, Esc cancels.
        if let Some(offer) = &self.shrink {
            lines.push(format!(
                "This image is {} px on the long edge.",
                offer.long_edge
            ));
            lines.push("Copy as-is".to_string());
            lines.push("Shrink to 2560".to_string());
        }
        if self.edit.delete_toast.is_some() {
            lines.push("Undo".to_string());
            lines.push("Ctrl Z".to_string());
        }
        if self.edit.active().is_some_and(|draft| draft.expanded) {
            lines.push("Expanded markdown".to_string());
            if let Some(id) = self.edit.focused_id() {
                lines.push(format!("expanded:{id}"));
            }
        }
        self.push_notice_lines(&mut lines);
        if !self.preview_note.is_empty() {
            lines.push(self.preview_note.clone());
        }
        lines.extend(self.phase5_lines());
        lines.push(format!(
            "primary:{}",
            self.theme.gui.primary_button.as_str()
        ));
        lines.push(format!(
            "density:{}",
            match self.settings.density {
                crate::settings::Density::Compact => "compact",
                crate::settings::Density::Comfortable => "comfortable",
            }
        ));
        if let Some(id) = self.motion_id {
            let ms = crate::motion::plan(id, self.settings.reduced_motion).duration_ms;
            lines.push(format!("motion:{id}:{ms}ms"));
        }
        if self.keyboard_focus {
            let place = if self.palette.is_some() || self.find.is_some() {
                "inset"
            } else if self.zone == Zone::Inspector {
                "outer"
            } else {
                "inset"
            };
            lines.push(format!("focus-ring:{place}"));
        }
        if self.issues_open {
            lines.push(format!(
                "issues-height:{}",
                self.issues_height.round() as i32
            ));
        }
        lines.push(format!(
            "footer:{}",
            footer_chrome(self.last_width, self.appearance.is_some())
        ));
        if let Some(mark) = self.header_busy() {
            lines.push(format!("busy:{mark}"));
        }
        lines
    }

    fn header_busy(&self) -> Option<String> {
        if self.build_rx.is_some() || self.export_rx.is_some() || self.init_rx.is_some() {
            Some(busy_label(busy_now_ms()))
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn docks_visible(&self) -> (bool, bool) {
        self.docks(self.last_width)
    }

    #[cfg(test)]
    pub fn dock_notes(&self, width: f32) -> Vec<String> {
        let mut notes = Vec::new();
        let (sidebar, inspector) = self.docks(width);
        if !inspector {
            notes.push(show_inspector_tooltip());
        }
        if !sidebar {
            notes.push(show_sidebar_tooltip());
        }
        notes
    }

    fn docks(&self, width: f32) -> (bool, bool) {
        let sidebar = if width <= 720.0 {
            self.pin_sidebar
        } else {
            self.sidebar_open || self.pin_sidebar
        };
        let inspector = if width < 1000.0 {
            self.pin_inspector
        } else {
            self.inspector_open || self.pin_inspector
        };
        (sidebar, inspector)
    }

    #[cfg(test)]
    fn sidebar_collapsed_for(&self, _width: f32) -> bool {
        false
    }

    pub fn handle_key(&mut self, key: &str) {
        self.keyboard_focus = true;
        let key = key.to_ascii_lowercase();
        // Same actions as the title-bar buttons (J4). These stay available.
        if key == keys::TOGGLE_SIDEBAR_KEY {
            self.toggle_sidebar(self.last_width);
            return;
        }
        if key == keys::TOGGLE_INSPECTOR_KEY && self.screen == Screen::Editor {
            self.toggle_inspector(self.last_width);
            return;
        }
        if self.palette.is_some() {
            self.palette_key(&key);
            return;
        }
        if self.find.is_some() {
            self.find_key(&key);
            return;
        }
        if self.quit_dialog {
            self.key_quit_dialog(&key);
            return;
        }
        if self.restore_open {
            self.key_restore(&key);
            return;
        }
        if self.appearance.is_some() {
            self.appearance_key(&key);
            return;
        }
        if key == "ctrl-b" {
            if self.screen == Screen::Editor
                && self.path_sheet.is_none()
                && self.export_failure.is_none()
                && !self.new_site.open
            {
                self.begin_build();
            }
            return;
        }
        if self.template_open {
            self.key_template(&key);
            return;
        }
        if self.new_site.open {
            self.key_new_site(&key);
            return;
        }
        if self.switcher {
            self.key_switcher(&key);
            return;
        }
        if self.path_sheet.is_some() {
            self.key_path_sheet(&key);
            return;
        }
        if self.export_failure.is_some() {
            self.key_export_failure(&key);
            return;
        }
        if self.export_done.is_some() {
            if key == "escape" {
                self.export_done = None;
            }
            return;
        }
        if self.history_open {
            self.history_key(&key);
            return;
        }
        if self.page_delete.is_some() {
            self.page_delete_key(&key);
            return;
        }
        if self.issues_keys && self.key_issues(&key) {
            return;
        }
        if self.screen == Screen::Editor && self.edit_key(&key) {
            return;
        }
        if self.zone == Zone::Sidebar && self.screen == Screen::Editor {
            match key.as_str() {
                "left" => {
                    self.set_sidebar_branch(false);
                    return;
                }
                "right" => {
                    self.set_sidebar_branch(true);
                    return;
                }
                _ => {}
            }
        }
        if key == keys::OPEN_KEY {
            self.request_choose_file();
            return;
        }
        if key == "ctrl-4" {
            self.toggle_issues();
            return;
        }
        if key == "ctrl-1" {
            self.zone_sidebar();
            return;
        }
        if key == "ctrl-2" {
            self.zone_outline();
            return;
        }
        if key == "escape" {
            self.escape();
            return;
        }
        if key == "enter" {
            self.activate();
            return;
        }
        if key == "backspace" {
            self.backspace();
            return;
        }
        match commands::resolve(&key, self.settings.vim_keys, self.key_scope()) {
            KeyHit::Command(id) => self.run_command(id),
            KeyHit::Motion(Motion::Up) => self.move_sel(-1),
            KeyHit::Motion(Motion::Down) => self.move_sel(1),
            KeyHit::Motion(Motion::First) => self.move_edge(true),
            KeyHit::Motion(Motion::Last) => self.move_edge(false),
            KeyHit::Motion(Motion::Collapse) => self.collapse_focused(true),
            KeyHit::Motion(Motion::Expand) => self.collapse_focused(false),
            KeyHit::Verb(verb) => self.run_verb(verb),
            KeyHit::Type(ch) => self.type_list(ch),
            KeyHit::Ignore => {}
        }
    }

    fn key_quit_dialog(&mut self, key: &str) {
        match key {
            "escape" => self.quit_dialog = false,
            "enter" => {}
            _ => {}
        }
    }

    fn key_restore(&mut self, key: &str) {
        if key == "escape" {
            self.restore_open = false;
        }
    }

    fn key_template(&mut self, key: &str) {
        match key {
            "escape" => {
                self.template_open = false;
                self.toast("Add page cancelled.");
            }
            "up" if self.template_index > 0 => self.template_index -= 1,
            "down" if self.template_index + 1 < PAGE_TEMPLATE_LABELS.len() => {
                self.template_index += 1
            }
            "k" if self.settings.vim_keys && self.template_index > 0 => self.template_index -= 1,
            "j" if self.settings.vim_keys
                && self.template_index + 1 < PAGE_TEMPLATE_LABELS.len() =>
            {
                self.template_index += 1
            }
            "g" if self.settings.vim_keys => self.template_index = 0,
            "enter" => self.commit_template(),
            _ => {}
        }
    }

    fn key_new_site(&mut self, key: &str) {
        match key {
            "escape" => self.new_site.open = false,
            "enter" => {
                let _ = self.submit_new_site();
            }
            "backspace" => self.backspace_new_site(),
            "tab" => self.new_site.field = 1 - self.new_site.field.min(1),
            "left" | "right" => self.cycle_site_template(),
            other => {
                if let Some(ch) = typed_char(other) {
                    self.type_new_site(&ch.to_string());
                }
            }
        }
    }

    fn key_switcher(&mut self, key: &str) {
        let count = self.recents().len();
        match key {
            "escape" => self.switcher = false,
            "up" | "k" if self.switcher_index > 0 => self.switcher_index -= 1,
            "down" | "j" if self.switcher_index + 1 < count => self.switcher_index += 1,
            "enter" => {
                let recents = self.recents();
                if let Some(path) = recents
                    .get(self.switcher_index)
                    .map(|recent| recent.path.clone())
                {
                    self.switcher = false;
                    self.open_site(&path);
                }
            }
            keys::NEW_SITE_KEY => {
                self.switcher = false;
                self.open_new_site(None);
            }
            _ => {}
        }
    }

    fn escape(&mut self) {
        if self.screen == Screen::Welcome {
            if self.welcome_query.is_empty() {
                self.quit_now();
            } else {
                self.welcome_query.clear();
            }
            return;
        }
        if !self.filter.is_empty() {
            self.filter.clear();
        }
    }

    fn activate(&mut self) {
        match self.screen {
            Screen::Welcome => self.activate_welcome(),
            Screen::Editor => self.activate_outline(),
            Screen::Error => self.retry_load(),
            Screen::Loading => {}
        }
    }

    fn activate_welcome(&mut self) {
        let rows = self.welcome_items();
        let Some(row) = rows.get(self.welcome_index) else {
            self.toast("Type a path or pick a recent site.");
            return;
        };
        match &row.action {
            WelcomeAction::Open(path) => {
                let path = path.clone();
                self.open_site(&path);
            }
            WelcomeAction::CreateAt(path) => {
                let folder = path.parent().unwrap_or(path).display().to_string();
                self.open_new_site(Some(folder));
            }
            WelcomeAction::CreateHere => {
                self.open_new_site(Some(self.cwd.display().to_string()));
            }
            WelcomeAction::OpenExisting => {
                self.request_choose_file();
            }
            WelcomeAction::ExploreSample => {
                let overlay = self.overlay.as_deref().filter(|path| path.is_dir());
                match dd_siteforge_core::scaffold::ensure_sample_site(&self.session_path, overlay) {
                    Ok(path) => self.open_site(&path),
                    Err(err) => self.toast(err),
                }
            }
        }
    }

    fn activate_outline(&mut self) {
        let rows = self.outline();
        if let Some(row) = rows.get(self.outline_index) {
            self.target = row.target.clone();
            self.tab = None;
        }
    }

    fn move_sel(&mut self, delta: i32) {
        if self.screen == Screen::Welcome {
            let len = self.welcome_items().len() as i32;
            if len == 0 {
                return;
            }
            self.welcome_index = (self.welcome_index as i32 + delta).clamp(0, len - 1) as usize;
            return;
        }
        if self.screen != Screen::Editor {
            return;
        }
        if self.document.is_none() {
            return;
        }
        if self.zone == Zone::Sidebar {
            self.move_sidebar(delta);
            return;
        }
        let len = self.outline().len() as i32;
        if len == 0 {
            return;
        }
        self.outline_index = (self.outline_index as i32 + delta).clamp(0, len - 1) as usize;
        self.activate_outline();
    }

    fn backspace(&mut self) {
        if self.screen == Screen::Welcome {
            self.welcome_query.pop();
        } else if self.screen == Screen::Editor {
            self.filter.pop();
        }
    }

    pub fn open_site(&mut self, path: &Path) {
        let path = resolve_site_path(path);
        let label = folder_name(&path);
        self.loading_label = label.clone();
        // Loads are synchronous, same as the TUI. The loading screen is for a
        // slow read; tests call `show_loading` to render that state.
        match Document::load(path.clone()) {
            Ok(mut doc) => {
                ensure_section_ids(&mut doc.site);
                let (page, _row, region) =
                    session::load_from(&self.session_path).selection_for(&doc.path);
                self.page_index = page.min(doc.site.pages.len().saturating_sub(1));
                self.region = match region.as_str() {
                    "header" => SideTarget::Header,
                    "footer" => SideTarget::Footer,
                    "site" => SideTarget::Site,
                    _ => SideTarget::Page(self.page_index),
                };
                self.target = default_target(&self.region);
                self.outline_index = 0;
                self.tab = None;
                self.backup_note = backup_note(&doc.path);
                new_site::remember(
                    &self.session_path,
                    &doc.path,
                    self.page_index,
                    region_name(&self.region),
                );
                self.toast(format!("Opened {}", doc.path.display()));
                self.document = Some(doc);
                self.edit = GuiEdit::new();
                self.pending_save = None;
                self.quit_after_save = false;
                self.quit_block = None;
                self.zone = Zone::Outline;
                self.enum_open = None;
                self.load_error = None;
                self.screen = Screen::Editor;
                self.new_site.open = false;
                self.expanded_pages.clear();
                self.reveal_page_ancestors();
                self.sync_selection_indices();
            }
            Err(err) => {
                self.load_error = Some(LoadFailure {
                    path: path.clone(),
                    message: load_error_message(&path, &err),
                    folder: label,
                });
                self.document = None;
                self.screen = Screen::Error;
            }
        }
    }

    #[cfg(test)]
    pub fn show_loading(&mut self, label: &str) {
        self.loading_label = label.to_string();
        self.screen = Screen::Loading;
    }

    #[cfg(test)]
    pub fn show_phase(&mut self, phase: SavePhase) {
        if let Some(doc) = self.document.as_mut() {
            doc.show_phase(phase);
        }
    }

    pub fn retry_load(&mut self) {
        if let Some(err) = &self.load_error {
            let path = err.path.clone();
            self.open_site(&path);
        }
    }

    pub fn reveal_in_folder(&mut self) {
        let path = self
            .load_error
            .as_ref()
            .map(|err| err.path.clone())
            .or_else(|| self.document.as_ref().map(|doc| doc.path.clone()));
        let Some(path) = path else { return };
        let folder = path.parent().unwrap_or(path.as_path()).to_path_buf();
        self.revealed = Some(folder.clone());
        // A headless test has no portal. Don't inherit the test's stdout, or
        // xdg-open keeps the cargo pipe open after the process hangs.
        if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some() {
            let _ = std::process::Command::new("xdg-open")
                .arg(&folder)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
    }

    pub fn request_choose_file(&mut self) {
        // DESIGN-GAP: the file chooser is the XDG portal, which is not drawn
        // as a sheet. The button is the Screen 29 / Welcome action. Tests
        // finish the choice with `choose_file`.
        self.awaiting_choose = true;
    }

    pub fn choose_file(&mut self, path: PathBuf) {
        self.awaiting_choose = false;
        self.open_site(&path);
    }

    pub fn open_new_site(&mut self, folder: Option<String>) {
        self.play("sheet-open");
        self.new_site.open = true;
        self.new_site.error = None;
        self.new_site.field = 0;
        self.new_site.template = SiteStarter::Blank;
        if let Some(folder) = folder {
            self.new_site.folder = folder;
        }
        self.refresh_new_site_error();
    }

    pub fn submit_new_site(&mut self) -> Result<CreatedSite, String> {
        self.refresh_new_site_error();
        if self.new_site.folder.trim().is_empty() {
            let err = "Choose a folder.".to_string();
            self.new_site.error = Some(err.clone());
            return Err(err);
        }
        if self
            .new_site
            .error
            .as_ref()
            .is_some_and(|err| err.contains("already exists"))
        {
            return Err(self.new_site.error.clone().unwrap_or_default());
        }
        let folder = PathBuf::from(self.new_site.folder.trim());
        match new_site::create_new_site(
            &folder,
            &self.new_site.project,
            self.new_site.template,
            &self.session_path,
            self.overlay.as_deref(),
        ) {
            Ok(created) => {
                if !created.warnings.is_empty() {
                    self.toast(format!(
                        "Site created, but the starter kit wasn't fully written: {}",
                        created.warnings.join("; ")
                    ));
                }
                for note in &created.notes {
                    self.toast(note.clone());
                }
                let path = created.path.clone();
                self.new_site.open = false;
                self.open_site(&path);
                Ok(created)
            }
            Err(err) => {
                self.new_site.error = Some(err.clone());
                Err(err)
            }
        }
    }

    fn refresh_new_site_error(&mut self) {
        let folder = PathBuf::from(self.new_site.folder.trim());
        if self.new_site.folder.trim().is_empty() {
            self.new_site.error = None;
            return;
        }
        let site_json = if folder.ends_with("site.json") {
            folder
        } else {
            folder.join("site.json")
        };
        if site_json.exists() {
            self.new_site.error = Some("A site.json already exists here.".to_string());
        } else {
            self.new_site.error = None;
        }
    }

    fn slug_preview(&self) -> String {
        let folder = PathBuf::from(if self.new_site.folder.trim().is_empty() {
            self.cwd.display().to_string()
        } else {
            self.new_site.folder.trim().to_string()
        });
        new_site::project_slug(&folder)
    }

    fn cycle_site_template(&mut self) {
        self.new_site.template = self.new_site.template.cycle();
    }

    #[cfg(test)]
    pub fn use_business_template(&mut self) {
        self.new_site.template = SiteStarter::Business;
    }

    fn type_new_site(&mut self, text: &str) {
        if self.new_site.field == 0 {
            self.new_site.folder.push_str(text);
        } else {
            self.new_site.project.push_str(text);
        }
        self.refresh_new_site_error();
    }

    fn backspace_new_site(&mut self) {
        if self.new_site.field == 0 {
            self.new_site.folder.pop();
        } else {
            self.new_site.project.pop();
        }
        self.refresh_new_site_error();
    }

    pub fn open_existing_from_sheet(&mut self) {
        let folder = PathBuf::from(self.new_site.folder.trim());
        let path = if folder.ends_with("site.json") {
            folder
        } else {
            folder.join("site.json")
        };
        self.new_site.open = false;
        self.open_site(&path);
    }

    fn open_template(&mut self) {
        if self.document.is_none() {
            return;
        }
        self.template_open = true;
        self.template_index = 0;
        self.toast("New page: choose a template.");
    }

    fn commit_template(&mut self) {
        let which = self.template_index;
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        let before = doc.site.clone();
        let mut page = match which {
            1 => Page::from_template("", PageTemplate::HeroOnly),
            2 => Page::from_template("", PageTemplate::HeroPlusSection),
            3 => doc
                .site
                .pages
                .get(self.page_index)
                .map(Page::duplicate_from)
                .unwrap_or_else(|| Page::from_template("", PageTemplate::Blank)),
            4 => Page::from_template("", PageTemplate::BlogPost),
            _ => Page::from_template("", PageTemplate::Blank),
        };
        dedup_page(&doc.site.pages, &mut page);
        doc.site.pages.push(page);
        let index = doc.site.pages.len() - 1;
        doc.mark_dirty();
        self.page_index = index;
        self.region = SideTarget::Page(index);
        self.target = Target::PageHead;
        self.outline_index = 0;
        self.template_open = false;
        self.reveal_page_ancestors();
        self.sync_selection_indices();
        self.edit.record(before);
        self.toast("New page — fill in title and HEAD, Ctrl+S to add.");
    }

    fn redo(&mut self) {
        self.redo_edit();
    }

    fn checkpoint(&mut self) {
        if !self.gate_site_draft() {
            return;
        }
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        let mut applied = false;
        if self.edit.active_key().is_some() {
            match self.edit.commit(&mut doc.site) {
                Commit::Blocked(message) | Commit::Failed(message) => {
                    self.toast(message);
                    return;
                }
                Commit::ItemSaved => {
                    self.toast("Item saved — editing parent.");
                    return;
                }
                Commit::Applied => {
                    doc.mark_dirty();
                    applied = true;
                }
            }
        }
        let kind = if doc.conflict {
            SaveKind::Overwrite
        } else {
            SaveKind::Checkpoint
        };
        self.enqueue_save(kind);
        if applied {
            self.sync_selection_indices();
        }
    }

    #[cfg(test)]
    pub fn revealed(&self) -> Option<PathBuf> {
        self.revealed.clone()
    }

    pub fn new_site_folder(&mut self, folder: &str) {
        self.new_site.folder = folder.to_string();
        self.new_site.field = 0;
        self.refresh_new_site_error();
    }

    #[cfg(test)]
    pub fn new_site_project(&mut self, name: &str) {
        self.new_site.project = name.to_string();
        self.new_site.field = 1;
    }

    #[cfg(test)]
    pub fn select_sidebar_label(&mut self, label: &str) {
        let Some(doc) = &self.document else { return };
        let (rows, _) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
        if let Some(index) = rows.iter().position(|row| row.label == label) {
            self.select_sidebar(index);
        }
    }

    #[cfg(test)]
    pub fn select_outline_label(&mut self, label: &str) {
        let rows = self.outline();
        if let Some(index) = rows.iter().position(|row| row.label == label) {
            self.select_outline(index);
        }
    }

    /// Select a header or footer column in the proportional row.
    pub fn select_column(&mut self, label: &str) {
        let rows = self.outline();
        let Some(column) = rows
            .iter()
            .flat_map(|row| row.columns.iter())
            .find(|column| column.label == label)
        else {
            return;
        };
        self.target = column.target.clone();
        self.tab = None;
        self.remember_selection();
    }

    /// `row` or `stack` for the current region's column grids at a window width.
    #[cfg(test)]
    pub fn column_row_mode(&self, window_width: f32) -> &'static str {
        if self.document.is_none() {
            return "row";
        }
        let width = self.outline_content_width(window_width);
        let rows = self.outline();
        rows.iter()
            .find(|row| !row.columns.is_empty())
            .map(|row| crate::present::column_layout(&row.columns, width))
            .unwrap_or("row")
    }

    fn outline_content_width(&self, window_width: f32) -> f32 {
        let (sidebar, inspector) = self.docks(window_width);
        // The focused pane paints wider on top of the outline. Column layout
        // keeps the resting slots so a wide sidebar does not stack the grid.
        let resting = crate::density::metrics(self.settings.density);
        let mut width = window_width;
        if sidebar {
            width -= resting.sidebar_width;
        }
        if inspector {
            width -= resting.inspector_width;
        }
        (width - 24.0).max(0.0)
    }

    /// Resting sidebar is 280. Focus widens it by the vault column rule.
    fn sidebar_draw_width(&self, window_width: f32) -> f32 {
        let resting = crate::density::metrics(self.settings.density).sidebar_width;
        if self.zone == Zone::Sidebar && self.screen == Screen::Editor && !self.chrome_takes_keys()
        {
            dd_siteforge_core::panels::focused_panel_px(
                window_width,
                resting,
                crate::overflow::CHAR_PX,
            )
        } else {
            resting
        }
    }

    /// Resting inspector is 360. Focus widens it by the same rule.
    fn inspector_draw_width(&self, window_width: f32) -> f32 {
        let resting = crate::density::metrics(self.settings.density).inspector_width;
        if self.zone == Zone::Inspector
            && self.screen == Screen::Editor
            && !self.chrome_takes_keys()
        {
            dd_siteforge_core::panels::focused_panel_px(
                window_width,
                resting,
                crate::overflow::CHAR_PX,
            )
        } else {
            resting
        }
    }

    #[cfg(test)]
    pub fn testing_sidebar_width(&self, window_width: f32) -> f32 {
        self.sidebar_draw_width(window_width)
    }

    #[cfg(test)]
    pub fn testing_inspector_width(&self, window_width: f32) -> f32 {
        self.inspector_draw_width(window_width)
    }

    pub fn reload_from_disk(&mut self) {
        if let Some(doc) = self.document.as_mut() {
            if let Err(err) = doc.reload() {
                self.toast(format!("Failed to reload: {err}"));
            }
        }
        self.take_notice();
    }

    pub fn keep_mine(&mut self) {
        self.enqueue_save(SaveKind::Overwrite);
    }

    pub fn retry_save(&mut self) {
        if let Some(doc) = self.document.as_mut() {
            doc.retry_after = None;
            doc.dirty_since = Some(Instant::now() - document::AUTOSAVE_AFTER);
            if !doc.dirty {
                doc.dirty = true;
            }
        }
        self.enqueue_save(SaveKind::Autosave);
    }

    pub fn save_copy_to(&mut self, path: PathBuf) -> Result<(), String> {
        let site = self
            .document
            .as_ref()
            .map(|doc| doc.site.clone())
            .ok_or_else(|| "No site".to_string())?;
        storage::save_site(&path, &site).map_err(|err| err.to_string())?;
        let _ = site;
        self.awaiting_save_as = false;
        self.open_site(&path);
        if let Some(doc) = self.document.as_mut() {
            doc.save_error = None;
        }
        self.enqueue_save(SaveKind::Checkpoint);
        Ok(())
    }

    pub fn request_save_as(&mut self) {
        self.awaiting_save_as = true;
    }

    fn request_quit(&mut self) {
        if self.screen != Screen::Editor || self.document.is_none() {
            self.quit_now();
            return;
        }
        if !self.project_draft_for_write(true) {
            self.play("sheet-open");
            self.quit_dialog = true;
            return;
        }
        let failed = self
            .document
            .as_ref()
            .is_some_and(|doc| doc.phase() == SavePhase::Failed);
        let dirty = self.document.as_ref().is_some_and(|doc| doc.dirty);
        let busy = self.save_rx.is_some();
        if failed && !busy {
            self.play("sheet-open");
            self.quit_dialog = true;
            return;
        }
        if dirty || busy {
            self.quit_after_save = true;
            if busy {
                if dirty {
                    self.remember_pending(SaveKind::Autosave);
                }
            } else {
                self.enqueue_save(SaveKind::Autosave);
            }
            return;
        }
        self.quit_now();
    }

    pub fn confirm_quit(&mut self) {
        self.quit_dialog = false;
        self.quit_after_save = false;
        self.quit_now();
    }

    pub fn cancel_quit(&mut self) {
        self.quit_dialog = false;
    }

    fn quit_now(&mut self) {
        self.quit = true;
        if let Some(doc) = &self.document {
            let region = region_name(&self.region);
            new_site::remember(&self.session_path, &doc.path, self.page_index, region);
        }
    }

    fn quit_body(&self) -> String {
        if let Some(message) = &self.quit_block {
            return format!("{message} Quitting discards that edit.");
        }
        let when = self
            .document
            .as_ref()
            .map(|doc| crate::document::clock_label(doc.saved_at))
            .unwrap_or_else(|| "the last save".to_string());
        format!(
            "Autosave failed, so your edits since {when} are only in this window. Quitting now loses them."
        )
    }

    pub fn open_restore(&mut self) {
        if self.backup_available() {
            self.restore_open = true;
        }
    }

    pub fn confirm_restore(&mut self) {
        self.restore_open = false;
        let failed = self.load_error.as_ref().map(|err| err.path.clone());
        if let Some(path) = failed {
            if let Ok(doc) = Document::load(path) {
                self.document = Some(doc);
            }
        }
        if let Some(doc) = self.document.as_mut() {
            if let Err(err) = doc.restore_backup() {
                self.toast(err.to_string());
                return;
            }
        }
        self.take_notice();
        if let Some(doc) = &self.document {
            let path = doc.path.clone();
            self.open_site(&path);
            self.toast(format!(
                "Restored {path} from checkpoint.",
                path = path.display()
            ));
        }
    }

    fn restore_body(&self) -> String {
        let when = self
            .backup_mtime()
            .map(crate::document::backup_stamp)
            .unwrap_or_else(|| "an earlier checkpoint".to_string());
        format!(
            "This replaces site.json with site.json.backup (saved {when}). The current site.json is overwritten."
        )
    }

    fn backup_available(&self) -> bool {
        let path = self
            .document
            .as_ref()
            .map(|doc| doc.path.clone())
            .or_else(|| self.load_error.as_ref().map(|err| err.path.clone()));
        path.is_some_and(|path| checkpoint_path(&path).is_file())
    }

    fn backup_mtime(&self) -> Option<std::time::SystemTime> {
        let path = self
            .document
            .as_ref()
            .map(|doc| doc.path.clone())
            .or_else(|| self.load_error.as_ref().map(|err| err.path.clone()))?;
        std::fs::metadata(checkpoint_path(&path))
            .and_then(|meta| meta.modified())
            .ok()
    }

    pub fn dismiss_backup(&mut self) {
        self.backup_note = None;
    }

    fn open_preview(&mut self) {
        self.begin_preview();
    }

    fn site_root_of(&self) -> Option<PathBuf> {
        self.document.as_ref().map(|doc| site_root_path(&doc.path))
    }

    fn begin_export(&mut self) {
        self.begin_publish(false);
    }

    fn begin_preview(&mut self) {
        self.begin_publish(true);
    }

    fn begin_publish(&mut self, preview: bool) {
        if self.screen != Screen::Editor {
            return;
        }
        if !self.project_draft_for_write(true) {
            self.show_saved_site_issues();
            return;
        }
        if self.site_root_of().is_none() {
            self.toast("Open a site.json to preview.");
            return;
        }
        if self.document.is_none() {
            return;
        }
        if self.show_saved_site_issues() {
            return;
        }
        let export_dir = self
            .document
            .as_ref()
            .and_then(|doc| doc.site.export_dir.clone());
        match export_dir {
            Some(dir) if !dir.trim().is_empty() => self.start_export(dir, preview, false),
            _ => {
                self.play("sheet-open");
                self.path_sheet = Some(PathSheet {
                    preview,
                    path: "./web/".to_string(),
                    error: None,
                });
                if preview {
                    self.preview_window_open = true;
                }
            }
        }
    }

    fn start_export(&mut self, rel: String, preview: bool, refresh: bool) {
        if self.export_rx.is_some() {
            self.export_again = Some((rel, preview));
            return;
        }
        if !self.project_draft_for_write(true) {
            self.show_saved_site_issues();
            return;
        }
        let Some(doc) = self.document.as_ref() else {
            return;
        };
        let root = site_root_path(&doc.path);
        let site = doc.site.clone();
        let edits_at_start = doc.edits;
        let pages = site.pages.len();
        let normalized = publish::normalize_relative_path(&rel);
        let display = if normalized.is_empty() {
            root.display().to_string()
        } else {
            format!("./{normalized}/")
        };
        self.export_done = None;
        self.upsert_export_run(pages, &display);
        if preview || refresh {
            self.preview_building = true;
            self.preview_failed = false;
            self.preview_window_open = true;
            self.open_companion = true;
        }
        self.export_job = Some(PendingExport {
            preview: preview || refresh,
            refresh,
            edits_at_start,
        });
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(publish::run_export(&site, &root, &rel));
        });
        self.export_rx = Some(rx);
    }

    pub fn refresh_preview(&mut self) {
        if self.screen != Screen::Editor {
            return;
        }
        let Some(dir) = self
            .document
            .as_ref()
            .and_then(|doc| doc.site.export_dir.clone())
            .filter(|dir| !dir.trim().is_empty())
        else {
            self.begin_preview();
            return;
        };
        if self.preview_server.is_none() && !self.preview_window_open {
            self.begin_preview();
            return;
        }
        self.start_export(dir, true, true);
    }

    fn finish_export(&mut self, result: Result<publish::RanExport, String>) {
        let job = self.export_job.take();
        let pending = job.unwrap_or(PendingExport {
            preview: false,
            refresh: false,
            edits_at_start: 0,
        });
        self.export_progress.clear();
        self.preview_building = false;
        match result {
            Ok(ran) => {
                if let Some(doc) = self.document.as_mut() {
                    doc.site.export_dir = Some(ran.normalized.clone());
                    doc.mark_dirty_quiet();
                }
                self.replace_export_run(publish::export_toast(&ran.report, &ran.display));
                if !pending.preview {
                    self.export_reveal = Some(ran.output.clone());
                    self.export_done =
                        Some(publish::ExportDone::from_report(&ran.report, &ran.display));
                    self.play("sheet-open");
                }
                if pending.preview {
                    self.preview_rendered_edits = pending.edits_at_start;
                    self.preview_at = SystemTime::now();
                    self.preview_failed = false;
                    self.finish_preview_server(ran.output, pending.refresh);
                }
            }
            Err(message) => {
                if pending.refresh {
                    let detail = message
                        .strip_prefix("Export failed: ")
                        .unwrap_or(&message)
                        .to_string();
                    self.replace_export_run(format!("Preview refresh failed: {detail}"));
                    self.preview_failed = true;
                } else if pending.preview {
                    let detail = message
                        .strip_prefix("Export failed: ")
                        .unwrap_or(&message)
                        .to_string();
                    self.replace_export_run(format!("Preview failed: {detail}"));
                    self.preview_failed = true;
                    self.play("sheet-open");
                    self.export_failure = Some(detail);
                } else {
                    let detail = message
                        .strip_prefix("Export failed: ")
                        .unwrap_or(&message)
                        .to_string();
                    self.clear_export_run();
                    self.play("sheet-open");
                    self.export_failure = Some(detail);
                }
            }
        }
        if let Some((rel, preview)) = self.export_again.take() {
            self.start_export(rel, preview, false);
        }
    }

    fn finish_preview_server(&mut self, output: PathBuf, refresh: bool) {
        let slug = self.current_slug();
        let pretty = self
            .document
            .as_ref()
            .is_some_and(|doc| doc.site.pretty_urls);
        if let Some(server) = self.preview_server.as_ref() {
            server.set_root(output);
            server.set_frame(self.preview_width.px());
            self.sync_follow();
            let url = server.url_for(&slug, pretty);
            self.browser_urls.push(url.clone());
            if refresh {
                self.toast(format!("Preview updated — refresh {url}"));
            }
            return;
        }
        match StaticServer::start(output) {
            Ok(server) => {
                server.set_frame(self.preview_width.px());
                let url = server.url_for(&slug, pretty);
                self.preview_server = Some(server);
                self.sync_follow();
                self.launch_browser(&url);
            }
            Err(err) => {
                self.preview_failed = true;
                self.toast(format!("Preview server failed: {err}"));
            }
        }
    }

    fn launch_browser(&mut self, url: &str) {
        self.browser_urls.push(url.to_string());
        if !self.quit_runtime {
            self.toast(format!("Opening {url} in browser…"));
            return;
        }
        match preview::open_in_browser(url) {
            Ok(()) => self.toast(format!("Opening {url} in browser…")),
            Err(err) => self.toast(format!("Browser open failed: {err}")),
        }
    }

    fn current_slug(&self) -> String {
        let Some(doc) = self.document.as_ref() else {
            return "index".to_string();
        };
        doc.site
            .pages
            .get(self.page_index)
            .map(|page| page.slug.clone())
            .filter(|slug| !slug.trim().is_empty())
            .unwrap_or_else(|| "index".to_string())
    }

    fn current_preview_file(&self) -> String {
        let pretty = self
            .document
            .as_ref()
            .is_some_and(|doc| doc.site.pretty_urls);
        page_file_name(&self.current_slug(), pretty)
    }

    fn sync_follow(&self) {
        let Some(server) = self.preview_server.as_ref() else {
            return;
        };
        if self.preview_follow {
            server.set_follow(&self.current_preview_file());
        } else {
            server.set_follow("");
        }
        self.sync_preview_focus();
    }

    fn sync_preview_focus(&self) {
        let Some(server) = self.preview_server.as_ref() else {
            return;
        };
        server.set_focus(&self.preview_anchor_id());
    }

    fn preview_anchor_id(&self) -> String {
        let Some(anchor) = self.preview_anchor() else {
            return String::new();
        };
        match anchor {
            PreviewAnchor::Hero(node) => anchor::hero(node),
            PreviewAnchor::Section(node) => anchor::section(anchor::AnchorPlace::Page, node),
            PreviewAnchor::Column(node, column) => {
                anchor::column(anchor::AnchorPlace::Page, node, column)
            }
            PreviewAnchor::Component(node, column, component) => {
                anchor::component(anchor::AnchorPlace::Page, node, column, component)
            }
            PreviewAnchor::Item(node, column, component, item) => {
                anchor::item(anchor::AnchorPlace::Page, node, column, component, item)
            }
            PreviewAnchor::HeaderRoot => anchor::root(anchor::AnchorPlace::Header).to_string(),
            PreviewAnchor::HeaderAlert => anchor::header_alert().to_string(),
            PreviewAnchor::HeaderSection(index) => {
                anchor::section(anchor::AnchorPlace::Header, index)
            }
            PreviewAnchor::HeaderColumn(section, column) => {
                anchor::column(anchor::AnchorPlace::Header, section, column)
            }
            PreviewAnchor::HeaderComponent(section, column, component) => {
                anchor::component(anchor::AnchorPlace::Header, section, column, component)
            }
            PreviewAnchor::HeaderItem(section, column, component, item) => anchor::item(
                anchor::AnchorPlace::Header,
                section,
                column,
                component,
                item,
            ),
            PreviewAnchor::FooterRoot => anchor::root(anchor::AnchorPlace::Footer).to_string(),
            PreviewAnchor::FooterSection(index) => {
                anchor::section(anchor::AnchorPlace::Footer, index)
            }
            PreviewAnchor::FooterColumn(section, column) => {
                anchor::column(anchor::AnchorPlace::Footer, section, column)
            }
            PreviewAnchor::FooterComponent(section, column, component) => {
                anchor::component(anchor::AnchorPlace::Footer, section, column, component)
            }
            PreviewAnchor::FooterItem(section, column, component, item) => anchor::item(
                anchor::AnchorPlace::Footer,
                section,
                column,
                component,
                item,
            ),
        }
    }

    fn preview_anchor(&self) -> Option<PreviewAnchor> {
        match &self.target {
            Target::Hero(node) => Some(PreviewAnchor::Hero(*node)),
            Target::Section(node) => Some(PreviewAnchor::Section(*node)),
            Target::Column { node, column } => Some(PreviewAnchor::Column(*node, *column)),
            Target::Component {
                node,
                column,
                component,
            } => Some(PreviewAnchor::Component(*node, *column, *component)),
            Target::CardItem {
                node,
                column,
                component,
                item,
            } => Some(PreviewAnchor::Item(*node, *column, *component, *item)),
            Target::HeaderAlert => Some(PreviewAnchor::HeaderAlert),
            Target::RegionRoot => match self.region {
                SideTarget::Header => Some(PreviewAnchor::HeaderRoot),
                SideTarget::Footer => Some(PreviewAnchor::FooterRoot),
                _ => None,
            },
            Target::RegionSection(index) => match self.region {
                SideTarget::Header => Some(PreviewAnchor::HeaderSection(*index)),
                SideTarget::Footer => Some(PreviewAnchor::FooterSection(*index)),
                _ => None,
            },
            Target::RegionColumn { section, column } => match self.region {
                SideTarget::Header => Some(PreviewAnchor::HeaderColumn(*section, *column)),
                SideTarget::Footer => Some(PreviewAnchor::FooterColumn(*section, *column)),
                _ => None,
            },
            Target::RegionComponent {
                section,
                column,
                component,
            } => match self.region {
                SideTarget::Header => Some(PreviewAnchor::HeaderComponent(
                    *section, *column, *component,
                )),
                SideTarget::Footer => Some(PreviewAnchor::FooterComponent(
                    *section, *column, *component,
                )),
                _ => None,
            },
            Target::PageHead | Target::SiteSettings => None,
        }
    }

    /// A click in the browser selects that block in the outline.
    fn take_preview_pick(&mut self) -> bool {
        let Some(server) = self.preview_server.as_ref() else {
            return false;
        };
        let Some((path, id)) = server.take_pick() else {
            return false;
        };
        let Some(anchor) = anchor::parse(&id) else {
            return false;
        };
        let Some((region, target)) = self.selection_for_anchor(anchor) else {
            return false;
        };
        if !path.is_empty()
            && let Some(index) = self.page_index_for_preview_path(&path)
        {
            self.page_index = index;
        }
        let region = match region {
            SideTarget::Page(_) => SideTarget::Page(self.page_index),
            other => other,
        };
        if self.region == region && self.target == target {
            return false;
        }
        self.enum_open = None;
        self.leave_draft();
        self.zone = Zone::Outline;
        self.region = region;
        self.target = target;
        self.sync_selection_indices();
        self.remember_selection();
        self.sync_follow();
        true
    }

    fn page_index_for_preview_path(&self, path: &str) -> Option<usize> {
        let doc = self.document.as_ref()?;
        let pretty = doc.site.pretty_urls;
        doc.site
            .pages
            .iter()
            .position(|page| serve::follow_same(&page_file_name(&page.slug, pretty), path))
    }

    fn selection_for_anchor(&self, anchor: PreviewAnchor) -> Option<(SideTarget, Target)> {
        let doc = self.document.as_ref()?;
        let site = &doc.site;
        let page = self.page_index;
        match anchor {
            PreviewAnchor::Hero(node) => matches!(
                site.pages.get(page)?.nodes.get(node),
                Some(dd_siteforge_core::model::PageNode::Hero(_))
            )
            .then_some((SideTarget::Page(page), Target::Hero(node))),
            PreviewAnchor::Section(node) => matches!(
                site.pages.get(page)?.nodes.get(node),
                Some(dd_siteforge_core::model::PageNode::Section(_))
            )
            .then_some((SideTarget::Page(page), Target::Section(node))),
            PreviewAnchor::Column(node, column) => site
                .pages
                .get(page)?
                .nodes
                .get(node)
                .and_then(|node| match node {
                    dd_siteforge_core::model::PageNode::Section(section) => {
                        section.columns.get(column)
                    }
                    _ => None,
                })
                .map(|_| (SideTarget::Page(page), Target::Column { node, column })),
            PreviewAnchor::Component(node, column, component) => site
                .pages
                .get(page)?
                .nodes
                .get(node)
                .and_then(|node| match node {
                    dd_siteforge_core::model::PageNode::Section(section) => {
                        section.columns.get(column)?.components.get(component)
                    }
                    _ => None,
                })
                .map(|_| {
                    (
                        SideTarget::Page(page),
                        Target::Component {
                            node,
                            column,
                            component,
                        },
                    )
                }),
            PreviewAnchor::Item(node, column, component, item) => site
                .pages
                .get(page)?
                .nodes
                .get(node)
                .and_then(|node| match node {
                    dd_siteforge_core::model::PageNode::Section(section) => {
                        let component = section.columns.get(column)?.components.get(component)?;
                        match component {
                            dd_siteforge_core::model::SectionComponent::Card(card) => {
                                card.items.get(item)
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                })
                .map(|_| {
                    (
                        SideTarget::Page(page),
                        Target::CardItem {
                            node,
                            column,
                            component,
                            item,
                        },
                    )
                }),
            PreviewAnchor::HeaderRoot => Some((SideTarget::Header, Target::RegionRoot)),
            PreviewAnchor::HeaderAlert if site.header.alert.is_some() => {
                Some((SideTarget::Header, Target::HeaderAlert))
            }
            PreviewAnchor::HeaderAlert => None,
            PreviewAnchor::HeaderSection(index) => site
                .header
                .sections
                .get(index)
                .map(|_| (SideTarget::Header, Target::RegionSection(index))),
            PreviewAnchor::HeaderColumn(section, column) => site
                .header
                .sections
                .get(section)?
                .columns
                .get(column)
                .map(|_| (SideTarget::Header, Target::RegionColumn { section, column })),
            PreviewAnchor::HeaderComponent(section, column, component)
            | PreviewAnchor::HeaderItem(section, column, component, _) => site
                .header
                .sections
                .get(section)?
                .columns
                .get(column)?
                .components
                .get(component)
                .map(|_| {
                    (
                        SideTarget::Header,
                        Target::RegionComponent {
                            section,
                            column,
                            component,
                        },
                    )
                }),
            PreviewAnchor::FooterRoot => Some((SideTarget::Footer, Target::RegionRoot)),
            PreviewAnchor::FooterSection(index) => site
                .footer
                .sections
                .get(index)
                .map(|_| (SideTarget::Footer, Target::RegionSection(index))),
            PreviewAnchor::FooterColumn(section, column) => site
                .footer
                .sections
                .get(section)?
                .columns
                .get(column)
                .map(|_| (SideTarget::Footer, Target::RegionColumn { section, column })),
            PreviewAnchor::FooterComponent(section, column, component)
            | PreviewAnchor::FooterItem(section, column, component, _) => site
                .footer
                .sections
                .get(section)?
                .columns
                .get(column)?
                .components
                .get(component)
                .map(|_| {
                    (
                        SideTarget::Footer,
                        Target::RegionComponent {
                            section,
                            column,
                            component,
                        },
                    )
                }),
        }
    }

    pub fn open_current_preview(&mut self) {
        let url = self.preview_chrome().url;
        if url.starts_with("http://") || url.starts_with("https://") {
            self.launch_browser(&url);
        }
    }

    pub fn toggle_follow(&mut self) {
        self.preview_follow = !self.preview_follow;
        self.sync_follow();
    }

    pub fn set_preview_width(&mut self, width: crate::publish::PreviewWidth) {
        self.preview_width = width;
        if let Some(server) = self.preview_server.as_ref() {
            server.set_frame(width.px());
        }
    }

    pub fn preview_colors(&self) -> (gpui::Hsla, gpui::Hsla, gpui::Hsla, gpui::Hsla) {
        let theme = &self.theme.gui;
        (
            crate::paint::token(theme, "surface.base"),
            crate::paint::token(theme, "text.primary"),
            crate::paint::token(theme, "text.secondary"),
            crate::paint::token(theme, "border.subtle"),
        )
    }

    pub fn preview_chrome(&self) -> PreviewChrome {
        PreviewChrome {
            url: self
                .browser_urls
                .last()
                .cloned()
                .unwrap_or_else(|| "Preview".to_string()),
            status: self.preview_status_text(),
            follow: self.preview_follow,
            site_name: self.title_name(),
            width: self.preview_width,
        }
    }

    fn preview_view(&self) -> PreviewView {
        if self.preview_building {
            return PreviewView::Building;
        }
        if self.preview_failed {
            return PreviewView::Error;
        }
        if self.preview_server.is_none() {
            return if self.preview_window_open {
                PreviewView::NotBuilt
            } else {
                PreviewView::Closed
            };
        }
        let edits = self.document.as_ref().map(|doc| doc.edits).unwrap_or(0);
        if edits > self.preview_rendered_edits {
            PreviewView::Stale {
                edits: edits - self.preview_rendered_edits,
            }
        } else {
            PreviewView::Live
        }
    }

    fn preview_status_text(&self) -> String {
        if self.screen == Screen::Error {
            return "Couldn't load site.json".to_string();
        }
        if self.screen == Screen::Loading {
            return "Loading…".to_string();
        }
        publish::preview_status(self.preview_view(), self.preview_at)
    }

    fn begin_build(&mut self) {
        if self.build_rx.is_some() {
            self.toast(publish::BUILD_ALREADY);
            return;
        }
        let Some(root) = self.site_root_of() else {
            return;
        };
        let cmd = dd_siteforge_core::asset_build::asset_build_command(&root);
        self.build_status = publish::build_running(&cmd);
        self.toast(self.build_status.clone());
        self.build_rx = Some(dd_siteforge_core::asset_build::spawn_asset_build(root));
    }

    fn begin_init_kit(&mut self) {
        self.spawn_init(true);
    }

    fn begin_init_templates(&mut self) {
        self.spawn_init(false);
    }

    fn spawn_init(&mut self, kit: bool) {
        if self.init_rx.is_some() {
            return;
        }
        let Some(doc) = self.document.as_ref() else {
            return;
        };
        let root = site_root_path(&doc.path);
        let project = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "site".to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = if kit {
                publish::seed_kit(&root, &project)
            } else {
                publish::seed_template_files(&root)
            };
            let _ = tx.send(result);
        });
        self.init_rx = Some(rx);
    }

    pub fn poll_jobs(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = self.save_rx.as_ref() {
            match rx.try_recv() {
                Ok((kind, result)) => {
                    changed = true;
                    self.save_rx = None;
                    let finished_path = self.save_path.take();
                    let revision = self.save_revision;
                    let current = self.document.as_ref().map(|doc| doc.path.clone());
                    if finished_path == current {
                        let refresh = self.preview_server.is_some() && kind == SaveKind::Autosave;
                        if let Some(doc) = self.document.as_mut() {
                            doc.apply_job(kind, result, Instant::now(), revision);
                        }
                        self.take_notice();
                        if refresh {
                            self.refresh_preview();
                        }
                        self.pump_pending_save();
                    } else {
                        self.pending_save = None;
                        self.quit_after_save = false;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    changed = true;
                    self.save_rx = None;
                    self.save_path = None;
                    if let Some(doc) = self.document.as_mut() {
                        doc.saving = false;
                        doc.save_error = Some("save thread stopped.".to_string());
                        doc.notice = Some("Failed to save: save thread stopped.".to_string());
                    }
                    self.take_notice();
                    self.pump_pending_save();
                }
            }
        }
        if let Some(rx) = self.build_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(message)) => {
                    changed = true;
                    self.build_rx = None;
                    self.build_status = message.clone();
                    if let Some(server) = self.preview_server.as_ref() {
                        server.bump_generation();
                    }
                    self.toast(message);
                }
                Ok(Err(message)) => {
                    changed = true;
                    self.build_rx = None;
                    self.build_status = message.clone();
                    self.toast(message);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    changed = true;
                    self.build_rx = None;
                    self.build_status = publish::BUILD_STOPPED.to_string();
                    self.toast(publish::BUILD_STOPPED);
                }
            }
        }
        if let Some(rx) = self.export_rx.as_ref() {
            match rx.try_recv() {
                Ok(result) => {
                    changed = true;
                    self.export_rx = None;
                    self.finish_export(result);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    changed = true;
                    self.export_rx = None;
                    self.finish_export(Err("Export failed: export thread stopped.".to_string()));
                }
            }
        }
        if let Some(rx) = self.init_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(notes)) => {
                    changed = true;
                    self.init_rx = None;
                    for note in notes {
                        self.toast(note);
                    }
                }
                Ok(Err(err)) => {
                    changed = true;
                    self.init_rx = None;
                    self.toast(err);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    changed = true;
                    self.init_rx = None;
                }
            }
        }
        changed
    }

    fn key_path_sheet(&mut self, key: &str) {
        let preview = self.path_sheet.as_ref().is_some_and(|sheet| sheet.preview);
        match key {
            "escape" => {
                self.path_sheet = None;
                if preview {
                    self.preview_window_open = self.preview_server.is_some();
                }
                self.toast(if preview {
                    "Preview cancelled."
                } else {
                    "Export cancelled."
                });
            }
            "enter" | "ctrl-s" => {
                let path = self
                    .path_sheet
                    .as_ref()
                    .map(|sheet| sheet.path.clone())
                    .unwrap_or_default();
                self.commit_path(path, preview);
            }
            "backspace" => {
                if let Some(sheet) = self.path_sheet.as_mut() {
                    sheet.path.pop();
                    sheet.error = None;
                }
            }
            other => {
                if let Some(ch) = typed_char(other) {
                    if let Some(sheet) = self.path_sheet.as_mut() {
                        sheet.path.push(ch);
                        sheet.error = None;
                    }
                }
            }
        }
    }

    fn commit_path(&mut self, path: String, preview: bool) {
        let trimmed = path.trim().to_string();
        if trimmed.is_empty() {
            let message = if preview {
                "Preview path required."
            } else {
                "Export path required."
            };
            if let Some(sheet) = self.path_sheet.as_mut() {
                sheet.error = Some(message.to_string());
            }
            return;
        }
        let Some(root) = self.site_root_of() else {
            return;
        };
        if join_inside(&root, &trimmed).is_none() {
            if let Some(sheet) = self.path_sheet.as_mut() {
                sheet.error = Some("Export path must stay inside the site directory.".to_string());
            }
            return;
        }
        self.path_sheet = None;
        self.start_export(trimmed, preview, false);
    }

    fn key_export_failure(&mut self, key: &str) {
        match key {
            "escape" => self.export_failure = None,
            "enter" => {
                self.export_failure = None;
                self.begin_export();
            }
            _ => {}
        }
    }

    fn toggle_issues(&mut self) {
        if self.screen != Screen::Editor {
            return;
        }
        self.issues_open = !self.issues_open;
        if self.issues_open {
            self.refresh_validation();
            self.issues_keys = true;
        } else {
            self.issues_keys = false;
        }
    }

    fn open_validation(&mut self) {
        if self.screen != Screen::Editor {
            return;
        }
        self.refresh_validation();
        self.issues_open = true;
        self.issues_health = false;
        self.issues_index = 0;
        self.issues_keys = true;
        if self.validation.is_empty() {
            self.toast("No validation errors.");
        }
    }

    fn open_health(&mut self) {
        if self.screen != Screen::Editor {
            return;
        }
        self.issues_open = true;
        self.issues_health = true;
        self.issues_index = 0;
        self.issues_keys = true;
    }

    fn refresh_validation(&mut self) {
        let Some(root) = self.site_root_of() else {
            self.validation.clear();
            return;
        };
        let Some(doc) = self.document.as_ref() else {
            return;
        };
        self.validation = validate_site_with_root(&doc.site, Some(&root));
    }

    fn key_issues(&mut self, key: &str) -> bool {
        let len = if self.issues_health {
            self.health_items().len()
        } else {
            self.validation.len()
        };
        match key {
            "up" | "k" => {
                self.issues_index = self.issues_index.saturating_sub(1);
                true
            }
            "down" | "j" => {
                if self.issues_index + 1 < len {
                    self.issues_index += 1;
                }
                true
            }
            "pageup" => {
                self.issues_index = self.issues_index.saturating_sub(5);
                true
            }
            "pagedown" => {
                if len > 0 {
                    self.issues_index = (self.issues_index + 5).min(len - 1);
                }
                true
            }
            "enter" => {
                self.activate_issue();
                true
            }
            "escape" => {
                self.issues_keys = false;
                true
            }
            _ => false,
        }
    }

    fn health_items(&self) -> Vec<dd_siteforge_core::health::HealthItem> {
        let Some(doc) = self.document.as_ref() else {
            return Vec::new();
        };
        page_health(&doc.site, self.page_index)
    }

    fn activate_issue(&mut self) {
        if self.issues_health {
            return;
        }
        let Some(issue) = self.validation.get(self.issues_index).cloned() else {
            return;
        };
        let Some(target) = issue.target.clone() else {
            return;
        };
        self.jump_to_target(&target);
    }

    pub fn jump_to_issue(&mut self, index: usize) -> bool {
        self.issues_index = index;
        let Some(issue) = self.validation.get(index).cloned() else {
            return false;
        };
        let Some(target) = issue.target else {
            return false;
        };
        self.jump_to_target(&target);
        true
    }

    fn jump_to_target(&mut self, target: &dd_siteforge_core::IssueTarget) {
        let field = target.field.clone();
        match &target.node {
            IssueNode::Site => {
                self.region = SideTarget::Site;
                self.target = Target::SiteSettings;
            }
            IssueNode::Page(index) => {
                self.region = SideTarget::Page(*index);
                self.page_index = *index;
                self.target = Target::PageHead;
            }
            IssueNode::Hero { page, node } => {
                self.region = SideTarget::Page(*page);
                self.page_index = *page;
                self.target = Target::Hero(*node);
            }
            IssueNode::Section { page, node } => {
                self.region = SideTarget::Page(*page);
                self.page_index = *page;
                self.target = Target::Section(*node);
            }
            IssueNode::Column { page, node, column } => {
                self.region = SideTarget::Page(*page);
                self.page_index = *page;
                self.target = Target::Column {
                    node: *node,
                    column: *column,
                };
            }
            IssueNode::Component {
                page,
                node,
                column,
                component,
            } => {
                self.region = SideTarget::Page(*page);
                self.page_index = *page;
                self.target = Target::Component {
                    node: *node,
                    column: *column,
                    component: *component,
                };
            }
            IssueNode::Header => {
                self.region = SideTarget::Header;
                self.target = Target::RegionRoot;
            }
            IssueNode::HeaderSection(index) => {
                self.region = SideTarget::Header;
                self.target = Target::RegionSection(*index);
            }
            IssueNode::HeaderColumn { section, column } => {
                self.region = SideTarget::Header;
                self.target = Target::RegionColumn {
                    section: *section,
                    column: *column,
                };
            }
            IssueNode::Footer => {
                self.region = SideTarget::Footer;
                self.target = Target::RegionRoot;
            }
            IssueNode::FooterSection(index) => {
                self.region = SideTarget::Footer;
                self.target = Target::RegionSection(*index);
            }
            IssueNode::FooterColumn { section, column } => {
                self.region = SideTarget::Footer;
                self.target = Target::RegionColumn {
                    section: *section,
                    column: *column,
                };
            }
        }
        self.zone = Zone::Inspector;
        self.inspector_open = true;
        self.sync_selection_indices();
        self.open_current_draft();
        if let Some(field) = field.as_deref() {
            let _ = self.focus_field_id(field);
        }
        self.sync_follow();
    }

    fn sync_selection_indices(&mut self) {
        self.reveal_page_ancestors();
        let sidebar_index = {
            let Some(doc) = self.document.as_ref() else {
                return;
            };
            let (rows, _) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
            rows.iter().position(|row| row.target == self.region)
        };
        if let Some(index) = sidebar_index {
            self.sidebar_index = index;
        }
        let outline = self.outline();
        if let Some(index) = outline.iter().position(|row| row.target == self.target) {
            self.outline_index = index;
        }
    }

    pub fn select_sidebar(&mut self, index: usize) {
        let target = {
            let Some(doc) = &self.document else { return };
            let (rows, _) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
            let Some(row) = rows.get(index) else { return };
            row.target.clone()
        };
        self.enum_open = None;
        self.zone = Zone::Sidebar;
        self.sidebar_index = index;
        self.region = target.clone();
        if let SideTarget::Page(page) = target {
            self.page_index = page;
            self.reveal_page_ancestors();
        }
        self.target = default_target(&self.region);
        self.outline_index = 0;
        self.tab = None;
        self.remember_selection();
        self.sync_follow();
    }

    /// Expand ancestors of the current page so its row is in the list.
    /// The page itself stays collapsed.
    fn reveal_page_ancestors(&mut self) {
        let Some(doc) = &self.document else {
            return;
        };
        if doc.site.pages.is_empty() {
            return;
        }
        let mut cur = self.page_index.min(doc.site.pages.len() - 1);
        let mut ids = Vec::new();
        for _ in 0..doc.site.pages.len() {
            let Some(parent) = page_parent_index(&doc.site.pages, cur) else {
                break;
            };
            if parent == cur {
                break;
            }
            if let Some(id) = doc.site.pages.get(parent).map(|page| page.id.clone()) {
                ids.push(id);
            }
            cur = parent;
        }
        for id in ids {
            self.expanded_pages.insert(id);
        }
    }

    fn page_is_under(&self, page_idx: usize, ancestor: usize) -> bool {
        let Some(doc) = &self.document else {
            return false;
        };
        if page_idx == ancestor || page_idx >= doc.site.pages.len() {
            return false;
        }
        let mut cur = page_idx;
        for _ in 0..doc.site.pages.len() {
            let Some(parent) = page_parent_index(&doc.site.pages, cur) else {
                return false;
            };
            if parent == ancestor {
                return true;
            }
            if parent == cur {
                return false;
            }
            cur = parent;
        }
        false
    }

    fn page_branch_open(&self, page_idx: usize) -> bool {
        self.document
            .as_ref()
            .and_then(|doc| doc.site.pages.get(page_idx))
            .is_some_and(|page| self.expanded_pages.contains(&page.id))
    }

    fn set_page_branch(&mut self, page_idx: usize, expanded: bool) {
        let Some(id) = self
            .document
            .as_ref()
            .and_then(|doc| doc.site.pages.get(page_idx))
            .map(|page| page.id.clone())
        else {
            return;
        };
        if expanded {
            self.expanded_pages.insert(id);
        } else {
            self.expanded_pages.remove(&id);
            if self.page_is_under(self.page_index, page_idx) {
                self.page_index = page_idx;
                self.region = SideTarget::Page(page_idx);
                self.target = default_target(&self.region);
                self.outline_index = 0;
                self.tab = None;
            }
        }
        self.sync_selection_indices();
    }

    fn toggle_sidebar_row(&mut self, index: usize) {
        let Some(page_idx) = self.sidebar_page_at(index) else {
            return;
        };
        let open = if self.filter.trim().is_empty() {
            self.sidebar_row_expanded(index)
        } else {
            self.page_branch_open(page_idx)
        };
        self.set_page_branch(page_idx, !open);
    }

    fn set_sidebar_branch(&mut self, expand: bool) {
        let Some(page_idx) = self.sidebar_page_at(self.sidebar_index) else {
            return;
        };
        let open = if self.filter.trim().is_empty() {
            self.sidebar_row_expanded(self.sidebar_index)
        } else {
            self.page_branch_open(page_idx)
        };
        if open == expand {
            return;
        }
        self.set_page_branch(page_idx, expand);
    }

    fn sidebar_page_at(&self, index: usize) -> Option<usize> {
        let doc = self.document.as_ref()?;
        let (rows, _) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
        let row = rows.get(index)?;
        if !row.expandable {
            return None;
        }
        match row.target {
            SideTarget::Page(page) => Some(page),
            _ => None,
        }
    }

    fn sidebar_row_expanded(&self, index: usize) -> bool {
        self.document
            .as_ref()
            .and_then(|doc| {
                let (rows, _) = sidebar_rows(&doc.site, &self.filter, &self.expanded_pages);
                rows.get(index).map(|row| row.expanded)
            })
            .unwrap_or(false)
    }

    fn move_sidebar(&mut self, delta: i32) {
        let len = self
            .document
            .as_ref()
            .map(|doc| {
                sidebar_rows(&doc.site, &self.filter, &self.expanded_pages)
                    .0
                    .len()
            })
            .unwrap_or(0);
        if len == 0 {
            return;
        }
        let next = (self.sidebar_index as i32 + delta).clamp(0, len as i32 - 1) as usize;
        if next != self.sidebar_index {
            self.select_sidebar(next);
        }
    }

    pub fn select_outline(&mut self, index: usize) {
        self.enum_open = None;
        self.leave_draft();
        self.zone = Zone::Outline;
        self.outline_index = index;
        self.activate_outline();
        self.remember_selection();
        self.sync_follow();
    }

    pub fn select_tab(&mut self, tab: InspTab) {
        self.tab = Some(tab);
        self.enum_open = None;
    }

    pub fn toggle_sidebar(&mut self, width: f32) {
        self.play("panel-collapse");
        if width <= 720.0 {
            self.pin_sidebar = !self.pin_sidebar;
        } else {
            self.sidebar_open = !self.sidebar_open;
            self.pin_sidebar = false;
        }
    }

    pub fn toggle_inspector(&mut self, width: f32) {
        self.play("panel-collapse");
        if width < 1000.0 {
            self.pin_inspector = !self.pin_inspector;
        } else {
            self.inspector_open = !self.inspector_open;
            self.pin_inspector = false;
        }
    }

    pub fn toggle_switcher(&mut self) {
        self.switcher = !self.switcher;
        self.switcher_index = 0;
    }

    fn remember_selection(&self) {
        if let Some(doc) = &self.document {
            new_site::remember(
                &self.session_path,
                &doc.path,
                self.page_index,
                region_name(&self.region),
            );
        }
    }

    fn zone_sidebar(&mut self) {
        self.zone = Zone::Sidebar;
    }
    fn zone_outline(&mut self) {
        self.zone = Zone::Outline;
    }

    fn welcome_items(&self) -> Vec<WelcomeRow> {
        welcome_rows(
            &session::load_from(&self.session_path),
            &self.welcome_query,
            &self.cwd,
        )
    }

    fn recents(&self) -> Vec<session::RecentSite> {
        session::load_from(&self.session_path).existing_recents()
    }

    fn draft_issue(&self, target: &Target) -> bool {
        let Some(cursor) = current_cursor(&self.region, self.page_index, target) else {
            return false;
        };
        self.edit
            .draft(&format!("{cursor:?}"))
            .is_some_and(|draft| !draft.invalid.is_empty())
    }

    fn outline_with_draft_issues(&self) -> Option<Vec<crate::present::OutlineRow>> {
        if self.document.is_none() {
            return None;
        }
        let mut rows = self.outline();
        for row in &mut rows {
            if self.draft_issue(&row.target) {
                row.issues += 1;
            }
        }
        Some(rows)
    }

    fn editing_field(&self) -> Option<(String, usize)> {
        if self.zone != Zone::Inspector {
            return None;
        }
        let id = self.edit.focused_id()?.to_string();
        Some((id, self.edit.caret()))
    }

    fn inspector_view(&self) -> InspectorView {
        let Some(doc) = &self.document else {
            return InspectorView {
                breadcrumb: String::new(),
                title: "Nothing selected".to_string(),
                kind: String::new(),
                tabs: Vec::new(),
                fields: Vec::new(),
                empty: true,
                back: None,
            };
        };
        let crumb =
            crate::present::breadcrumb(&doc.site, &self.region, self.page_index, &self.target);
        if self.zone == Zone::Inspector {
            if let Some(draft) = self.edit.active() {
                return inspector_draft(&draft.state, crumb, self.tab, self.edit.back_label());
            }
        }
        inspector(
            &doc.site,
            &self.region,
            self.page_index,
            &self.target,
            self.tab,
        )
    }

    fn page_name(&self) -> String {
        self.document
            .as_ref()
            .and_then(|doc| doc.site.pages.get(self.page_index))
            .map(|page| {
                let title = page.head.title.trim();
                if title.is_empty() {
                    page.slug.clone()
                } else {
                    title.to_string()
                }
            })
            .unwrap_or_else(|| "page".to_string())
    }

    #[cfg(test)]
    fn push_issue_lines(&self, lines: &mut Vec<String>) {
        let health = self.health_items();
        let health_issues = health.iter().filter(|item| !item.ok).count();
        lines.push(format!("Validation {}", self.validation.len()));
        lines.push(format!(
            "Page health · {} {health_issues}",
            self.page_name()
        ));
        if self.issues_health {
            for (index, item) in health.iter().enumerate() {
                let mark = if item.ok { "OK" } else { "!!" };
                lines.push(format!("{mark}  {}", item.message));
                if index == self.issues_index {
                    lines.push("selected".to_string());
                }
            }
        } else if self.validation.is_empty() {
            lines.push("No validation errors.".to_string());
        } else {
            for (index, issue) in self.validation.iter().enumerate() {
                lines.push(format!("{}. {}", index + 1, issue.message));
                if go_to_field_visible(
                    issue.target.is_some(),
                    index == self.issues_index,
                    self.issues_hover == Some(index),
                ) {
                    lines.push("Go to field".to_string());
                }
            }
        }
        lines.push(
            if self.issues_health {
                "F4 re-check"
            } else {
                "F3 re-validate"
            }
            .to_string(),
        );
    }

    fn issue_count(&self) -> usize {
        let Some(doc) = &self.document else { return 0 };
        validate_site_with_root(&doc.site, doc.path.parent()).len()
    }

    fn title_name(&self) -> String {
        match self.screen {
            Screen::Welcome => "No site".to_string(),
            Screen::Loading => self.loading_label.clone(),
            Screen::Error => self
                .load_error
                .as_ref()
                .map(|err| err.folder.clone())
                .unwrap_or_else(|| "No site".to_string()),
            Screen::Editor => self
                .document
                .as_ref()
                .map(|doc| doc.site.name.clone())
                .unwrap_or_else(|| "No site".to_string()),
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        overlays::push_notice(&mut self.toasts, Notice::Text(text.into()));
    }

    fn note_theme_warning(&mut self) {
        match &self.theme.warning {
            Some(warning) if self.theme_warning_shown.as_deref() != Some(warning.as_str()) => {
                let warning = warning.clone();
                self.theme_warning_shown = Some(warning.clone());
                self.toast(warning);
            }
            None => self.theme_warning_shown = None,
            _ => {}
        }
    }

    #[cfg(test)]
    pub fn testing_attach_preview(&mut self, output: PathBuf) {
        let server = StaticServer::start(output).expect("preview server");
        server.set_frame(self.preview_width.px());
        self.preview_server = Some(server);
        self.preview_window_open = true;
        self.preview_rendered_edits = self.document.as_ref().map(|doc| doc.edits).unwrap_or(0);
        if let Some(doc) = self.document.as_mut()
            && doc
                .site
                .export_dir
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
        {
            doc.site.export_dir = Some("web".to_string());
            doc.mark_dirty_quiet();
        }
    }

    #[cfg(test)]
    pub fn testing_mark_edit(&mut self) {
        if let Some(doc) = self.document.as_mut() {
            doc.mark_dirty();
        }
    }

    #[cfg(test)]
    pub fn testing_receive_pick(&mut self, path: &str, id: &str) -> bool {
        self.preview_server
            .as_ref()
            .is_some_and(|server| server.note_pick(path, id))
    }

    #[cfg(test)]
    pub fn testing_expire_toasts(&mut self) {
        let born = Instant::now() - overlays::TOAST_TTL - std::time::Duration::from_secs(1);
        for toast in &mut self.toasts {
            toast.born = born;
        }
        overlays::prune_expired(&mut self.toasts, Instant::now());
    }

    #[cfg(test)]
    pub fn testing_offer_shrink(&mut self, edge: u32) {
        self.shrink = Some(ShrinkOffer {
            source: PathBuf::from("missing-wide.png"),
            field_id: "parent_image_url".to_string(),
            long_edge: edge,
        });
    }

    #[cfg(test)]
    fn push_notice_lines(&self, lines: &mut Vec<String>) {
        for toast in &self.toasts {
            match &toast.notice {
                Notice::Text(text) => lines.push(text.clone()),
                Notice::ExportRun(card) => {
                    lines.push(card.title.to_string());
                    lines.push(card.sentence.clone());
                    lines.push(card.bar.to_string());
                    lines.push(format!("export-card:{}", card.width_px as i32));
                }
            }
        }
    }

    fn upsert_export_run(&mut self, pages: usize, display: &str) {
        let card = publish::export_run_card(pages, display, self.settings.reduced_motion);
        self.export_progress = card.sentence.clone();
        let notice = Notice::ExportRun(card);
        if let Some(slot) = self
            .toasts
            .iter_mut()
            .find(|toast| matches!(toast.notice, Notice::ExportRun(_)))
        {
            slot.notice = notice;
            return;
        }
        overlays::push_notice(&mut self.toasts, notice);
    }

    fn replace_export_run(&mut self, text: impl Into<String>) {
        let text = text.into();
        if let Some(slot) = self
            .toasts
            .iter_mut()
            .find(|toast| matches!(toast.notice, Notice::ExportRun(_)))
        {
            slot.notice = Notice::Text(text);
            slot.born = Instant::now();
        } else {
            self.toast(text);
        }
    }

    fn clear_export_run(&mut self) {
        self.toasts
            .retain(|toast| !matches!(toast.notice, Notice::ExportRun(_)));
    }

    fn take_notice(&mut self) {
        let notice = self.document.as_mut().and_then(|doc| doc.notice.take());
        if let Some(notice) = notice {
            if !notice.starts_with("Autosave failed") && notice != "Saved" {
                self.toast(notice);
            }
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let before = self.draft_text();
        if is_clipboard_paste(event) {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.paste_text(&text);
            }
        } else if self.take_clipboard_chord(event, cx) {
        } else if let Some(text) = pasted_block(event) {
            self.paste_text(text);
        } else if !self.try_type_key(event) {
            self.handle_key(&chord(event));
        }
        self.settle_companion(cx);
        if self.awaiting_choose {
            self.portal_choose(cx);
        }
        if self.awaiting_save_as {
            self.portal_save_as(cx);
        }
        if self.awaiting_image.is_some() {
            self.portal_image(cx);
        }
        if self.draft_text() != before {
            self.mark_open_draft_dirty();
        }
    }

    #[cfg(test)]
    pub fn testing_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        self.on_key_down(event, cx);
    }

    fn draft_text(&self) -> String {
        self.edit
            .active()
            .and_then(|draft| {
                draft
                    .state
                    .focused()
                    .map(|field| draft.state.get(field.id).to_string())
            })
            .unwrap_or_default()
    }

    fn mark_open_draft_dirty(&mut self) {
        if let Some(doc) = self.document.as_mut() {
            doc.mark_dirty();
        }
    }

    /// Open the issues list when the saved site, not the open draft, fails validation.
    fn show_saved_site_issues(&mut self) -> bool {
        let Some(root) = self.site_root_of() else {
            return false;
        };
        let Some(doc) = self.document.as_ref() else {
            return false;
        };
        let issues = validate_site_with_root(&doc.site, Some(&root));
        if issues.is_empty() {
            return false;
        }
        self.validation = issues;
        self.issues_open = true;
        self.issues_health = false;
        self.issues_index = 0;
        self.issues_keys = true;
        true
    }

    /// Write the open draft onto the site without closing the field.
    /// `announce` toasts when the draft cannot be saved.
    fn project_draft_for_write(&mut self, announce: bool) -> bool {
        let Some(doc) = self.document.as_mut() else {
            return true;
        };
        let before = serde_json::to_vec(&doc.site).unwrap_or_default();
        match self.edit.project_active(&mut doc.site) {
            Commit::Applied | Commit::ItemSaved => {
                let after = serde_json::to_vec(&doc.site).unwrap_or_default();
                if before != after {
                    doc.mark_dirty();
                }
                self.quit_block = None;
                true
            }
            Commit::Blocked(message) | Commit::Failed(message) => {
                self.quit_block = Some(message.clone());
                if announce {
                    self.toast(message);
                }
                false
            }
        }
    }

    fn pump_pending_save(&mut self) {
        if self.save_rx.is_some() {
            return;
        }
        let failed = self
            .document
            .as_ref()
            .is_some_and(|doc| doc.save_error.is_some());
        if failed {
            self.pending_save = None;
            if self.quit_after_save {
                self.quit_after_save = false;
                self.play("sheet-open");
                self.quit_dialog = true;
            }
            return;
        }
        let dirty = self.document.as_ref().is_some_and(|doc| doc.dirty);
        if let Some(kind) = self.pending_save.take() {
            if dirty {
                self.enqueue_save(kind);
                return;
            }
        }
        if self.quit_after_save && dirty {
            self.enqueue_save(SaveKind::Autosave);
            return;
        }
        if self.quit_after_save {
            self.quit_after_save = false;
            self.quit_now();
        }
    }

    #[cfg(test)]
    pub fn focused_text(&self) -> String {
        self.draft_text()
    }

    #[cfg(test)]
    pub fn caret_index(&self) -> usize {
        self.edit.caret()
    }

    fn take_clipboard_chord(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let mods = event.keystroke.modifiers;
        if !(mods.control || mods.platform) || mods.shift || mods.alt {
            return false;
        }
        let key = event.keystroke.key.to_ascii_lowercase();
        let cut = key == "x";
        if key != "c" && !cut {
            return false;
        }
        if self.screen != Screen::Editor
            || self.chrome_takes_keys()
            || self.zone != Zone::Inspector
            || !self.focused_text_field()
        {
            return false;
        }
        if cut {
            if let Some(text) = self.edit.cut_selection() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        } else if let Some(text) = self.edit.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        true
    }

    fn prepare_text_field(&mut self, id: &str) {
        self.keyboard_focus = true;
        self.zone = Zone::Inspector;
        self.open_current_draft();
        let _ = self.focus_field_id(id);
        self.show_field_tab(id);
        self.enum_open = None;
        self.page_open = None;
    }

    fn begin_caret_drag(&mut self, id: &str, index: usize, shift: bool, clicks: usize) {
        self.prepare_text_field(id);
        if clicks >= 2 {
            let _ = self.edit.select_word_at(index);
            self.caret_drag = None;
            self.caret_suppress_click = true;
            return;
        }
        if shift {
            let _ = self.edit.extend_selection_to(index);
        } else {
            let _ = self.edit.place_caret(index);
            let _ = self.edit.arm_selection();
        }
        self.caret_drag = Some(CaretDrag {
            field: id.to_string(),
            moved: false,
        });
    }

    fn drag_caret_over(&mut self, id: &str, index: usize) -> bool {
        let Some(drag) = &self.caret_drag else {
            return false;
        };
        if drag.field != id || self.edit.caret() == index {
            return false;
        }
        if let Some(drag) = &mut self.caret_drag {
            drag.moved = true;
        }
        let _ = self.edit.extend_selection_to(index);
        true
    }

    fn finish_caret_drag(&mut self) {
        if self.caret_drag.as_ref().is_some_and(|drag| drag.moved) {
            self.caret_suppress_click = true;
        }
        self.caret_drag = None;
    }

    fn click_caret(&mut self, id: &str, index: usize, shift: bool) {
        if self.caret_suppress_click {
            self.caret_suppress_click = false;
            return;
        }
        self.prepare_text_field(id);
        if shift {
            let _ = self.edit.extend_selection_to(index);
        } else {
            let _ = self.edit.place_caret(index);
        }
    }

    fn toggle_page_menu(&mut self, id: &str) {
        self.keyboard_focus = true;
        self.zone = Zone::Inspector;
        self.open_current_draft();
        let _ = self.focus_field_id(id);
        self.show_field_tab(id);
        self.enum_open = None;
        if self.page_open.as_deref() == Some(id) {
            self.page_open = None;
        } else {
            self.page_open = Some(id.to_string());
        }
    }

    fn choose_page(&mut self, id: &str, slug: &str) {
        self.prepare_text_field(id);
        let before = self
            .edit
            .active()
            .map(|draft| draft.state.get(id).to_string());
        if self.edit.set_field(id, slug) && before.as_deref() != Some(slug) {
            self.mark_open_draft_dirty();
        }
    }

    fn reset_field(&mut self, id: &str, default: &str) {
        self.prepare_text_field(id);
        let before = self
            .edit
            .active()
            .map(|draft| draft.state.get(id).to_string());
        if self.edit.set_field(id, default) && before.as_deref() != Some(default) {
            self.mark_open_draft_dirty();
        }
    }

    fn open_expanded_markdown(&mut self, id: &str) {
        self.prepare_text_field(id);
        if !self.edit.active().is_some_and(|draft| draft.expanded) {
            let _ = self.edit.toggle_expanded();
        }
    }

    fn browse_image_field(&mut self, id: &str) {
        self.prepare_text_field(id);
        self.browse_focused_image();
    }

    fn drop_on_image(&mut self, id: &str, path: PathBuf) {
        self.prepare_text_field(id);
        self.awaiting_image = Some(id.to_string());
        self.image_drop = None;
        self.import_dropped(path, None);
    }

    fn note_image_drag(&mut self, id: &str, hovered: bool, dragging: bool) -> bool {
        let next = if hovered && dragging {
            Some(id.to_string())
        } else if self.image_drop.as_deref() == Some(id) {
            None
        } else {
            return false;
        };
        if self.image_drop == next {
            return false;
        }
        self.image_drop = next;
        true
    }

    fn collection_change(&mut self, id: &str, down: Option<bool>, remove: bool, add: bool) {
        self.keyboard_focus = true;
        self.zone = Zone::Inspector;
        self.open_current_draft();
        if !self.focus_field_id(id) {
            return;
        }
        self.show_field_tab(id);
        let change = if add {
            self.edit.add_item()
        } else if remove {
            self.edit.remove_item()
        } else if let Some(down) = down {
            self.edit.move_item(down)
        } else {
            SubChange::Ignored
        };
        if matches!(
            change,
            SubChange::Added
                | SubChange::Removed
                | SubChange::MovedDown
                | SubChange::MovedUp
                | SubChange::Pasted
        ) {
            self.mark_open_draft_dirty();
        }
        self.toast_sub(change);
    }

    fn back_from_item(&mut self) {
        match self.edit.save_item() {
            Commit::ItemSaved => {
                self.mark_open_draft_dirty();
                self.toast("Item saved — editing parent.");
            }
            Commit::Blocked(message) | Commit::Failed(message) => self.toast(message),
            Commit::Applied => {}
        }
    }

    /// Insert clipboard or a multi-character key payload at the focused field.
    /// One call. The editor stores one undo step for the whole string.
    fn paste_text(&mut self, raw: &str) {
        if self.paste_blocked() {
            return;
        }
        if self.appearance.is_some() {
            self.paste_appearance(raw);
            return;
        }
        if self.palette.is_some() {
            self.paste_line(raw, |shell, text| {
                if let Some(palette) = &mut shell.palette {
                    palette.query.push_str(text);
                    palette.selected = 0;
                }
            });
            return;
        }
        if self.find.is_some() {
            self.paste_line(raw, |shell, text| {
                if let Some(find) = &mut shell.find {
                    find.query.push_str(text);
                    find.selected = 0;
                }
            });
            return;
        }
        if self.new_site.open {
            self.paste_line(raw, |shell, text| shell.type_new_site(text));
            return;
        }
        if self.path_sheet.is_some() {
            self.paste_line(raw, |shell, text| {
                if let Some(sheet) = shell.path_sheet.as_mut() {
                    sheet.path.push_str(text);
                    sheet.error = None;
                }
            });
            return;
        }
        if self.rename.is_some() {
            self.paste_line(raw, |shell, text| {
                if let Some(title) = shell.rename.as_mut() {
                    title.push_str(text);
                }
            });
            return;
        }
        if self.insert_open {
            self.paste_line(raw, |shell, text| {
                shell.insert_query.push_str(text);
                shell.insert_index = 0;
            });
            return;
        }
        if self.zone == Zone::Inspector {
            let _ = self.edit.paste_text(raw);
            return;
        }
        self.paste_line(raw, |shell, text| match shell.screen {
            Screen::Welcome => {
                shell.welcome_query.push_str(text);
                shell.welcome_index = 0;
            }
            Screen::Editor => {
                shell.filter.push_str(text);
                shell.sidebar_index = 0;
            }
            _ => {}
        });
    }

    fn paste_blocked(&self) -> bool {
        self.quit_dialog
            || self.restore_open
            || self.export_failure.is_some()
            || self.export_done.is_some()
            || self.history_open
            || self.switcher
            || self.template_open
            || self.issues_keys
            || self.shrink.is_some()
    }

    fn paste_appearance(&mut self, raw: &str) {
        if self.settings_query_on {
            self.paste_line(raw, |shell, text| {
                shell.settings_query.push_str(text);
                shell.settings_row = 0;
            });
            return;
        }
        if self.editing_hex() {
            if let Some(editor) = self
                .appearance
                .as_mut()
                .and_then(|appearance| appearance.editor.as_mut())
            {
                editor.paste_hex(raw);
            }
        }
    }

    fn paste_line(&mut self, raw: &str, apply: impl FnOnce(&mut Self, &str)) {
        let text = dd_siteforge_core::paste::sanitize_paste(raw, false);
        if text.is_empty() {
            return;
        }
        apply(self, &text);
    }

    fn settle_companion(&mut self, cx: &mut Context<Self>) {
        if self.open_companion {
            self.open_companion = false;
            self.open_preview_window(cx);
        }
    }

    /// Opens the companion after this Shell update returns.
    ///
    /// `open_window` draws the new window before it returns, and that first
    /// draw reads this Shell. Doing it here, while the key or click handler
    /// still holds the update lease, panics.
    fn open_preview_window(&mut self, cx: &mut Context<Self>) {
        if !self.quit_runtime {
            self.preview_window_open = true;
            return;
        }
        let shell = cx.entity();
        cx.defer(move |cx| {
            let opened = crate::preview_window::open(shell.clone(), cx);
            let _ = shell.update(cx, |shell, cx| {
                if opened {
                    shell.preview_window_open = true;
                } else {
                    shell.preview_window_open = false;
                    shell.browser_fallback = true;
                    shell.toast("Couldn't open the preview window");
                }
                cx.notify();
            });
        });
    }

    #[cfg(test)]
    pub fn testing_open_companion(&mut self, cx: &mut Context<Self>) {
        self.open_companion = true;
        self.settle_companion(cx);
    }

    fn portal_choose(&mut self, cx: &mut Context<Self>) {
        self.awaiting_choose = false;
        if !self.quit_runtime {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: true,
            multiple: false,
            prompt: Some("Open site.json".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.choose_file(path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn portal_save_as(&mut self, cx: &mut Context<Self>) {
        self.awaiting_save_as = false;
        if !self.quit_runtime {
            return;
        }
        let directory = self
            .document
            .as_ref()
            .and_then(|doc| doc.path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.cwd.clone());
        let receiver = cx.prompt_for_new_path(&directory, Some("site.json"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            this.update(cx, |shell, cx| {
                let _ = shell.save_copy_to(path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn edit_key(&mut self, key: &str) -> bool {
        if self.shrink.is_some() {
            match shrink_choice(key) {
                Some(ShrinkChoice::Cancel) => self.cancel_shrink(),
                Some(ShrinkChoice::AsIs) => self.finish_shrink(false),
                Some(ShrinkChoice::Shrink) => self.finish_shrink(true),
                None => {}
            }
            return true;
        }
        if self.rename.is_some() {
            match key {
                "escape" => self.cancel_rename(),
                "enter" => self.commit_rename(),
                "backspace" => {
                    if let Some(text) = self.rename.as_mut() {
                        text.pop();
                    }
                }
                other => {
                    if let Some(ch) = typed_char(other) {
                        if let Some(text) = self.rename.as_mut() {
                            text.push(ch);
                        }
                    }
                }
            }
            return true;
        }
        if self.insert_open {
            self.insert_key(key);
            return true;
        }
        if self.media_field.is_some() {
            self.media_key(key);
            return true;
        }
        if self.sections_open {
            self.sections_key(key);
            return true;
        }
        match key {
            "ctrl-z" => {
                self.undo_edit();
                true
            }
            "ctrl-shift-z" => {
                self.redo_edit();
                true
            }
            keys::REDO_KEY => {
                self.redo_edit();
                true
            }
            "ctrl-s" => {
                self.checkpoint();
                true
            }
            "ctrl-e" if self.edit.focused_is_textarea() => {
                let _ = self.edit.toggle_expanded();
                true
            }
            "ctrl-i" | "/" if self.zone != Zone::Inspector => {
                self.open_insert();
                true
            }
            "r" if self.settings.vim_keys && self.zone != Zone::Inspector => {
                self.begin_rename();
                true
            }
            "d" if self.settings.vim_keys && self.zone == Zone::Sidebar => {
                self.ask_delete_page();
                true
            }
            "delete" if self.zone == Zone::Sidebar => {
                self.ask_delete_page();
                true
            }
            "delete" if self.zone == Zone::Outline => {
                self.delete_selection();
                true
            }
            "backspace" if self.zone == Zone::Outline => {
                self.delete_selection();
                true
            }
            "enter" if self.zone == Zone::Outline => {
                self.enter_inspector();
                true
            }
            "escape" if self.page_open.is_some() => {
                self.page_open = None;
                true
            }
            "escape" if self.enum_open.is_some() => {
                self.enum_open = None;
                true
            }
            "escape" if self.zone == Zone::Inspector => {
                self.escape_inspector();
                true
            }
            "ctrl-1" => {
                self.zone = Zone::Sidebar;
                true
            }
            "ctrl-2" => {
                self.zone = Zone::Outline;
                true
            }
            _ if self.zone == Zone::Inspector => self.inspector_key(key),
            _ => false,
        }
    }

    fn inspector_key(&mut self, key: &str) -> bool {
        use dd_siteforge_core::editform::FieldKind;
        match key {
            "ctrl-a" if self.focused_is_collection() => {
                let change = self.edit.add_item();
                self.finish_collection(change);
                true
            }
            "ctrl-d" if self.focused_is_collection() => {
                let change = self.edit.remove_item();
                self.finish_collection(change);
                true
            }
            "ctrl-j" if self.focused_is_collection() => {
                let change = self.edit.move_item(true);
                self.finish_collection(change);
                true
            }
            "ctrl-k" if self.focused_is_collection() => {
                let change = self.edit.move_item(false);
                self.finish_collection(change);
                true
            }
            "y" if self.focused_is_collection() => {
                self.yank_collection();
                true
            }
            "p" if self.focused_is_collection() => {
                self.paste_collection();
                true
            }
            "down" if self.enum_open.is_some() => {
                self.edit.cycle_enum(true);
                true
            }
            "up" if self.enum_open.is_some() => {
                self.edit.cycle_enum(false);
                true
            }
            "j" if self.enum_open.is_some()
                && self.settings.vim_keys
                && !self.focused_text_field() =>
            {
                self.edit.cycle_enum(true);
                true
            }
            "k" if self.enum_open.is_some()
                && self.settings.vim_keys
                && !self.focused_text_field() =>
            {
                self.edit.cycle_enum(false);
                true
            }
            "down" | "j" if self.focused_is_collection() => {
                self.step_collection(true);
                true
            }
            "up" | "k" if self.focused_is_collection() => {
                self.step_collection(false);
                true
            }
            "tab" | "down" => {
                self.enum_open = None;
                self.page_open = None;
                self.edit.focus_next();
                true
            }
            "shift-tab" | "up" => {
                self.enum_open = None;
                self.page_open = None;
                self.edit.focus_prev();
                true
            }
            "j" if self.settings.vim_keys && !self.focused_text_field() => {
                self.edit.focus_next();
                true
            }
            "k" if self.settings.vim_keys && !self.focused_text_field() => {
                self.edit.focus_prev();
                true
            }
            "shift-left" if self.focused_text_field() => {
                let _ = self
                    .edit
                    .extend_selection_to(self.edit.caret().saturating_sub(1));
                true
            }
            "shift-right" if self.focused_text_field() => {
                let _ = self
                    .edit
                    .extend_selection_to(self.edit.caret().saturating_add(1));
                true
            }
            "ctrl-shift-left" if self.focused_text_field() => {
                let _ = self.edit.move_word(false, true);
                true
            }
            "ctrl-shift-right" if self.focused_text_field() => {
                let _ = self.edit.move_word(true, true);
                true
            }
            "ctrl-left" if self.focused_text_field() => {
                let _ = self.edit.move_word(false, false);
                true
            }
            "ctrl-right" if self.focused_text_field() => {
                let _ = self.edit.move_word(true, false);
                true
            }
            "ctrl-a" if self.focused_text_field() => {
                let _ = self.edit.select_all();
                true
            }
            "ctrl-backspace" if self.focused_text_field() => {
                let _ = self.edit.delete_word_backward();
                true
            }
            "shift-home" if self.focused_text_field() => {
                let _ = self.edit.extend_selection_to(0);
                true
            }
            "shift-end" if self.focused_text_field() => {
                let _ = self.edit.extend_selection_to(usize::MAX);
                true
            }
            "left" => {
                if self.focused_text_field() {
                    let _ = self.edit.nudge_caret(-1);
                } else {
                    self.edit.cycle_enum(false);
                    self.reveal_enum_menu();
                }
                true
            }
            "right" => {
                if self.focused_text_field() {
                    let _ = self.edit.nudge_caret(1);
                } else {
                    self.edit.cycle_enum(true);
                    self.reveal_enum_menu();
                }
                true
            }
            "home" if self.focused_text_field() => {
                let _ = self.edit.move_caret(isize::MIN);
                true
            }
            "end" if self.focused_text_field() => {
                let _ = self.edit.move_caret(isize::MAX);
                true
            }
            "enter" => {
                if self.enum_open.take().is_some() {
                    return true;
                }
                let kind = self
                    .edit
                    .active()
                    .and_then(|draft| draft.state.focused())
                    .map(|field| std::mem::discriminant(&field.kind));
                let subform = self.edit.active().and_then(|draft| {
                    draft
                        .state
                        .focused()
                        .map(|field| matches!(field.kind, FieldKind::SubForm { .. }))
                });
                let textarea = self.edit.active().and_then(|draft| {
                    draft
                        .state
                        .focused()
                        .map(|field| matches!(field.kind, FieldKind::Textarea { .. }))
                });
                let _ = kind;
                if subform == Some(true) {
                    if self.edit.drill().is_ok() {
                        self.toast("Editing item. Ctrl+S returns to parent.");
                    }
                } else if textarea == Some(true) {
                    let _ = self.edit.type_char('\n');
                } else {
                    self.edit.focus_next();
                }
                true
            }
            "backspace" => {
                let _ = self.edit.backspace_field();
                true
            }
            "delete" => {
                if self.focused_text_field() {
                    let _ = self.edit.delete_forward();
                }
                true
            }
            "ctrl-o" => {
                self.browse_focused_image();
                true
            }
            other => {
                if let Some(ch) = typed_char(other) {
                    if self.focused_text_field() {
                        let _ = self.edit.type_char(ch);
                        return true;
                    }
                    // A focused list or an open menu keeps letters here.
                    if self.focused_is_collection()
                        || self.enum_open.is_some()
                        || self.page_open.is_some()
                    {
                        let _ = ch;
                        return true;
                    }
                    return false;
                }
                self.enum_open.is_some() || self.page_open.is_some()
            }
        }
    }

    /// Platform text input. `chord` drops Shift and turns Space into `"space"`,
    /// so a focused field reads `key_char` before that mapping.
    fn try_type_key(&mut self, event: &KeyDownEvent) -> bool {
        if self.screen != Screen::Editor
            || self.chrome_takes_keys()
            || self.zone != Zone::Inspector
            || !self.focused_text_field()
        {
            return false;
        }
        let mods = event.keystroke.modifiers;
        if mods.control || mods.platform || mods.alt || mods.function {
            return false;
        }
        let Some(text) = event.keystroke.key_char.as_deref() else {
            return false;
        };
        let mut chars = text.chars();
        let Some(ch) = chars.next() else {
            return false;
        };
        if chars.next().is_some() || ch.is_control() {
            return false;
        }
        self.keyboard_focus = true;
        let _ = self.edit.type_char(ch);
        true
    }

    /// Click a right-panel field. The first click focuses it. A toggle flips
    /// on that click. An enum opens its dropdown. A later click on an image
    /// field browses.
    pub fn focus_inspector_field(&mut self, id: &str) {
        self.keyboard_focus = true;
        let same = self.zone == Zone::Inspector && self.edit.focused_id() == Some(id);
        self.zone = Zone::Inspector;
        self.open_current_draft();
        if !self.focus_field_id(id) {
            return;
        }
        self.show_field_tab(id);
        if self.focused_is_toggle() {
            self.enum_open = None;
            let before = self.draft_text();
            self.edit.cycle_enum(true);
            if self.draft_text() != before {
                self.mark_open_draft_dirty();
            }
        } else if self.focused_is_enum() {
            self.enum_open = Some(id.to_string());
        } else {
            self.enum_open = None;
            if same && self.focused_import_field().is_some() {
                self.browse_focused_image();
            }
        }
    }

    /// Open or close the dropdown for an enum field.
    pub fn toggle_enum_menu(&mut self, id: &str) {
        let open = self.enum_open.as_deref() == Some(id);
        self.focus_inspector_field(id);
        if open {
            self.enum_open = None;
        }
    }

    /// Pick one enum option and close the dropdown.
    pub fn choose_enum_option(&mut self, id: &str, value: &str) {
        self.focus_inspector_field(id);
        if !self.focused_is_enum() {
            return;
        }
        let before = self.draft_text();
        let _ = self.edit.set_field(id, value);
        if self.draft_text() != before {
            self.mark_open_draft_dirty();
        }
        self.enum_open = None;
    }

    pub fn apply_markdown_button(&mut self, field_id: &str, insert: MarkdownInsert) {
        self.keyboard_focus = true;
        self.zone = Zone::Inspector;
        self.open_current_draft();
        let _ = self.focus_field_id(field_id);
        self.show_field_tab(field_id);
        let before = self.draft_text();
        let _ = self.edit.insert_markdown(insert);
        if self.draft_text() != before {
            self.mark_open_draft_dirty();
        }
    }

    fn show_field_tab(&mut self, id: &str) {
        self.tab = Some(
            if id == "sal" || id == "sal_duration" || id == "sal_delay" {
                InspTab::Animation
            } else if id.starts_with("media_") || id.starts_with("parent_image") {
                InspTab::Media
            } else {
                InspTab::Content
            },
        );
    }

    fn focused_is_enum(&self) -> bool {
        use dd_siteforge_core::editform::FieldKind;
        self.edit.active().is_some_and(|draft| {
            draft
                .state
                .focused()
                .is_some_and(|field| matches!(field.kind, FieldKind::Enum { .. }))
        })
    }

    /// Left/Right on a closed enum opens the list so the other choices are visible.
    fn reveal_enum_menu(&mut self) {
        if self.focused_is_toggle() || !self.focused_is_enum() {
            return;
        }
        let id = self.edit.focused_id().map(str::to_string);
        if let Some(id) = id {
            self.enum_open = Some(id);
        }
    }

    /// Dialogs and sheets handle their own keys. A focused field must not steal them.
    fn chrome_takes_keys(&self) -> bool {
        self.palette.is_some()
            || self.find.is_some()
            || self.appearance.is_some()
            || self.quit_dialog
            || self.restore_open
            || self.template_open
            || self.new_site.open
            || self.switcher
            || self.path_sheet.is_some()
            || self.export_failure.is_some()
            || self.export_done.is_some()
            || self.history_open
            || self.issues_keys
            || self.shrink.is_some()
            || self.rename.is_some()
            || self.page_delete.is_some()
            || self.insert_open
    }

    fn focus_field_from_click(
        &mut self,
        id: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_inspector_field(id);
        self.focus.focus(window, cx);
        if self.awaiting_image.is_some() {
            self.portal_image(cx);
        }
        cx.notify();
    }

    fn focused_is_collection(&self) -> bool {
        use dd_siteforge_core::editform::FieldKind;
        self.edit.active().is_some_and(|draft| {
            draft
                .state
                .focused()
                .is_some_and(|field| matches!(field.kind, FieldKind::SubForm { .. }))
        })
    }

    fn focused_is_toggle(&self) -> bool {
        self.edit.active().is_some_and(|draft| {
            draft
                .state
                .focused()
                .is_some_and(|field| dd_siteforge_core::controls::control_for(field).is_toggle())
        })
    }

    fn toast_sub(&mut self, change: SubChange) {
        if let Some(message) = dd_siteforge_core::editform::sub_change_message(change) {
            self.toast(message);
        }
    }

    fn finish_collection(&mut self, change: SubChange) {
        if matches!(
            change,
            SubChange::Added
                | SubChange::Removed
                | SubChange::MovedDown
                | SubChange::MovedUp
                | SubChange::Pasted
        ) {
            self.mark_open_draft_dirty();
        }
        self.toast_sub(change);
    }

    fn step_collection(&mut self, down: bool) {
        use dd_siteforge_core::editform::SubStep;
        match self.edit.step_item(down) {
            SubStep::Moved => {}
            SubStep::AtStart | SubStep::Empty if !down => self.edit.focus_prev(),
            SubStep::AtEnd | SubStep::Empty => self.edit.focus_next(),
            SubStep::AtStart => {}
        }
    }

    fn yank_collection(&mut self) {
        use dd_siteforge_core::editform::{ITEM_COPIED, NOTHING_TO_COPY};
        match self.edit.yank_item() {
            Some(item) => {
                self.item_clip = Some(item);
                self.toast(ITEM_COPIED);
            }
            None => self.toast(NOTHING_TO_COPY),
        }
    }

    fn paste_collection(&mut self) {
        use dd_siteforge_core::editform::NOTHING_TO_PASTE;
        let Some(item) = self.item_clip.clone() else {
            self.toast(NOTHING_TO_PASTE);
            return;
        };
        let change = self.edit.paste_item(&item);
        self.finish_collection(change);
    }

    fn leave_draft(&mut self) {
        if self.edit.active_key().is_none() {
            return;
        }
        if !self.gate_site_draft() {
            return;
        }
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self.edit.leave(&mut doc.site) {
            Commit::Applied => doc.mark_dirty(),
            Commit::Blocked(message) => self.toast(message),
            Commit::Failed(message) => self.toast(message),
            Commit::ItemSaved => {
                // `leave` wrote the item back onto the parent draft and stopped.
                // Write the parent now, or the edit stays off the site when the
                // selection moves to another block.
                match self.edit.commit(&mut doc.site) {
                    Commit::Applied => {
                        doc.mark_dirty();
                        self.toast("Item saved.");
                    }
                    Commit::Blocked(message) | Commit::Failed(message) => self.toast(message),
                    Commit::ItemSaved => self.toast("Item saved — editing parent."),
                }
            }
        }
    }

    fn enter_inspector(&mut self) {
        self.activate_outline();
        self.zone = Zone::Inspector;
        self.open_current_draft();
    }

    #[cfg(test)]
    pub fn focus_inspector(&mut self) {
        self.enter_inspector();
    }

    #[cfg(test)]
    pub fn set_active_field(&mut self, id: &str, value: &str) -> bool {
        self.edit.set_field(id, value)
    }

    fn open_current_draft(&mut self) {
        let Some(doc) = &self.document else {
            return;
        };
        let Some(cursor) = current_cursor(&self.region, self.page_index, &self.target) else {
            return;
        };
        let card_item = match self.target {
            Target::CardItem { item, .. } => Some(item),
            _ => None,
        };
        let key = match self.target {
            Target::Column { node, column } => {
                format!("column:{}:{node}:{column}", self.page_index)
            }
            Target::RegionColumn { section, column } => {
                format!("region-column:{section}:{column}")
            }
            _ => format!("{cursor:?}"),
        };
        if self.edit.activate(&key) {
            if let Some(item) = card_item {
                self.drill_into_card_item(item);
            }
            return;
        }
        let source = match self.target {
            Target::Column { node, .. } => Target::Section(node),
            Target::RegionColumn { section, .. } => Target::RegionSection(section),
            Target::CardItem {
                node,
                column,
                component,
                ..
            } => Target::Component {
                node,
                column,
                component,
            },
            ref other => other.clone(),
        };
        let Some(state) = form_state(&doc.site, &self.region, self.page_index, &source) else {
            return;
        };
        self.edit.open(key, cursor, state);
        if let Target::Column { column, .. } | Target::RegionColumn { column, .. } = self.target {
            self.edit.focus_field("columns");
            self.edit.select_item(column);
            let _ = self.edit.drill();
        } else if let Some(item) = card_item {
            self.drill_into_card_item(item);
        }
    }

    /// Open one card entry on the parent card draft. A different open entry is
    /// written back first so its fields are not dropped.
    fn drill_into_card_item(&mut self, item: usize) {
        if self.edit.drilled_index() == Some(item) {
            return;
        }
        if self.edit.drilled_index().is_some() {
            let _ = self.edit.save_item();
        }
        self.edit.focus_field("items");
        self.edit.select_item(item);
        let _ = self.edit.drill();
    }

    /// Click one row of an Items list. Opens that entry's fields.
    pub fn edit_collection_item(&mut self, field_id: &str, index: usize) {
        self.keyboard_focus = true;
        self.zone = Zone::Inspector;
        self.open_current_draft();
        if self.edit.drilled_index().is_some() {
            let _ = self.edit.save_item();
        }
        if !self.edit.focus_field(field_id) {
            return;
        }
        self.edit.select_item(index);
        if self.edit.drill().is_ok() {
            self.toast("Editing item. Ctrl+S returns to parent.");
        }
    }

    fn escape_inspector(&mut self) {
        let expanded = self.edit.active().is_some_and(|draft| draft.expanded);
        let drilled = self.edit.back_label().is_some();
        if !self.edit.discard() {
            self.zone = Zone::Outline;
            return;
        }
        if expanded {
            return;
        }
        if drilled {
            self.toast("Item edit cancelled.");
            return;
        }
        self.zone = Zone::Outline;
    }

    fn undo_edit(&mut self) {
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        let changed = match self.edit.undo(&mut doc.site) {
            Ok(message) => {
                doc.mark_dirty();
                self.toast(message);
                true
            }
            Err(message) => {
                self.toast(message);
                false
            }
        };
        if changed {
            self.clamp_page_selection();
            self.sync_selection_indices();
        }
    }

    fn redo_edit(&mut self) {
        self.redo_handled = true;
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        let changed = match self.edit.redo(&mut doc.site) {
            Ok(message) => {
                doc.mark_dirty();
                self.toast(message);
                true
            }
            Err(message) => {
                self.toast(message);
                false
            }
        };
        if changed {
            self.clamp_page_selection();
            self.sync_selection_indices();
        }
    }

    fn open_insert(&mut self) {
        self.insert_open = true;
        self.insert_query.clear();
        self.insert_index = 0;
    }

    fn insert_key(&mut self, key: &str) {
        let kinds = self.filtered_kinds();
        match key {
            "escape" => self.dismiss_insert(),
            "up" if self.insert_index > 0 => self.insert_index -= 1,
            "down" if self.insert_index + 1 < kinds.len() => self.insert_index += 1,
            "k" if self.settings.vim_keys && self.insert_index > 0 => self.insert_index -= 1,
            "j" if self.settings.vim_keys && self.insert_index + 1 < kinds.len() => {
                self.insert_index += 1
            }
            "g" if self.settings.vim_keys => self.insert_index = 0,
            "enter" => self.commit_insert(&kinds),
            "backspace" => {
                self.insert_query.pop();
                self.insert_index = 0;
            }
            other => {
                if let Some(ch) = typed_char(other) {
                    self.insert_query.push(ch);
                    self.insert_index = 0;
                }
            }
        }
    }

    fn insert_region(&self) -> InsertRegion {
        match self.region {
            SideTarget::Header => InsertRegion::Header,
            SideTarget::Footer => InsertRegion::Footer,
            SideTarget::Site => InsertRegion::Site,
            _ => InsertRegion::Page,
        }
    }

    #[cfg(test)]
    fn insert_kind_count(&self) -> usize {
        ComponentKind::all()
            .iter()
            .filter(|kind| kind.allowed_in(self.insert_region()))
            .count()
    }

    fn filtered_kinds(&self) -> Vec<ComponentKind> {
        let region = self.insert_region();
        let query = self.insert_query.to_ascii_lowercase();
        ComponentKind::all()
            .iter()
            .copied()
            .filter(|kind| kind.allowed_in(region))
            .filter(|kind| query.is_empty() || kind.label().contains(&query))
            .collect()
    }

    fn commit_insert(&mut self, kinds: &[ComponentKind]) {
        let Some(kind) = kinds.get(self.insert_index).copied() else {
            self.toast("No component selected.");
            self.insert_open = false;
            return;
        };
        let (page, node, column, component) = self.insert_place();
        let region = self.insert_region();
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self
            .edit
            .insert_component(&mut doc.site, page, node, column, component, kind, region)
        {
            Ok(message) => {
                doc.mark_dirty();
                if !crate::motion::plan("insert-highlight", self.settings.reduced_motion).skip {
                    self.play("insert-highlight");
                }
                self.toast(message);
                self.insert_open = false;
            }
            Err(message) => {
                self.toast(message);
                self.insert_open = false;
            }
        }
    }

    fn insert_place(&self) -> (usize, usize, usize, usize) {
        let page = self.page_index;
        match self.target {
            Target::Component {
                node,
                column,
                component,
            }
            | Target::CardItem {
                node,
                column,
                component,
                ..
            } => (page, node, column, component),
            Target::Section(node) | Target::Hero(node) => (page, node, 0, 0),
            Target::Column { node, column } => (page, node, column, 0),
            _ => (page, 0, 0, 0),
        }
    }

    fn delete_focused(&mut self) {
        if self.zone == Zone::Sidebar {
            self.ask_delete_page();
        } else {
            self.delete_selection();
        }
    }

    fn ask_delete_page(&mut self) {
        let SideTarget::Page(index) = self.region else {
            self.toast("Select a page to delete.");
            return;
        };
        let Some(doc) = &self.document else {
            return;
        };
        if doc.site.pages.len() <= 1 {
            self.toast("Cannot delete last page.");
            return;
        }
        if doc.site.pages.get(index).is_none() {
            self.toast("Page no longer exists.");
            return;
        }
        self.page_delete = Some(index);
    }

    fn page_delete_key(&mut self, key: &str) {
        match key {
            "escape" | "n" => self.cancel_page_delete(),
            "enter" | "y" => self.confirm_page_delete(),
            _ => {}
        }
    }

    pub(crate) fn cancel_page_delete(&mut self) {
        if self.page_delete.take().is_some() {
            self.toast("Cancelled.");
        }
    }

    pub(crate) fn confirm_page_delete(&mut self) {
        let Some(index) = self.page_delete.take() else {
            return;
        };
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self.edit.delete_page(&mut doc.site, index) {
            Ok(message) => {
                doc.mark_dirty();
                if self.page_index > index {
                    self.page_index -= 1;
                }
                self.region = SideTarget::Page(self.page_index);
                self.target = Target::PageHead;
                self.outline_index = 0;
                self.zone = Zone::Sidebar;
                self.rename = None;
                self.enum_open = None;
                self.tab = None;
                self.clamp_page_selection();
                self.sync_selection_indices();
                self.toast(message);
            }
            Err(message) => self.toast(message),
        }
    }

    fn clamp_page_selection(&mut self) {
        let Some(len) = self.document.as_ref().map(|doc| doc.site.pages.len()) else {
            return;
        };
        if len == 0 {
            return;
        }
        if self.page_index >= len {
            self.page_index = len - 1;
        }
        if let SideTarget::Page(page) = self.region {
            if page >= len {
                self.region = SideTarget::Page(self.page_index);
                self.target = Target::PageHead;
                self.outline_index = 0;
            }
        }
    }

    fn delete_selection(&mut self) {
        let Target::Component {
            node,
            column,
            component,
        } = self.target
        else {
            self.toast("Nothing selected to delete.");
            return;
        };
        let page = self.page_index;
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self
            .edit
            .delete_component(&mut doc.site, page, node, column, component)
        {
            Ok(message) => {
                doc.mark_dirty();
                self.toast(message);
            }
            Err(message) => self.toast(message),
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let Target::Component {
            node,
            column,
            component,
        } = self.target
        else {
            return;
        };
        let page = self.page_index;
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self
            .edit
            .move_component(&mut doc.site, page, node, column, component, delta)
        {
            Ok(dest) => {
                doc.mark_dirty();
                self.target = Target::Component {
                    node,
                    column,
                    component: dest,
                };
                self.toast("Moved component.");
            }
            Err(_) => {}
        }
    }

    fn finish_row_drag(&mut self, target: Target) {
        let Some(from) = self.drag_arm.take() else {
            return;
        };
        let (
            Target::Component {
                node,
                column,
                component,
            },
            Target::Component {
                node: to_node,
                column: to_column,
                component: to,
            },
        ) = (from, target)
        else {
            return;
        };
        if node != to_node || column != to_column || component == to {
            return;
        }
        self.target = Target::Component {
            node,
            column,
            component,
        };
        self.drag_component_to(to);
    }

    pub fn drag_component_to(&mut self, to: usize) {
        let Target::Component {
            node,
            column,
            component,
        } = self.target
        else {
            return;
        };
        let page = self.page_index;
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        if let Ok(dest) = self
            .edit
            .drag_component(&mut doc.site, page, node, column, component, to)
        {
            doc.mark_dirty();
            self.target = Target::Component {
                node,
                column,
                component: dest,
            };
        }
    }

    #[cfg(test)]
    pub fn drag_collection_to(&mut self, from: usize, to: usize) {
        if self.edit.drag_item(from, to) {
            self.toast("Moved item.");
        }
    }

    fn begin_rename(&mut self) {
        if !matches!(self.region, SideTarget::Page(_)) {
            self.toast("Select a page to rename.");
            return;
        }
        let title = self
            .document
            .as_ref()
            .and_then(|doc| doc.site.pages.get(self.page_index))
            .map(|page| page.head.title.clone())
            .unwrap_or_default();
        self.rename = Some(title);
        self.toast("Rename page. Edit and press Enter.");
    }

    fn commit_rename(&mut self) {
        let Some(title) = self.rename.clone() else {
            return;
        };
        let page = self.page_index;
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self.edit.rename_page_at(&mut doc.site, page, &title) {
            Ok(message) => {
                doc.mark_dirty();
                self.rename = None;
                self.toast(message);
            }
            Err(message) => self.toast(message),
        }
    }

    #[cfg(test)]
    pub fn rename_page_to(&mut self, title: &str) {
        self.rename = Some(title.to_string());
        self.commit_rename();
    }

    fn browse_focused_image(&mut self) {
        let Some(id) = self.focused_import_field() else {
            return;
        };
        self.awaiting_image = Some(id);
        self.toast("Browse…");
    }

    fn portal_image(&mut self, cx: &mut Context<Self>) {
        let Some(field_id) = self.awaiting_image.take() else {
            return;
        };
        if !self.quit_runtime {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Pick image".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                this.update(cx, |shell, cx| {
                    shell.toast("Image pick cancelled.");
                    cx.notify();
                })
                .ok();
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.awaiting_image = Some(field_id);
                shell.import_dropped(path, None);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Portal and drag-and-drop both land here. A large raster asks before shrinking.
    pub fn import_dropped(&mut self, path: PathBuf, downscale: Option<bool>) {
        let Some(field_id) = self
            .awaiting_image
            .take()
            .or_else(|| self.focused_import_field())
        else {
            self.toast("Pick an image field first.");
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.toast(crate::images::copy_failed(err));
                return;
            }
        };
        if downscale.is_none() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if let Some(edge) = crate::images::shrink_offer_edge(name, &bytes) {
                self.shrink = Some(ShrinkOffer {
                    source: path,
                    field_id,
                    long_edge: edge,
                });
                return;
            }
        }
        self.write_import(&path, field_id, downscale.unwrap_or(false));
    }

    fn finish_shrink(&mut self, downscale: bool) {
        let Some(offer) = self.shrink.take() else {
            return;
        };
        self.write_import(&offer.source, offer.field_id, downscale);
    }

    fn write_import(&mut self, path: &Path, field_id: String, downscale: bool) {
        let Some(doc) = &self.document else {
            return;
        };
        let dir = crate::images::images_dir(&doc.path);
        match crate::images::import_path(path, &dir, downscale) {
            Ok(imported) => {
                if self.edit.set_field(&field_id, imported.stored.clone()) {
                    self.mark_open_draft_dirty();
                    self.toast(format!("Picked: {}", imported.stored));
                }
            }
            Err(err) => self.toast(crate::images::copy_failed(err)),
        }
    }

    fn focused_import_field(&self) -> Option<String> {
        let field = self.edit.active()?.state.focused()?;
        (field.id.contains("image") || field.id.contains("poster") || field.id.contains("mp4"))
            .then(|| field.id.to_string())
    }

    #[cfg(test)]
    pub fn set_field_value(&mut self, id: &str, value: &str) -> bool {
        let before = self
            .edit
            .active()
            .map(|draft| draft.state.get(id).to_string());
        let ok = self.edit.set_field(id, value);
        let after = self
            .edit
            .active()
            .map(|draft| draft.state.get(id).to_string());
        if ok && before != after {
            self.mark_open_draft_dirty();
        }
        ok
    }

    #[cfg(test)]
    pub fn testing_site(&self) -> Option<Site> {
        self.document.as_ref().map(|doc| doc.site.clone())
    }

    pub fn focus_field_id(&mut self, id: &str) -> bool {
        self.edit.focus_field(id)
    }

    #[cfg(test)]
    pub fn focused_field_id(&self) -> Option<String> {
        self.edit
            .active()
            .and_then(|draft| draft.state.focused().map(|field| field.id.to_string()))
    }

    #[cfg(test)]
    pub fn insert_markdown(&mut self, which: MarkdownInsert) -> bool {
        self.edit.insert_markdown(which)
    }

    #[cfg(test)]
    pub fn undo_depth(&self) -> usize {
        self.edit.undo_len()
    }

    fn portal_export_folder(&mut self, cx: &mut Context<Self>) {
        if !self.quit_runtime {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Output folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                let relative = shell
                    .site_root_of()
                    .and_then(|root| {
                        path.strip_prefix(&root)
                            .ok()
                            .map(|rel| rel.display().to_string())
                    })
                    .unwrap_or_else(|| path.display().to_string());
                if let Some(sheet) = shell.path_sheet.as_mut() {
                    sheet.path = relative;
                    sheet.error = None;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn portal_folder(&mut self, cx: &mut Context<Self>) {
        if !self.quit_runtime {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Site folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.new_site_folder(&path.display().to_string());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn outline(&self) -> Vec<OutlineRow> {
        let Some(doc) = &self.document else {
            return Vec::new();
        };
        outline_rows(&doc.site, &self.region, self.page_index)
            .into_iter()
            .filter(|row| match &row.target {
                Target::Column { node, .. }
                | Target::Component { node, .. }
                | Target::CardItem { node, .. } => !self.collapsed_sections.contains(node),
                _ => true,
            })
            .map(|mut row| {
                if let Target::Section(node) = row.target {
                    row.collapsed = self.collapsed_sections.contains(&node);
                }
                row
            })
            .collect()
    }

    #[cfg(test)]
    fn phase5_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(palette) = &self.palette {
            lines.push("Command palette".to_string());
            lines.push("Type to filter | Up/Down: select | Enter: run | Esc: cancel".to_string());
            let items = commands::filter_commands(&palette.query);
            if items.is_empty() {
                lines.push("No command selected.".to_string());
            }
            let build_running = self.build_rx.is_some();
            let export_running = self.export_rx.is_some();
            for (index, cmd) in items.iter().enumerate() {
                let mark = if index == palette.selected { ">" } else { " " };
                let detail = commands::palette_detail(
                    cmd,
                    build_running,
                    &self.build_status,
                    export_running,
                    &self.export_progress,
                );
                lines.push(format!("{mark} {} · {} · {detail}", cmd.title, cmd.kbd));
                let spinning = (cmd.id == CommandId::BuildAssets && build_running)
                    || (cmd.id == CommandId::Export && export_running);
                if spinning {
                    lines.push(
                        crate::motion::running_glyph(self.settings.reduced_motion).to_string(),
                    );
                }
            }
        }
        if let Some(find) = &self.find {
            lines.push("Find in site".to_string());
            lines.push("Type to search | Up/Down: select | Enter: jump | Esc: cancel".to_string());
            let hits = self
                .document
                .as_ref()
                .map(|doc| find_site::find_hits(&doc.site, &find.query))
                .unwrap_or_default();
            if hits.is_empty() {
                lines.push("No matches.".to_string());
            }
            for (index, hit) in hits.iter().enumerate() {
                let mark = if index == find.selected { ">" } else { " " };
                lines.push(format!("{mark} {}", hit.label));
            }
        }
        if let Some(appearance) = &self.appearance {
            lines.push("settings-panel:right:70".to_string());
            lines.push("settings-nav:Themes,Window,Help".to_string());
            let page = if !self.settings_query.trim().is_empty() {
                "Results"
            } else {
                SETTINGS_NAV
                    .get(self.settings_nav as usize)
                    .copied()
                    .unwrap_or("Themes")
            };
            lines.push(format!("settings-page:{page}"));
            lines.push("Settings".to_string());
            for (index, label) in SETTINGS_NAV.iter().enumerate() {
                let mark = if self.settings_query.trim().is_empty()
                    && self.settings_nav as usize == index
                {
                    ">"
                } else {
                    " "
                };
                lines.push(format!("{mark} {label}"));
            }
            if !self.settings_query.trim().is_empty() {
                lines.push("Results".to_string());
                lines.extend(self.settings_results());
            } else if self.settings_nav == 1 {
                lines.push(format!(
                    "Density {}",
                    match self.settings.density {
                        crate::settings::Density::Comfortable => "Comfortable",
                        crate::settings::Density::Compact => "Compact",
                    }
                ));
                lines.push(format!(
                    "Vim keys {}",
                    if self.settings.vim_keys { "on" } else { "off" }
                ));
                lines.push(format!(
                    "Reduced motion {}",
                    if self.settings.reduced_motion {
                        "on"
                    } else {
                        "off"
                    }
                ));
                lines.push("Comfortable".to_string());
                lines.push("Compact".to_string());
            } else if self.settings_nav == 2 {
                lines.extend(crate::shortcuts::lines());
            } else {
                lines.push(format!("Source: {}", self.theme.label));
                let status = self
                    .theme
                    .warning
                    .clone()
                    .unwrap_or_else(|| "OK (loaded cleanly)".to_string());
                lines.push(format!("Status: {status}"));
                lines.push(format!("Save to {}", appearance.picker.save_target.label()));
                if let Some(editor) = &appearance.editor {
                    lines.push("Theme color editor".to_string());
                    lines.push(
                        if appearance.direct_editor {
                            "Revert"
                        } else {
                            "Back"
                        }
                        .to_string(),
                    );
                    for (index, field) in editor.fields.iter().enumerate() {
                        let hex = editor
                            .palette
                            .get(field.key)
                            .map(|color| color.to_hex())
                            .unwrap_or_else(|| "#000000".to_string());
                        let mark = if index == editor.selected { ">" } else { " " };
                        lines.push(format!("{mark} {} {hex}", field.key));
                    }
                    lines.push(hex_field_text(
                        &editor.hex_draft,
                        editor.hex_cursor,
                        editor.editing_hex,
                    ));
                    lines.push(format!(
                        "hex-caret:{}",
                        editor.hex_cursor.min(editor.hex_draft.chars().count())
                    ));
                    if let Some(err) = &appearance.hex_error {
                        lines.push(err.clone());
                    }
                } else {
                    lines.push("theme-list:flow".to_string());
                    for (index, row) in appearance.picker.rows.iter().enumerate() {
                        let mark = if index == appearance.picker.selected {
                            ">"
                        } else {
                            " "
                        };
                        lines.push(format!("{mark} {}", theme_row_label(row)));
                    }
                    lines.push("Edit colors…".to_string());
                }
                lines.push("Save".to_string());
            }
        }
        lines
    }

    fn key_scope(&self) -> Scope {
        if self.focused_text_field() {
            Scope::Text
        } else {
            Scope::List
        }
    }

    fn focused_text_field(&self) -> bool {
        use dd_siteforge_core::editform::FieldKind;
        self.edit.active().is_some_and(|draft| {
            draft.state.focused().is_some_and(|field| {
                matches!(
                    field.kind,
                    FieldKind::Text { .. } | FieldKind::Textarea { .. } | FieldKind::Url { .. }
                )
            })
        })
    }

    fn type_list(&mut self, ch: char) {
        match self.screen {
            Screen::Welcome => {
                self.welcome_query.push(ch);
                self.welcome_index = 0;
            }
            Screen::Editor => {
                self.filter.push(ch);
                self.sidebar_index = 0;
            }
            _ => {}
        }
    }

    fn move_edge(&mut self, first: bool) {
        if self.screen == Screen::Welcome {
            let len = self.welcome_items().len();
            self.welcome_index = if first { 0 } else { len.saturating_sub(1) };
            return;
        }
        if self.screen != Screen::Editor {
            return;
        }
        if self.zone == Zone::Sidebar {
            let len = self
                .document
                .as_ref()
                .map(|doc| {
                    sidebar_rows(&doc.site, &self.filter, &self.expanded_pages)
                        .0
                        .len()
                })
                .unwrap_or(0);
            if len == 0 {
                return;
            }
            self.select_sidebar(if first { 0 } else { len - 1 });
            return;
        }
        let len = self.outline().len();
        if len == 0 {
            return;
        }
        self.outline_index = if first { 0 } else { len - 1 };
        self.activate_outline();
    }

    fn collapse_focused(&mut self, collapse: bool) {
        if self.zone == Zone::Sidebar {
            self.set_sidebar_branch(!collapse);
        } else {
            self.set_collapsed(collapse);
        }
    }

    fn focused_section_node(&self) -> Option<usize> {
        self.outline()
            .get(self.outline_index)
            .and_then(|row| match &row.target {
                Target::Section(node)
                | Target::Column { node, .. }
                | Target::Component { node, .. }
                | Target::CardItem { node, .. } => Some(*node),
                _ => None,
            })
    }

    fn set_collapsed(&mut self, collapse: bool) {
        let Some(node) = self.focused_section_node() else {
            return;
        };
        self.set_section_collapsed(node, collapse);
    }

    pub fn toggle_section(&mut self, node: usize) {
        let collapse = !self.collapsed_sections.contains(&node);
        self.set_section_collapsed(node, collapse);
    }

    fn set_section_collapsed(&mut self, node: usize, collapse: bool) {
        if collapse {
            self.collapsed_sections.insert(node);
            if matches!(
                self.target,
                Target::Section(n)
                    | Target::Column { node: n, .. }
                    | Target::Component { node: n, .. }
                    | Target::CardItem { node: n, .. }
                    if n == node
            ) {
                self.target = Target::Section(node);
                self.sync_selection_indices();
            }
        } else {
            self.collapsed_sections.remove(&node);
        }
    }

    fn run_verb(&mut self, verb: Verb) {
        if self.screen != Screen::Editor {
            return;
        }
        match verb {
            Verb::Delete => self.delete_focused(),
            Verb::Undo => self.undo_edit(),
            Verb::Rename => self.begin_rename(),
            Verb::Copy | Verb::Paste | Verb::Repeat => {}
            Verb::ToggleExpand => {
                if self.zone == Zone::Sidebar {
                    self.toggle_sidebar_row(self.sidebar_index);
                } else {
                    self.toggle_collapsed();
                }
            }
            Verb::AddItem => {
                let change = self.edit.add_item();
                self.toast_sub(change);
            }
            Verb::RemoveItem => {
                let change = self.edit.remove_item();
                self.toast_sub(change);
            }
            Verb::MoveDown => self.move_selection(1),
            Verb::MoveUp => self.move_selection(-1),
            Verb::PrevColumn => self.cycle_column(-1),
            Verb::NextColumn => self.cycle_column(1),
            Verb::AddColumn => self.add_outline_column(),
            Verb::RemoveColumn => self.remove_outline_column(),
        }
    }

    fn toggle_collapsed(&mut self) {
        let Some(node) = self.focused_section_node() else {
            return;
        };
        self.toggle_section(node);
    }

    fn cycle_column(&mut self, delta: isize) {
        let rows = self.outline();
        let targets: Vec<_> = rows.iter().map(|row| row.target.clone()).collect();
        if targets.is_empty() {
            return;
        }
        let mut idx = self.outline_index.min(targets.len() - 1);
        for _ in 0..targets.len() {
            idx = if delta < 0 {
                (idx + targets.len() - 1) % targets.len()
            } else {
                (idx + 1) % targets.len()
            };
            if matches!(targets[idx], Target::Column { .. }) {
                self.outline_index = idx;
                self.target = targets[idx].clone();
                self.zone = Zone::Outline;
                return;
            }
        }
    }

    fn add_outline_column(&mut self) {
        let node = match self.target {
            Target::Section(node)
            | Target::Column { node, .. }
            | Target::Component { node, .. }
            | Target::CardItem { node, .. }
            | Target::Hero(node) => node,
            _ => return,
        };
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self.edit.add_column(&mut doc.site, self.page_index, node) {
            Ok(message) => {
                doc.mark_dirty();
                self.toast(message);
            }
            Err(message) => self.toast(message),
        }
    }

    fn remove_outline_column(&mut self) {
        let (node, column) = match self.target {
            Target::Column { node, column } => (node, column),
            Target::Component { node, column, .. } | Target::CardItem { node, column, .. } => {
                (node, column)
            }
            _ => return,
        };
        let Some(doc) = self.document.as_mut() else {
            return;
        };
        match self
            .edit
            .remove_column(&mut doc.site, self.page_index, node, column)
        {
            Ok(message) => {
                doc.mark_dirty();
                self.toast(message);
            }
            Err(message) => self.toast(message),
        }
    }

    fn run_command(&mut self, id: CommandId) {
        match id {
            CommandId::Export => self.begin_export(),
            CommandId::Preview => self.begin_preview(),
            CommandId::RefreshPreview => self.refresh_preview(),
            CommandId::Validate => self.open_validation(),
            CommandId::Save => self.checkpoint(),
            CommandId::Help | CommandId::Theme => self.open_appearance(),
            CommandId::Find => self.open_find(),
            CommandId::Insert => self.open_insert(),
            CommandId::AddPage => self.open_template(),
            CommandId::BuildAssets => self.begin_build(),
            CommandId::PageHealth => self.open_health(),
            CommandId::Redo => self.redo(),
            CommandId::Quit => self.request_quit(),
            CommandId::InitKit => self.begin_init_kit(),
            CommandId::InitTemplates => self.begin_init_templates(),
            CommandId::NewSite => self.open_new_site(None),
            CommandId::ToggleSidebar => self.toggle_sidebar(self.last_width),
            CommandId::ToggleInspector => self.toggle_inspector(self.last_width),
            CommandId::Palette => self.open_palette(),
            CommandId::Open => self.request_choose_file(),
            CommandId::ToggleIssues => self.toggle_issues(),
            CommandId::FocusSidebar => self.zone_sidebar(),
            CommandId::FocusOutline => self.zone_outline(),
            CommandId::Undo => self.undo_edit(),
            CommandId::DeleteRow => self.delete_focused(),
            CommandId::FocusPages
            | CommandId::FocusLayouts
            | CommandId::FocusDetails
            | CommandId::ToggleRegions
            | CommandId::ToggleDetails => {}
        }
    }

    fn open_palette(&mut self) {
        self.find = None;
        self.appearance = None;
        self.play("popover-open");
        self.palette = Some(QueryUi {
            query: String::new(),
            selected: 0,
        });
    }

    fn open_find(&mut self) {
        self.palette = None;
        self.appearance = None;
        self.play("popover-open");
        self.find = Some(QueryUi {
            query: String::new(),
            selected: 0,
        });
    }

    pub(crate) fn refocus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    pub(crate) fn dismiss_palette(&mut self) {
        if self.palette.take().is_some() {
            self.play("popover-close");
            self.toast("Command palette cancelled.");
        }
    }

    pub(crate) fn choose_palette_row(&mut self, index: usize) {
        if let Some(palette) = &mut self.palette {
            palette.selected = index;
        }
        self.run_palette_selection();
    }

    pub(crate) fn dismiss_find(&mut self) {
        if self.find.take().is_some() {
            self.play("popover-close");
            self.toast("Find cancelled.");
        }
    }

    pub(crate) fn choose_find_row(&mut self, index: usize) {
        if let Some(find) = &mut self.find {
            find.selected = index;
        }
        self.jump_selected_find();
    }

    pub(crate) fn dismiss_media(&mut self) {
        self.media_field = None;
        self.media_replace = None;
    }

    pub(crate) fn choose_media_row(&mut self, index: usize) {
        self.media_index = index;
    }

    pub(crate) fn use_selected_media(&mut self) {
        let Some(field) = self.media_field.clone() else {
            return;
        };
        let files = self.media_files();
        let Some(file) = files.get(self.media_index_clamped(files.len())) else {
            self.toast("No image selected.");
            return;
        };
        let stored = format!("assets/images/{}", file.name);
        self.prepare_text_field(&field);
        let before = self
            .edit
            .active()
            .map(|draft| draft.state.get(&field).to_string());
        if self.edit.set_field(&field, &stored) && before.as_deref() != Some(stored.as_str()) {
            self.mark_open_draft_dirty();
        }
        self.toast(format!("Using {}", file.name));
        self.dismiss_media();
    }

    pub(crate) fn replace_selected_media(&mut self) {
        let files = self.media_files();
        let Some(file) = files.get(self.media_index_clamped(files.len())) else {
            self.toast("No image selected.");
            return;
        };
        self.media_replace = Some(file.name.clone());
        self.toast("Replace…");
    }

    pub(crate) fn portal_media_replace(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.media_replace.clone() else {
            return;
        };
        if !self.quit_runtime {
            return;
        }
        self.media_replace = None;
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Replace image".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                this.update(cx, |shell, cx| {
                    shell.toast("Replace cancelled.");
                    cx.notify();
                })
                .ok();
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.media_replace = Some(name);
                shell.apply_media_replace(path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_media_replace(&mut self, source: PathBuf) {
        let Some(name) = self.media_replace.take() else {
            self.toast("Choose an image to replace.");
            return;
        };
        let Some(root) = self.site_root_of() else {
            return;
        };
        match dd_siteforge_core::media::replace_file(&root, &name, &source) {
            Ok(()) => self.toast(format!("Replaced {name}")),
            Err(message) => self.toast(message),
        }
    }

    #[cfg(test)]
    pub fn testing_finish_media_replace(&mut self, source: PathBuf) {
        self.apply_media_replace(source);
    }

    pub(crate) fn open_media_library(&mut self, id: &str) {
        self.prepare_text_field(id);
        let current = self
            .edit
            .active()
            .map(|draft| draft.state.get(id).to_string())
            .unwrap_or_default();
        let wanted = dd_siteforge_core::og_image::source_image_rel(&current).unwrap_or("");
        let files = self.media_files();
        self.media_index = files
            .iter()
            .position(|file| file.name == wanted)
            .unwrap_or(0);
        self.media_field = Some(id.to_string());
    }

    fn media_key(&mut self, key: &str) {
        let len = self.media_files().len();
        let move_up = key == "up" || (key == "k" && self.settings.vim_keys);
        let move_down = key == "down" || (key == "j" && self.settings.vim_keys);
        if key == "escape" {
            self.dismiss_media();
        } else if move_up && self.media_index > 0 {
            self.media_index -= 1;
        } else if move_down && len > 0 && self.media_index + 1 < len {
            self.media_index += 1;
        } else if key == "enter" {
            self.use_selected_media();
        }
    }

    pub(crate) fn dismiss_sections(&mut self) {
        self.sections_open = false;
    }

    pub(crate) fn choose_section_row(&mut self, index: usize) {
        self.sections_index = index;
    }

    fn open_sections(&mut self) {
        self.sections_open = true;
        self.sections_index = 0;
    }

    fn save_current_section(&mut self) {
        let Target::Section(node) = self.target else {
            return;
        };
        if !self.project_draft_for_write(true) {
            return;
        }
        let page = self.page_index;
        let saved = {
            let Some(doc) = self.document.as_mut() else {
                return;
            };
            let result = dd_siteforge_core::edits::save_section_copy(&mut doc.site, page, node);
            if result.is_ok() {
                doc.mark_dirty();
            }
            result
        };
        match saved {
            Ok(name) => self.toast(format!("Saved section {name}")),
            Err(message) => self.toast(message),
        }
    }

    pub(crate) fn insert_selected_section_copy(&mut self) {
        if !self.project_draft_for_write(true) {
            return;
        }
        let after = match self.target {
            Target::Hero(node)
            | Target::Section(node)
            | Target::Column { node, .. }
            | Target::Component { node, .. }
            | Target::CardItem { node, .. } => Some(node),
            _ => None,
        };
        let page = self.page_index;
        let picked = self.sections_index;
        let len = self
            .document
            .as_ref()
            .map(|doc| doc.site.section_library.len())
            .unwrap_or(0);
        if len == 0 {
            self.toast("No saved section.");
            return;
        }
        self.leave_draft();
        let library_index = picked.min(len - 1);
        let inserted = {
            let Some(doc) = self.document.as_mut() else {
                return;
            };
            let result = dd_siteforge_core::edits::insert_section_copy(
                &mut doc.site,
                page,
                after,
                library_index,
            );
            if result.is_ok() {
                doc.mark_dirty();
            }
            result
        };
        match inserted {
            Ok((idx, name)) => {
                self.target = Target::Section(idx);
                self.sections_open = false;
                self.sync_selection_indices();
                self.sync_follow();
                self.toast(format!("Inserted a copy of {name}"));
            }
            Err(message) => self.toast(message),
        }
    }

    fn sections_key(&mut self, key: &str) {
        let len = self
            .document
            .as_ref()
            .map(|doc| doc.site.section_library.len())
            .unwrap_or(0);
        let move_up = key == "up" || (key == "k" && self.settings.vim_keys);
        let move_down = key == "down" || (key == "j" && self.settings.vim_keys);
        if key == "escape" {
            self.dismiss_sections();
        } else if move_up && self.sections_index > 0 {
            self.sections_index -= 1;
        } else if move_down && len > 0 && self.sections_index + 1 < len {
            self.sections_index += 1;
        } else if key == "enter" {
            self.insert_selected_section_copy();
        }
    }

    fn revisions(&self) -> Vec<dd_siteforge_core::revisions::Revision> {
        self.document
            .as_ref()
            .map(|doc| dd_siteforge_core::revisions::list_revisions(&doc.path))
            .unwrap_or_default()
    }

    pub(crate) fn dismiss_history(&mut self) {
        self.history_open = false;
        self.history_confirm = false;
    }

    pub(crate) fn choose_history_row(&mut self, index: usize) {
        self.history_index = index;
        self.history_confirm = false;
    }

    fn open_history(&mut self) {
        self.history_open = true;
        self.history_index = 0;
        self.history_confirm = false;
    }

    pub(crate) fn ask_history_restore(&mut self) {
        if self.revisions().is_empty() {
            self.toast("No saved revision.");
            return;
        }
        self.history_confirm = true;
    }

    pub(crate) fn cancel_history_confirm(&mut self) {
        self.history_confirm = false;
    }

    pub(crate) fn confirm_history_restore(&mut self) {
        if !self.project_draft_for_write(true) {
            return;
        }
        let revisions = self.revisions();
        let Some(revision) = revisions.get(if revisions.is_empty() {
            0
        } else {
            self.history_index.min(revisions.len() - 1)
        }) else {
            self.toast("No saved revision.");
            return;
        };
        let id = revision.id.clone();
        let restored = {
            let Some(doc) = self.document.as_mut() else {
                return;
            };
            doc.restore_revision(&id)
        };
        match restored {
            Ok(()) => {
                self.edit = GuiEdit::new();
                self.history_open = false;
                self.history_confirm = false;
                self.zone = Zone::Outline;
                self.enum_open = None;
                self.page_index = 0;
                self.region = SideTarget::Page(0);
                self.target = Target::PageHead;
                self.outline_index = 0;
                self.tab = None;
                self.sync_selection_indices();
                self.take_notice();
            }
            Err(err) => self.toast(err.to_string()),
        }
    }

    fn history_key(&mut self, key: &str) {
        if self.history_confirm {
            match key {
                "escape" => self.cancel_history_confirm(),
                "enter" => self.confirm_history_restore(),
                _ => {}
            }
            return;
        }
        let len = self.revisions().len();
        let move_up = key == "up" || (key == "k" && self.settings.vim_keys);
        let move_down = key == "down" || (key == "j" && self.settings.vim_keys);
        if key == "escape" {
            self.dismiss_history();
        } else if move_up && self.history_index > 0 {
            self.history_index -= 1;
        } else if move_down && len > 0 && self.history_index + 1 < len {
            self.history_index += 1;
        } else if key == "enter" {
            self.ask_history_restore();
        }
    }

    fn media_index_clamped(&self, len: usize) -> usize {
        if len == 0 {
            0
        } else {
            self.media_index.min(len - 1)
        }
    }

    fn media_files(&self) -> Vec<dd_siteforge_core::media::LibraryImage> {
        let Some(doc) = &self.document else {
            return Vec::new();
        };
        dd_siteforge_core::media::list(&site_root_path(&doc.path), &doc.site)
    }

    fn media_detail_line(file: &dd_siteforge_core::media::LibraryImage) -> String {
        let size = match (file.width, file.height) {
            (Some(width), Some(height)) => format!("{width} × {height}"),
            _ => "Size unknown".to_string(),
        };
        let uses = match file.uses.len() {
            0 => "unused".to_string(),
            1 => "1 use".to_string(),
            count => format!("{count} uses"),
        };
        format!("{size} · {uses}")
    }

    pub(crate) fn dismiss_insert(&mut self) {
        if self.insert_open {
            self.insert_open = false;
            self.toast("Component picker cancelled.");
        }
    }

    pub(crate) fn choose_insert_row(&mut self, index: usize) {
        self.insert_index = index;
        let kinds = self.filtered_kinds();
        self.commit_insert(&kinds);
    }

    pub(crate) fn cancel_rename(&mut self) {
        self.rename = None;
    }

    pub(crate) fn confirm_rename(&mut self) {
        self.commit_rename();
    }

    pub(crate) fn cancel_shrink(&mut self) {
        self.shrink = None;
    }

    pub(crate) fn keep_original_image(&mut self) {
        self.finish_shrink(false);
    }

    pub(crate) fn resize_offered_image(&mut self) {
        self.finish_shrink(true);
    }

    pub(crate) fn close_expanded_markdown(&mut self) {
        if self.edit.active().is_some_and(|draft| draft.expanded) {
            let _ = self.edit.toggle_expanded();
        }
    }

    pub(crate) fn undo_delete_toast(&mut self) {
        self.undo_edit();
        self.edit.delete_toast = None;
    }

    pub(crate) fn focus_new_site_field(&mut self, field: u8) {
        self.new_site.field = u8::from(field != 0);
    }

    pub(crate) fn reveal_export(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.export_reveal.clone() else {
            return;
        };
        self.revealed = Some(path.clone());
        if !self.quit_runtime {
            return;
        }
        let _ = std::process::Command::new("xdg-open")
            .arg(&path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        cx.reveal_path(&path);
    }

    pub(crate) fn open_browser_fallback(&mut self) {
        if let Some(url) = self.browser_urls.last().cloned() {
            self.launch_browser(&url);
        }
        self.browser_fallback = false;
    }

    fn palette_key(&mut self, key: &str) {
        let vim = self.settings.vim_keys;
        let len = self
            .palette
            .as_ref()
            .map(|palette| commands::filter_commands(&palette.query).len())
            .unwrap_or(0);
        match key {
            "escape" => self.dismiss_palette(),
            "enter" => self.run_palette_selection(),
            "backspace" => {
                if let Some(palette) = &mut self.palette {
                    palette.query.pop();
                    palette.selected = 0;
                }
            }
            "up" => nudge_query(self.palette.as_mut(), len, -1),
            "down" => nudge_query(self.palette.as_mut(), len, 1),
            "k" if vim => nudge_query(self.palette.as_mut(), len, -1),
            "j" if vim => nudge_query(self.palette.as_mut(), len, 1),
            "g" if vim => {
                if let Some(palette) = &mut self.palette {
                    palette.selected = 0;
                }
            }
            other => {
                if let Some(ch) = typed_char(other) {
                    if let Some(palette) = &mut self.palette {
                        palette.query.push(ch);
                        palette.selected = 0;
                    }
                }
            }
        }
    }

    fn run_palette_selection(&mut self) {
        let Some(palette) = &self.palette else {
            return;
        };
        let items = commands::filter_commands(&palette.query);
        let Some(cmd) = items.get(palette.selected) else {
            self.toast("No command selected.");
            return;
        };
        let id = cmd.id;
        self.palette = None;
        if id != CommandId::Palette {
            self.run_command(id);
        }
    }

    fn find_key(&mut self, key: &str) {
        let vim = self.settings.vim_keys;
        let len = self
            .find
            .as_ref()
            .and_then(|find| {
                self.document
                    .as_ref()
                    .map(|doc| find_site::find_hits(&doc.site, &find.query).len())
            })
            .unwrap_or(0);
        match key {
            "escape" => self.dismiss_find(),
            "enter" => self.jump_selected_find(),
            "backspace" => {
                if let Some(find) = &mut self.find {
                    find.query.pop();
                    find.selected = 0;
                }
            }
            "up" => nudge_query(self.find.as_mut(), len, -1),
            "down" => nudge_query(self.find.as_mut(), len, 1),
            "k" if vim => nudge_query(self.find.as_mut(), len, -1),
            "j" if vim => nudge_query(self.find.as_mut(), len, 1),
            "g" if vim => {
                if let Some(find) = &mut self.find {
                    find.selected = 0;
                }
            }
            other => {
                if let Some(ch) = typed_char(other) {
                    if let Some(find) = &mut self.find {
                        find.query.push(ch);
                        find.selected = 0;
                    }
                }
            }
        }
    }

    fn jump_selected_find(&mut self) {
        let Some(find) = &self.find else {
            return;
        };
        let hits = self
            .document
            .as_ref()
            .map(|doc| find_site::find_hits(&doc.site, &find.query))
            .unwrap_or_default();
        let Some(hit) = hits.get(find.selected) else {
            self.toast("No matches.");
            return;
        };
        let label = hit.label.clone();
        let target = hit.target.clone();
        self.find = None;
        self.jump_find(target, label);
    }

    fn jump_find(&mut self, target: FindTarget, label: String) {
        match target {
            FindTarget::SiteRoot => {
                self.region = SideTarget::Site;
                self.target = Target::SiteSettings;
            }
            FindTarget::HeaderRoot => {
                self.region = SideTarget::Header;
                self.target = Target::RegionRoot;
            }
            FindTarget::HeaderAlert => {
                self.region = SideTarget::Header;
                self.target = Target::HeaderAlert;
            }
            FindTarget::HeaderComponent {
                section,
                column,
                component,
            } => {
                self.region = SideTarget::Header;
                self.target = Target::RegionComponent {
                    section,
                    column,
                    component,
                };
            }
            FindTarget::FooterRoot => {
                self.region = SideTarget::Footer;
                self.target = Target::RegionRoot;
            }
            FindTarget::FooterComponent {
                section,
                column,
                component,
            } => {
                self.region = SideTarget::Footer;
                self.target = Target::RegionComponent {
                    section,
                    column,
                    component,
                };
            }
            FindTarget::PageHead { page } => {
                self.page_index = page;
                self.region = SideTarget::Page(page);
                self.target = Target::PageHead;
            }
            FindTarget::Hero { page, node } => {
                self.page_index = page;
                self.region = SideTarget::Page(page);
                self.target = Target::Hero(node);
            }
            FindTarget::Section { page, node } => {
                self.page_index = page;
                self.region = SideTarget::Page(page);
                self.target = Target::Section(node);
                self.collapsed_sections.remove(&node);
            }
            FindTarget::Component {
                page,
                node,
                column,
                component,
            } => {
                self.page_index = page;
                self.region = SideTarget::Page(page);
                self.target = Target::Component {
                    node,
                    column,
                    component,
                };
                self.collapsed_sections.remove(&node);
            }
        }
        self.sync_selection_indices();
        self.zone = Zone::Inspector;
        self.open_current_draft();
        self.toast(format!("Jumped to {label}"));
    }

    fn open_appearance(&mut self) {
        if self.appearance.is_some() {
            self.revert_appearance();
            return;
        }
        let extras = theme_extras();
        let mut palette = ldnddev_theme::Palette::builtin();
        palette.omarchy = self.theme.choice.clone();
        let picker = ldnddev_theme::ThemePicker::new(palette, &extras, self.paths.clone());
        let direct = !picker.lists_omarchy();
        let mut appearance = Appearance {
            picker,
            editor: None,
            direct_editor: direct,
            snapshot: self.theme.clone(),
            hex_error: None,
        };
        if direct {
            appearance.editor = Some(theme_editor_from(&appearance, &extras));
        }
        self.palette = None;
        self.find = None;
        self.settings_nav = 0;
        self.settings_row = 0;
        self.settings_query.clear();
        self.settings_query_on = false;
        self.play("sheet-open");
        self.appearance = Some(appearance);
        self.reveal_theme_row();
    }

    fn settings_snapshot(&self) -> Option<SettingsDrawer> {
        let appearance = self.appearance.as_ref()?;
        let colors = appearance.editor.as_ref().map(|editor| SettingsColors {
            rows: editor
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| {
                    let hex = editor
                        .palette
                        .get(field.key)
                        .map(|color| color.to_hex())
                        .unwrap_or_else(|| "#000000".to_string());
                    SettingsColorRow {
                        index,
                        label: format!("{} {hex}", field.key),
                        selected: index == editor.selected,
                    }
                })
                .collect(),
            hex_draft: editor.hex_draft.clone(),
            hex_cursor: editor.hex_cursor,
            editing_hex: editor.editing_hex,
            hex_error: appearance.hex_error.clone(),
        });
        let page = if !self.settings_query.trim().is_empty() {
            "Results".to_string()
        } else {
            SETTINGS_NAV
                .get(self.settings_nav as usize)
                .copied()
                .unwrap_or("Themes")
                .to_string()
        };
        Some(SettingsDrawer {
            density: match self.settings.density {
                crate::settings::Density::Comfortable => "Comfortable",
                crate::settings::Density::Compact => "Compact",
            },
            vim_on: self.settings.vim_keys,
            reduced_motion: self.settings.reduced_motion,
            source: self.theme.label.clone(),
            status: self
                .theme
                .warning
                .clone()
                .unwrap_or_else(|| "OK (loaded cleanly)".to_string()),
            save_label: appearance.picker.save_target.label().to_string(),
            themes: appearance
                .picker
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| SettingsThemeRow {
                    index,
                    label: theme_row_label(row),
                    selected: index == appearance.picker.selected,
                })
                .collect(),
            colors,
            nav: self.settings_nav,
            page,
            query: self.settings_query.clone(),
            query_on: self.settings_query_on,
            row: self.settings_row,
        })
    }

    fn choose_theme(&mut self, index: usize) {
        let editing = self
            .appearance
            .as_ref()
            .is_some_and(|appearance| appearance.editor.is_some());
        if editing {
            return;
        }
        if let Some(appearance) = &mut self.appearance {
            appearance.picker.select(index);
        }
        self.apply_selected_theme();
        self.reveal_theme_row();
    }

    fn choose_color_field(&mut self, index: usize) {
        if let Some(editor) = self
            .appearance
            .as_mut()
            .and_then(|appearance| appearance.editor.as_mut())
        {
            editor.select(index);
        }
    }

    fn toggle_save_target(&mut self) {
        let Some(appearance) = &mut self.appearance else {
            return;
        };
        appearance.picker.save_target = appearance.picker.save_target.toggled();
        let target = appearance.picker.save_target;
        if let Some(editor) = &mut appearance.editor {
            editor.save_target = target;
        }
    }

    fn editing_hex(&self) -> bool {
        self.appearance
            .as_ref()
            .and_then(|appearance| appearance.editor.as_ref())
            .is_some_and(|editor| editor.editing_hex)
    }

    fn jump_settings_section(&mut self, dir: i32) {
        let next = (self.settings_nav as i32 + dir).clamp(0, (SETTINGS_NAV.len() - 1) as i32) as u8;
        if next != self.settings_nav {
            self.settings_nav = next;
            self.settings_row = 0;
            self.reveal_theme_row();
        }
    }

    fn settings_section_dir(key: &str, editing_hex: bool) -> Option<i32> {
        match key {
            "tab" => Some(1),
            "shift-tab" | "backtab" => Some(-1),
            "]" if !editing_hex => Some(1),
            "[" if !editing_hex => Some(-1),
            _ => None,
        }
    }

    fn appearance_key(&mut self, key: &str) {
        if matches!(key, "f1" | "f2" | "ctrl-/" | "ctrl-,") {
            self.revert_appearance();
            return;
        }
        if self.settings_query_on {
            self.settings_query_key(key);
            return;
        }
        let editing_hex = self.editing_hex();
        if key == "/" && !editing_hex {
            self.settings_query_on = true;
            self.settings_query.clear();
            self.settings_row = 0;
            return;
        }
        if let Some(dir) = Self::settings_section_dir(key, editing_hex) {
            self.jump_settings_section(dir);
            return;
        }
        if self.settings_nav == 0 && key == "t" && !editing_hex {
            self.toggle_save_target();
            return;
        }
        if self.settings_nav == 0
            && self
                .appearance
                .as_ref()
                .is_some_and(|appearance| appearance.editor.is_some())
        {
            self.editor_key(key);
            return;
        }
        let vim = self.settings.vim_keys;
        if self.settings_nav == 0 {
            match key {
                "escape" => self.revert_appearance(),
                "enter" => self.apply_selected_theme(),
                "e" => self.open_color_editor(),
                "s" | "y" => self.save_appearance(),
                "up" => self.move_theme(-1),
                "down" => self.move_theme(1),
                "pageup" => self.move_theme(-8),
                "pagedown" => self.move_theme(8),
                "k" if vim => self.move_theme(-1),
                "j" if vim => self.move_theme(1),
                "g" if vim => self.move_theme_edge(true),
                _ => {}
            }
            return;
        }
        if self.settings_nav == 1 {
            let last = 2usize;
            match key {
                "escape" => self.revert_appearance(),
                "up" => self.settings_row = self.settings_row.saturating_sub(1),
                "down" => self.settings_row = (self.settings_row + 1).min(last),
                "pageup" => self.settings_row = 0,
                "pagedown" => self.settings_row = last,
                "k" if vim => self.settings_row = self.settings_row.saturating_sub(1),
                "j" if vim => self.settings_row = (self.settings_row + 1).min(last),
                "g" if vim => self.settings_row = 0,
                "enter" => self.activate_window_row(),
                _ => {}
            }
            return;
        }
        if key == "escape" {
            self.revert_appearance();
        }
    }

    fn settings_query_key(&mut self, key: &str) {
        match key {
            "escape" => {
                self.settings_query_on = false;
                self.settings_query.clear();
                self.settings_row = 0;
            }
            "backspace" => {
                self.settings_query.pop();
                self.settings_row = 0;
            }
            "enter" => self.activate_settings_result(),
            "up" | "k" => self.settings_row = self.settings_row.saturating_sub(1),
            "down" | "j" => {
                let count = self.settings_results().len();
                if count > 0 {
                    self.settings_row = (self.settings_row + 1).min(count - 1);
                }
            }
            other => {
                if let Some(ch) = typed_char(other) {
                    self.settings_query.push(ch);
                    self.settings_row = 0;
                }
            }
        }
    }

    fn settings_results(&self) -> Vec<String> {
        let query = self.settings_query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        if let Some(appearance) = &self.appearance {
            for row in &appearance.picker.rows {
                let label = theme_row_label(row);
                if label.to_ascii_lowercase().contains(&query) {
                    hits.push(label);
                }
            }
        }
        for label in ["Density", "Vim keys", "Reduced motion"] {
            if label.to_ascii_lowercase().contains(&query) {
                hits.push(label.to_string());
            }
        }
        for row in crate::shortcuts::rows() {
            if row.action.to_ascii_lowercase().contains(&query) {
                hits.push(row.action.to_string());
            }
        }
        hits
    }

    fn activate_settings_result(&mut self) {
        let Some(label) = self.settings_results().get(self.settings_row).cloned() else {
            return;
        };
        self.settings_query_on = false;
        self.settings_query.clear();
        if let Some(row) = window_setting_row(&label) {
            self.settings_nav = 1;
            self.settings_row = row;
            self.activate_window_row();
            return;
        }
        if let Some(appearance) = &self.appearance {
            if let Some(index) = appearance
                .picker
                .rows
                .iter()
                .position(|row| theme_row_label(row) == label)
            {
                self.settings_nav = 0;
                self.choose_theme(index);
                return;
            }
        }
        self.settings_nav = 2;
        self.settings_row = 0;
    }

    fn activate_window_row(&mut self) {
        match self.settings_row {
            0 => {
                let next = match self.settings.density {
                    crate::settings::Density::Comfortable => crate::settings::Density::Compact,
                    crate::settings::Density::Compact => crate::settings::Density::Comfortable,
                };
                self.set_density(next);
            }
            1 => self.set_vim_keys(!self.settings.vim_keys),
            _ => self.set_reduced_motion(!self.settings.reduced_motion),
        }
    }

    fn move_theme(&mut self, delta: i32) {
        let next = {
            let Some(appearance) = &mut self.appearance else {
                return;
            };
            let len = appearance.picker.rows.len() as i32;
            if len == 0 {
                return;
            }
            (appearance.picker.selected as i32 + delta).clamp(0, len - 1) as usize
        };
        if let Some(appearance) = &mut self.appearance {
            appearance.picker.select(next);
        }
        self.apply_selected_theme();
        self.reveal_theme_row();
    }

    fn move_theme_edge(&mut self, first: bool) {
        let last = self
            .appearance
            .as_ref()
            .map(|appearance| appearance.picker.rows.len().saturating_sub(1))
            .unwrap_or(0);
        if let Some(appearance) = &mut self.appearance {
            appearance.picker.select(if first { 0 } else { last });
        }
        self.apply_selected_theme();
        self.reveal_theme_row();
    }

    /// Theme names are the first children of `settings-scroll` on the Themes
    /// page. Scroll that child into the port.
    fn reveal_theme_row(&self) {
        if self.settings_nav != 0 || self.settings_query_on {
            return;
        }
        let Some(index) = self.appearance.as_ref().and_then(|appearance| {
            if appearance.editor.is_some() {
                None
            } else {
                Some(appearance.picker.selected)
            }
        }) else {
            return;
        };
        self.settings_scroll.scroll_to_item(THEME_ROW_LEAD + index);
    }

    fn apply_selected_theme(&mut self) {
        let outcome = {
            let Some(appearance) = &mut self.appearance else {
                return;
            };
            appearance.picker.handle(ldnddev_theme::EditorKey::Enter)
        };
        match outcome {
            ldnddev_theme::PickerOutcome::Applied => self.install_picker_palette(),
            ldnddev_theme::PickerOutcome::Error(message) => self.toast(message),
            _ => {}
        }
    }

    fn install_picker_palette(&mut self) {
        let Some(choice) = self
            .appearance
            .as_ref()
            .and_then(|appearance| appearance.picker.palette.omarchy.clone())
        else {
            self.theme.choice = None;
            self.theme.label = "built-in".to_string();
            self.theme_repaint = true;
            self.play("theme-apply");
            return;
        };
        match ldnddev_theme::load_colors(&self.paths, &choice) {
            Ok(colors) => {
                self.theme.gui = ldnddev_theme::resolve_gui_theme(&colors);
                self.theme.label = match &choice {
                    ldnddev_theme::OmarchyChoice::Follow => "Follow desktop".to_string(),
                    ldnddev_theme::OmarchyChoice::Theme(slug) => slug.clone(),
                };
                self.theme.choice = Some(choice);
                self.theme.warning = None;
                self.theme_repaint = true;
                self.play("theme-apply");
            }
            Err(err) => self.toast(format!("Theme color `load` failed: {err}")),
        }
    }

    fn open_color_editor(&mut self) {
        let extras = theme_extras();
        let Some(appearance) = &mut self.appearance else {
            return;
        };
        appearance.editor = Some(theme_editor_from(appearance, &extras));
        appearance.hex_error = None;
    }

    pub fn place_hex_cursor(&mut self, col: usize) {
        if let Some(editor) = self
            .appearance
            .as_mut()
            .and_then(|appearance| appearance.editor.as_mut())
        {
            editor.place_hex_cursor(col);
        }
    }

    fn editor_key(&mut self, key: &str) {
        let shift = key.starts_with("shift-");
        let bare = key.strip_prefix("shift-").unwrap_or(key);
        let vim = self.settings.vim_keys;
        let editor_key = if let Some(ch) = typed_char(key).filter(|ch| ch.is_ascii_uppercase()) {
            Some(ldnddev_theme::EditorKey::Char(ch))
        } else {
            match bare {
                "escape" => Some(ldnddev_theme::EditorKey::Esc),
                "enter" => Some(ldnddev_theme::EditorKey::Enter),
                "backspace" => Some(ldnddev_theme::EditorKey::Backspace),
                "delete" => Some(ldnddev_theme::EditorKey::Delete),
                "home" => Some(ldnddev_theme::EditorKey::Home),
                "end" => Some(ldnddev_theme::EditorKey::End),
                "tab" => Some(ldnddev_theme::EditorKey::Tab),
                "up" => Some(ldnddev_theme::EditorKey::Up),
                "down" => Some(ldnddev_theme::EditorKey::Down),
                "left" => Some(ldnddev_theme::EditorKey::Left),
                "right" => Some(ldnddev_theme::EditorKey::Right),
                "h" if !shift => Some(ldnddev_theme::EditorKey::Char('h')),
                "l" if !shift => Some(ldnddev_theme::EditorKey::Char('l')),
                "j" if vim && !shift => Some(ldnddev_theme::EditorKey::Char('j')),
                "k" if vim && !shift => Some(ldnddev_theme::EditorKey::Char('k')),
                "s" | "y" if !shift => Some(ldnddev_theme::EditorKey::Char('s')),
                "-" | "_" => Some(ldnddev_theme::EditorKey::Char('-')),
                "=" | "+" => Some(ldnddev_theme::EditorKey::Char('+')),
                "[" => Some(ldnddev_theme::EditorKey::Char('[')),
                "]" => Some(ldnddev_theme::EditorKey::Char(']')),
                other if !shift && is_text(other) => {
                    other.chars().next().map(ldnddev_theme::EditorKey::Char)
                }
                _ => None,
            }
        };
        let Some(editor_key) = editor_key else {
            return;
        };
        let outcome = {
            let Some(editor) = self
                .appearance
                .as_mut()
                .and_then(|appearance| appearance.editor.as_mut())
            else {
                return;
            };
            editor.handle(editor_key, shift)
        };
        match outcome {
            ldnddev_theme::EditorOutcome::RequestSave => self.save_appearance(),
            ldnddev_theme::EditorOutcome::Closed { .. } => {
                let direct = self
                    .appearance
                    .as_ref()
                    .is_some_and(|appearance| appearance.direct_editor);
                if let Some(appearance) = &mut self.appearance {
                    appearance.editor = None;
                    appearance.hex_error = None;
                }
                if direct {
                    self.revert_appearance();
                }
            }
            ldnddev_theme::EditorOutcome::HexError(message) => {
                if let Some(appearance) = &mut self.appearance {
                    appearance.hex_error = Some(message);
                }
            }
            ldnddev_theme::EditorOutcome::PaletteChanged => {
                if let Some(appearance) = &mut self.appearance {
                    if let Some(editor) = &appearance.editor {
                        appearance.picker.palette = editor.palette.clone();
                    }
                    appearance.hex_error = None;
                }
            }
            ldnddev_theme::EditorOutcome::None => {
                if let Some(appearance) = &mut self.appearance {
                    if appearance
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.editing_hex)
                    {
                        appearance.hex_error = None;
                    }
                }
            }
        }
    }

    fn save_appearance(&mut self) {
        let Some(appearance) = &self.appearance else {
            return;
        };
        let palette = appearance
            .editor
            .as_ref()
            .map(|editor| editor.palette.clone())
            .unwrap_or_else(|| appearance.picker.palette.clone());
        let target = appearance
            .editor
            .as_ref()
            .map(|editor| editor.save_target)
            .unwrap_or(appearance.picker.save_target);
        let fields = appearance
            .editor
            .as_ref()
            .map(|editor| editor.fields.clone())
            .unwrap_or_else(theme_extras);
        let root = self
            .document
            .as_ref()
            .map(|doc| site_root_path(&doc.path))
            .unwrap_or_else(|| self.cwd.clone());
        match ldnddev_theme::save_theme(
            &palette,
            &root,
            "dd_siteforge_theme.yml",
            target,
            ldnddev_theme::default_config_home().as_deref(),
            &fields,
        ) {
            Ok(path) => self.toast(format!("Theme saved ({})", path.display())),
            Err(err) => self.toast(format!("Theme save failed: {err}")),
        }
    }

    fn revert_appearance(&mut self) {
        if let Some(appearance) = self.appearance.take() {
            self.theme = appearance.snapshot;
            self.theme_repaint = true;
            self.play("theme-apply");
        }
    }

    /// Scrim and the header close control follow Escape.
    /// A color editor steps back to the theme list. The theme list reverts.
    fn close_settings(&mut self) {
        if self
            .appearance
            .as_ref()
            .is_some_and(|appearance| appearance.editor.is_some())
        {
            self.editor_key("escape");
            return;
        }
        self.revert_appearance();
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.settings.reduced_motion = on;
        self.theme.metrics = self.theme.metrics.with_reduced_motion(on);
        self.play("density-switch");
        let _ = crate::settings::save_to(&self.settings_file, &self.settings);
    }

    pub fn set_vim_keys(&mut self, on: bool) {
        self.settings.vim_keys = on;
        self.play("vim-toggle");
        let _ = crate::settings::save_to(&self.settings_file, &self.settings);
    }

    pub fn set_density(&mut self, density: crate::settings::Density) {
        self.settings.density = density;
        self.play("density-switch");
        let _ = crate::settings::save_to(&self.settings_file, &self.settings);
    }

    pub fn fix_brand(&mut self) {
        let colors = self.brand_colors_now();
        let Ok(colors) = brand::screen(&colors) else {
            return;
        };
        if self.quit_runtime {
            let _ = brand::spawn_generate(&self.wcag_bin, &colors);
        }
    }

    fn brand_colors_now(&self) -> brand::BrandColors {
        if let Some(draft) = self.edit.active() {
            if draft.cursor == dd_siteforge_core::cursor::Cursor::Site {
                return brand::BrandColors {
                    primary: draft.state.get("primary_color").to_string(),
                    secondary: draft.state.get("secondary_color").to_string(),
                    tertiary: draft.state.get("tertiary_color").to_string(),
                    support: draft.state.get("support_color").to_string(),
                };
            }
        }
        self.document
            .as_ref()
            .map(|doc| brand::BrandColors::from_site(&doc.site))
            .unwrap_or(brand::BrandColors {
                primary: String::new(),
                secondary: String::new(),
                tertiary: String::new(),
                support: String::new(),
            })
    }

    fn gate_site_draft(&mut self) -> bool {
        let colors = {
            let Some(draft) = self.edit.active() else {
                return true;
            };
            if draft.cursor != dd_siteforge_core::cursor::Cursor::Site {
                return true;
            }
            brand::BrandColors {
                primary: draft.state.get("primary_color").to_string(),
                secondary: draft.state.get("secondary_color").to_string(),
                tertiary: draft.state.get("tertiary_color").to_string(),
                support: draft.state.get("support_color").to_string(),
            }
        };
        let gate = brand::gate(&colors, &self.wcag_bin);
        let allow = gate.allow_write;
        let message = match &gate.view {
            brand::BrandView::Invalid { message } | brand::BrandView::BadInput { message } => {
                Some(message.clone())
            }
            _ => None,
        };
        self.brand = Some(gate.view);
        if let Some(message) = message {
            self.toast(message);
        }
        allow
    }

    fn palette_rows(&self) -> Vec<overlays::PaletteRow> {
        let Some(palette) = &self.palette else {
            return Vec::new();
        };
        let items = commands::filter_commands(&palette.query);
        let build_running = self.build_rx.is_some();
        let export_running = self.export_rx.is_some();
        let glyph = crate::motion::running_glyph(self.settings.reduced_motion);
        items
            .into_iter()
            .enumerate()
            .map(|(index, cmd)| {
                let spinning = (cmd.id == CommandId::BuildAssets && build_running)
                    || (cmd.id == CommandId::Export && export_running);
                overlays::PaletteRow {
                    index,
                    title: cmd.title,
                    kbd: cmd.kbd,
                    detail: commands::palette_detail(
                        &cmd,
                        build_running,
                        &self.build_status,
                        export_running,
                        &self.export_progress,
                    ),
                    selected: index == palette.selected,
                    spinning,
                    glyph,
                }
            })
            .collect()
    }

    fn find_rows(&self) -> Vec<overlays::FindRow> {
        let Some(find) = &self.find else {
            return Vec::new();
        };
        let hits = self
            .document
            .as_ref()
            .map(|doc| find_site::find_hits(&doc.site, &find.query))
            .unwrap_or_default();
        hits.into_iter()
            .enumerate()
            .map(|(index, hit)| overlays::FindRow {
                index,
                label: hit.label,
                selected: index == find.selected,
            })
            .collect()
    }

    fn insert_rows(&self) -> Vec<overlays::InsertRow> {
        if !self.insert_open {
            return Vec::new();
        }
        self.filtered_kinds()
            .into_iter()
            .enumerate()
            .map(|(index, kind)| overlays::InsertRow {
                index,
                group: dd_siteforge_core::edits::insert_group(kind),
                label: kind.label(),
                selected: index == self.insert_index,
            })
            .collect()
    }

    fn insert_footer(&self) -> String {
        let after = self
            .edit
            .last_insert
            .map(|kind| kind.label())
            .unwrap_or("the selection");
        let kinds = if self.insert_open {
            self.filtered_kinds().len()
        } else {
            0
        };
        format!("Enter inserts after {after} · {kinds} kinds")
    }

    fn expanded_field(&self) -> Option<overlays::ExpandedField> {
        let draft = self.edit.active()?;
        if !draft.expanded {
            return None;
        }
        let field = draft.state.focused()?;
        Some(overlays::ExpandedField {
            id: field.id.to_string(),
            label: field.label.to_string(),
            value: draft.state.get(field.id).to_string(),
        })
    }

    fn sticky_actions(&self) -> Vec<StickyAction> {
        let mut actions = Vec::new();
        if let Some(message) = &self.edit.delete_toast {
            actions.push(StickyAction {
                selector: "toast-undo",
                button: "toast-undo",
                label: "Undo",
                detail: message.clone(),
                kind: StickyKind::Undo,
            });
        }
        if self
            .document
            .as_ref()
            .is_some_and(|doc| doc.save_error.is_some())
        {
            actions.push(StickyAction {
                selector: "toast-retry",
                button: "toast-retry",
                label: "Retry",
                detail: "Autosave failed".into(),
                kind: StickyKind::Retry,
            });
        }
        if self.export_reveal.is_some() {
            actions.push(StickyAction {
                selector: "toast-reveal",
                button: "reveal-export",
                label: "Reveal",
                detail: "Export finished".into(),
                kind: StickyKind::Reveal,
            });
        }
        if self.browser_fallback {
            actions.push(StickyAction {
                selector: "toast-browser",
                button: "open-in-browser",
                label: "Open in browser",
                detail: self
                    .browser_urls
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "Preview".into()),
                kind: StickyKind::OpenBrowser,
            });
        }
        actions
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.theme_repaint {
            self.theme_repaint = false;
            paint::apply_component_theme(&self.theme, cx);
        }
        cx.set_reduce_motion(self.settings.reduced_motion);
        if self.quit && self.quit_runtime {
            cx.quit();
        }
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        self.last_width = width;
        if height > 0.0 {
            self.last_height = height;
        }
        self.note_theme_warning();
        let theme = &self.theme.gui;
        let base = token(theme, "surface.base");
        let panel = token(theme, "surface.panel");
        let text = token(theme, "text.primary");
        let secondary = token(theme, "text.secondary");
        let placeholder = token(theme, "text.placeholder");
        let accent = token(theme, "accent.fill");
        let error = token(theme, "status.error-text");
        let error_fill = token(theme, "status.error-subtle");
        let info_fill = token(theme, "status.info-subtle");
        let info = token(theme, "status.info");
        let border = token(theme, "border.subtle");
        let border_card = token(theme, "border.card");
        let border_active = token(theme, "border.active");
        let raised = token(theme, "surface.raised");
        let input = token(theme, "surface.input");
        let selected = token(theme, "selection.bg");
        let family = gpui::SharedString::from(self.theme.fonts.ui.clone());
        let (sidebar_on, inspector_on) = self.docks(width);
        let outline_width = self.outline_content_width(width);
        let grow_sidebar = self.zone == Zone::Sidebar && !self.chrome_takes_keys();
        let selected_target = self.target.clone();
        let save = self
            .document
            .as_ref()
            .filter(|_| self.screen == Screen::Editor)
            .map(|doc| doc.indicator_text())
            .unwrap_or_default();
        let title = self.title_name();
        let outline = self.outline_with_draft_issues();
        let sidebar = self
            .document
            .as_ref()
            .map(|doc| sidebar_rows(&doc.site, &self.filter, &self.expanded_pages));
        let view = if self.screen == Screen::Editor {
            Some(self.inspector_view())
        } else {
            None
        };
        let welcome = if self.screen == Screen::Welcome {
            self.welcome_items()
        } else {
            Vec::new()
        };
        let issues = if self.screen == Screen::Editor {
            self.issue_count()
        } else {
            0
        };
        let meta = self
            .document
            .as_ref()
            .map(|doc| status_meta(&doc.site, &self.region, self.page_index));
        let caption = self
            .document
            .as_ref()
            .map(|doc| outline_caption(&doc.site, &self.region, self.page_index));
        let crumb = self
            .document
            .as_ref()
            .map(|doc| title_crumb(&doc.site, &self.region, self.page_index));
        let load = self
            .load_error
            .as_ref()
            .map(|err| (err.folder.clone(), err.message.clone()));
        let backup = self.backup_note.clone();
        let conflict = self.document.as_ref().is_some_and(|doc| doc.conflict);
        let save_error = self
            .document
            .as_ref()
            .and_then(|doc| doc.save_error.clone());
        let new_site_open = self.new_site.open;
        let preview_text = self.preview_status_text();
        let build_text = self.build_status.clone();
        let busy_bar = self.header_busy().and_then(|label| label.chars().next());
        let settings_open = self.appearance.is_some();
        let issues_pane = IssuesPane {
            open: self.issues_open,
            health: self.issues_health,
            index: self.issues_index,
            hover: self.issues_hover,
            validation: self.validation.clone(),
            health_items: if self.issues_open {
                self.health_items()
            } else {
                Vec::new()
            },
            page: self.page_name(),
        };
        let path_sheet = self
            .path_sheet
            .as_ref()
            .map(|sheet| (sheet.preview, sheet.path.clone(), sheet.error.clone()));
        let export_failure = self.export_failure.clone();
        let export_done = self.export_done.clone();
        let folder_value = self.new_site.folder.clone();
        let project_value = self.new_site.project.clone();
        let site_template = self.new_site.template.label().to_string();
        let new_site_field = self.new_site.field;
        let slug = if new_site_open {
            self.slug_preview()
        } else {
            String::new()
        };
        let new_site_error = self.new_site.error.clone();
        let create_enabled =
            new_site_open && !folder_value.trim().is_empty() && new_site_error.is_none();
        let template_open = self.template_open;
        let template_index = self.template_index;
        let switcher = self.switcher;
        let recents = if switcher { self.recents() } else { Vec::new() };
        let quit_dialog = self.quit_dialog;
        let restore_open = self.restore_open;
        let quit_body = if quit_dialog {
            self.quit_body()
        } else {
            String::new()
        };
        let restore_body = if restore_open {
            self.restore_body()
        } else {
            String::new()
        };
        let toasts = self.toasts.clone();
        let sticky = self.sticky_actions();
        let preview_note = self.preview_note.clone();
        let palette_query = self.palette.as_ref().map(|palette| palette.query.clone());
        let palette_rows = self.palette_rows();
        let find_query = self.find.as_ref().map(|find| find.query.clone());
        let find_rows = self.find_rows();
        let insert_open = self.insert_open;
        let insert_query = self.insert_query.clone();
        let insert_rows = self.insert_rows();
        let insert_footer = self.insert_footer();
        let (insert_preview_label, insert_preview_lines) = if insert_open {
            self.filtered_kinds()
                .get(self.insert_index)
                .map(|kind| (kind.label(), kind.preview().to_vec()))
                .unwrap_or(("", Vec::new()))
        } else {
            ("", Vec::new())
        };
        let media_open = self.media_field.is_some();
        let sections_open = self.sections_open;
        let section_rows: Vec<overlays::SectionCopyRow> = if sections_open {
            self.document
                .as_ref()
                .map(|doc| {
                    let len = doc.site.section_library.len();
                    let selected = if len == 0 {
                        0
                    } else {
                        self.sections_index.min(len - 1)
                    };
                    doc.site
                        .section_library
                        .iter()
                        .enumerate()
                        .map(|(index, item)| overlays::SectionCopyRow {
                            index,
                            name: item.name.clone(),
                            selected: index == selected,
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let history_open = self.history_open;
        let history_confirm = self.history_confirm;
        let history_rows: Vec<overlays::HistoryRow> = if history_open {
            let revisions = self.revisions();
            let len = revisions.len();
            let picked = if len == 0 {
                0
            } else {
                self.history_index.min(len - 1)
            };
            revisions
                .into_iter()
                .enumerate()
                .map(|(index, revision)| overlays::HistoryRow {
                    index,
                    label: revision.label,
                    selected: index == picked,
                })
                .collect()
        } else {
            Vec::new()
        };
        let history_label = history_rows
            .iter()
            .find(|row| row.selected)
            .map(|row| row.label.clone())
            .unwrap_or_else(|| "the selected revision".to_string());
        let (media_rows, media_uses) = if media_open {
            let files = self.media_files();
            let selected = self.media_index_clamped(files.len());
            let uses = files
                .get(selected)
                .map(|file| file.uses.clone())
                .unwrap_or_default();
            let rows = files
                .into_iter()
                .enumerate()
                .map(|(index, file)| overlays::MediaRow {
                    index,
                    detail: Self::media_detail_line(&file),
                    name: file.name,
                    selected: index == selected,
                })
                .collect();
            (rows, uses)
        } else {
            (Vec::new(), Vec::new())
        };
        let rename_title = self.rename.clone();
        let page_delete_title = self.page_delete.map(|index| {
            delete_page_heading(
                &self
                    .document
                    .as_ref()
                    .and_then(|doc| doc.site.pages.get(index))
                    .map(|page| page.head.title.clone())
                    .unwrap_or_default(),
            )
        });
        let show_page_delete = page_delete_title.is_some();
        let shrink_offer = self.shrink.as_ref().map(|offer| overlays::ShrinkOfferView {
            path: offer.source.clone(),
            long_edge: offer.long_edge,
        });
        let expanded = self.expanded_field();
        let settings = self.settings_snapshot();
        let appearance_open = settings.is_some();
        let show_fix = self.brand.as_ref().is_some_and(|view| {
            brand::view_lines(view)
                .iter()
                .any(|line| line == "Fix in dd_wcag")
        });
        let scrim: gpui::Hsla = gpui::rgba(0x00000080).into();
        let filter = self.filter.clone();
        let welcome_index = self.welcome_index;
        let sidebar_index = self.sidebar_index;
        let outline_index = self.outline_index;
        let active_tab = view.as_ref().and_then(|view| {
            self.tab
                .filter(|tab| view.tabs.contains(tab))
                .or(view.tabs.first().copied())
        });
        let editing = self.editing_field();
        let text_selection = self.edit.selection();
        let page_slugs: Vec<String> = self
            .document
            .as_ref()
            .map(|doc| {
                doc.site
                    .pages
                    .iter()
                    .map(|page| page.slug.clone())
                    .collect()
            })
            .unwrap_or_default();
        let image_drop = self.image_drop.clone();
        let show_backup_button = self.screen == Screen::Error && self.backup_available();
        let metrics = crate::density::metrics(self.settings.density);
        let mut dock_metrics = metrics;
        dock_metrics.sidebar_width = self.sidebar_draw_width(width);
        dock_metrics.inspector_width = self.inspector_draw_width(width);
        let title_scroll = TitleScroll {
            index: self.title_hover.as_ref().map(|hover| hover.index),
            elapsed_ms: self
                .title_hover
                .as_ref()
                .map(|hover| u64::try_from(hover.since.elapsed().as_millis()).unwrap_or(u64::MAX))
                .unwrap_or(0),
            reduced_motion: self.settings.reduced_motion,
        };
        let bar = metrics.title_bar;
        let status_h = metrics.status_bar;
        let keyboard = self.keyboard_focus;
        let issues_h = self.issues_height;
        let focus = token(theme, "focus.ring");
        let outlined = self.theme.gui.primary_button == ldnddev_theme::PrimaryButton::Outlined;
        let on_accent = token(theme, "text.on-accent");
        let text_accent = token(theme, "text.accent");
        let motion_gen = self.motion_gen;
        let motion = self.motion_id.map(|id| {
            let plan = crate::motion::plan(id, self.settings.reduced_motion);
            (
                id,
                plan.duration_ms,
                crate::motion::spec(id).slide_px,
                motion_gen,
            )
        });

        div()
            .id("shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                shell.on_key_down(event, cx);
                cx.notify();
            }))
            .on_drop(cx.listener(|shell, paths: &gpui::ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first().cloned() {
                    shell.import_dropped(path, None);
                }
                cx.notify();
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(base)
            .text_color(text)
            .font_family(family.clone())
            .text_size(px(13.0))
            .child(title_bar(
                cx,
                &title,
                crumb.unwrap_or_default(),
                self.screen == Screen::Editor,
                sidebar_on,
                inspector_on,
                bar,
                metrics.icon_button,
                secondary,
                placeholder,
                border,
                selected,
                input,
                busy_bar,
                info,
            ))
            .when(save_error.is_some(), |row| {
                let err = save_error.clone().unwrap_or_default();
                row.child(banner(cx, &err, error, error_fill, secondary, border))
            })
            .when(conflict, |row| {
                row.child(conflict_banner(cx, panel, secondary))
            })
            .when(backup.is_some(), |row| {
                row.child(info_banner(
                    cx,
                    backup.clone().unwrap_or_default(),
                    info,
                    info_fill,
                    secondary,
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .overflow_hidden()
                    .when(self.screen == Screen::Welcome, |body| {
                        body.child(welcome_card(
                            cx,
                            &welcome,
                            welcome_index,
                            panel,
                            border,
                            secondary,
                            placeholder,
                        ))
                    })
                    .when(self.screen == Screen::Loading, |body| {
                        body.child(centered(
                            vec![
                                format!("Loading {}", self.loading_label),
                                "Reading site.json…".to_string(),
                            ],
                            secondary,
                        ))
                    })
                    .when(self.screen == Screen::Error, |body| {
                        let (folder, message) = load.clone().unwrap_or_default();
                        body.child(load_error_view(
                            cx,
                            &folder,
                            &message,
                            show_backup_button,
                            error,
                            secondary,
                        ))
                    })
                    .when(self.screen == Screen::Editor, |body| {
                        body.child(editor_body(
                            cx,
                            sidebar.clone(),
                            outline.clone(),
                            view.clone(),
                            caption.clone(),
                            filter,
                            sidebar_index,
                            outline_index,
                            outline_width,
                            &selected_target,
                            sidebar_on,
                            inspector_on,
                            active_tab,
                            editing,
                            panel,
                            base,
                            raised,
                            input,
                            selected,
                            secondary,
                            placeholder,
                            accent,
                            error,
                            border,
                            border_card,
                            border_active,
                            text,
                            issues_pane,
                            dock_metrics,
                            keyboard,
                            focus,
                            issues_h,
                            title_scroll,
                            family,
                            self.enum_open.clone(),
                            self.document.as_ref().map(|doc| doc.path.clone()),
                            text_selection,
                            page_slugs,
                            image_drop,
                            self.page_open.clone(),
                            grow_sidebar,
                            metrics.sidebar_width,
                            metrics.inspector_width,
                        ))
                    }),
            )
            .child(status_bar(
                self.screen,
                &save,
                meta.as_deref().unwrap_or(""),
                issues,
                &preview_text,
                &build_text,
                secondary,
                placeholder,
                error,
                border,
                status_h,
                settings_open,
                width,
                cx,
            ))
            .when(path_sheet.is_some(), |row| {
                let (preview, path, sheet_error) =
                    path_sheet.clone().unwrap_or((false, String::new(), None));
                row.child(animate_enter(
                    path_sheet_view(
                        cx,
                        preview,
                        &path,
                        sheet_error.as_deref(),
                        panel,
                        border,
                        secondary,
                        error,
                        outlined,
                        accent,
                        raised,
                        on_accent,
                        text_accent,
                        metrics.button,
                    ),
                    motion.is_some_and(|(id, _, _, _)| id == "sheet-open"),
                    motion,
                ))
            })
            .when(export_failure.is_some(), |row| {
                row.child(export_failure_view(
                    cx,
                    export_failure.clone().unwrap_or_default(),
                    panel,
                    border,
                    secondary,
                ))
            })
            .when(export_done.is_some(), |row| {
                row.child(export_done_view(
                    cx,
                    export_done.clone().unwrap(),
                    panel,
                    border,
                    secondary,
                    scrim,
                ))
            })
            .when(new_site_open, |row| {
                row.child(animate_enter(
                    new_site_sheet(
                        cx,
                        &folder_value,
                        &project_value,
                        &site_template,
                        new_site_field,
                        &slug,
                        new_site_error.as_deref(),
                        create_enabled,
                        panel,
                        border,
                        border_active,
                        secondary,
                        placeholder,
                        text,
                        input,
                        outlined,
                        accent,
                        raised,
                        on_accent,
                        text_accent,
                        metrics.button,
                    ),
                    motion.is_some_and(|(id, _, _, _)| id == "sheet-open"),
                    motion,
                ))
            })
            .when(template_open, |row| {
                row.child(template_sheet(
                    cx,
                    template_index,
                    panel,
                    border,
                    selected,
                    secondary,
                ))
            })
            .when(switcher, |row| {
                row.child(switcher_menu(cx, &recents, panel, border, secondary))
            })
            .when(quit_dialog, |row| {
                row.child(confirm_dialog(
                    cx,
                    "Unsaved changes. Quit anyway?",
                    &quit_body,
                    "Quit anyway",
                    true,
                    panel,
                    border,
                    secondary,
                ))
            })
            .when(restore_open, |row| {
                row.child(confirm_dialog(
                    cx,
                    "Restore from checkpoint?",
                    &restore_body,
                    "Restore",
                    true,
                    panel,
                    border,
                    secondary,
                ))
            })
            .child(overlays::toast_stack(
                cx,
                &toasts,
                &sticky,
                &preview_note,
                panel,
                border,
                text,
                secondary,
            ))
            .when(palette_query.is_some(), |row| {
                row.child(overlays::palette_overlay(
                    cx,
                    palette_query.as_deref().unwrap_or(""),
                    &palette_rows,
                    show_fix,
                    panel,
                    border,
                    text,
                    secondary,
                    selected,
                    scrim,
                ))
            })
            .when(find_query.is_some(), |row| {
                row.child(overlays::find_overlay(
                    cx,
                    find_query.as_deref().unwrap_or(""),
                    &find_rows,
                    panel,
                    border,
                    text,
                    secondary,
                    selected,
                    scrim,
                ))
            })
            .when(insert_open, |row| {
                row.child(overlays::insert_overlay(
                    cx,
                    &insert_query,
                    &insert_rows,
                    &insert_footer,
                    insert_preview_label,
                    &insert_preview_lines,
                    panel,
                    border,
                    text,
                    secondary,
                    selected,
                    scrim,
                ))
            })
            .when(media_open, |row| {
                row.child(overlays::media_overlay(
                    cx,
                    &media_rows,
                    &media_uses,
                    panel,
                    border,
                    text,
                    secondary,
                    selected,
                    scrim,
                ))
            })
            .when(sections_open, |row| {
                row.child(overlays::sections_overlay(
                    cx,
                    &section_rows,
                    panel,
                    border,
                    text,
                    secondary,
                    selected,
                    scrim,
                ))
            })
            .when(history_open, |row| {
                row.child(overlays::history_overlay(
                    cx,
                    &history_rows,
                    history_confirm,
                    &history_label,
                    panel,
                    border,
                    text,
                    secondary,
                    selected,
                    scrim,
                ))
            })
            .when(rename_title.is_some(), |row| {
                row.child(overlays::rename_overlay(
                    cx,
                    rename_title.as_deref().unwrap_or(""),
                    panel,
                    border,
                    border_active,
                    text,
                    secondary,
                    input,
                    scrim,
                ))
            })
            .when(show_page_delete, |row| {
                row.child(overlays::delete_page_overlay(
                    cx,
                    page_delete_title.as_deref().unwrap_or(""),
                    panel,
                    border,
                    text,
                    secondary,
                    scrim,
                ))
            })
            .when(shrink_offer.is_some(), |row| {
                let offer = shrink_offer.clone().unwrap();
                row.child(overlays::shrink_overlay(
                    cx, &offer, panel, border, text, secondary, scrim,
                ))
            })
            .when(expanded.is_some(), |row| {
                let field = expanded.clone().unwrap();
                row.child(overlays::expanded_overlay(
                    cx, &field, panel, border, text, secondary, input, scrim,
                ))
            })
            .when(appearance_open, |row| {
                row.child(settings_panel(
                    cx,
                    settings.as_ref().unwrap(),
                    show_fix,
                    panel,
                    border,
                    secondary,
                    text,
                    selected,
                    error,
                    raised,
                    metrics.palette_inset,
                    bar,
                    status_h,
                    &self.settings_scroll,
                ))
            })
    }
}

fn title_bar(
    cx: &mut Context<Shell>,
    title: &str,
    crumb: String,
    editor: bool,
    sidebar_on: bool,
    inspector_on: bool,
    height: f32,
    icon: f32,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    selected: gpui::Hsla,
    input: gpui::Hsla,
    busy: Option<char>,
    info: gpui::Hsla,
) -> gpui::Div {
    let sidebar_tip = if sidebar_on {
        "Hide sidebar".to_string()
    } else {
        show_sidebar_tooltip()
    };
    let inspector_tip = if inspector_on {
        "Hide inspector".to_string()
    } else {
        show_inspector_tooltip()
    };
    div()
        .h(px(height))
        .px(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .border_b_1()
        .border_color(border)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(editor, |row| {
                    row.child(icon_button(
                        cx,
                        "toggle-sidebar",
                        "▤",
                        icon,
                        sidebar_tip,
                        |shell, window, cx| {
                            let width = f32::from(window.viewport_size().width);
                            shell.toggle_sidebar(width);
                            cx.notify();
                        },
                    ))
                })
                .child(
                    div()
                        .id("site-switcher")
                        .px(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .when(editor, |row| row.bg(selected))
                        .child(title.to_string())
                        .when(busy.is_some(), |row| {
                            let bar = busy.unwrap_or('▃').to_string();
                            row.child(
                                div()
                                    .id("busy-mark")
                                    .flex()
                                    .items_center()
                                    .child(div().text_color(info).child(bar.clone()))
                                    .child(div().font_weight(FontWeight::BOLD).child(" d_d "))
                                    .child(div().text_color(info).child(bar)),
                            )
                        })
                        .when(editor, |row| row.child("▾"))
                        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                            if shell.screen == Screen::Editor {
                                shell.toggle_switcher();
                                cx.notify();
                            }
                        })),
                )
                .when(editor && !crumb.is_empty(), |row| {
                    row.child(div().text_color(secondary).child(crumb))
                }),
        )
        .child(title_search(cx, input, border, placeholder, secondary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .when(editor, |row| {
                    row.child(
                        div().debug_selector(|| "export-site".to_string()).child(
                            Button::new("export-site")
                                .label("Export")
                                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                    shell.begin_export();
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        Button::new("preview-site")
                            .label("Preview")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.begin_preview();
                                shell.settle_companion(cx);
                                cx.notify();
                            })),
                    )
                    .child(icon_button(
                        cx,
                        "toggle-inspector",
                        "▦",
                        icon,
                        inspector_tip,
                        |shell, window, cx| {
                            let width = f32::from(window.viewport_size().width);
                            shell.toggle_inspector(width);
                            cx.notify();
                        },
                    ))
                }),
        )
}

fn icon_button(
    cx: &mut Context<Shell>,
    id: &'static str,
    mark: &'static str,
    size: f32,
    tip: String,
    action: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .child(mark)
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            action(shell, window, cx);
        }))
}

/// Centered 240×24 launcher. Ctrl K and a click open the command palette.
fn title_search(
    cx: &mut Context<Shell>,
    input: gpui::Hsla,
    border: gpui::Hsla,
    placeholder: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id("title-search")
        .debug_selector(|| "title-search".to_string())
        .w(px(240.0))
        .h(px(24.0))
        .flex_shrink_0()
        .px(px(8.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .rounded(px(4.0))
        .bg(input)
        .border_1()
        .border_color(border)
        .child(div().text_color(placeholder).child("Run a command…"))
        .child(
            div()
                .text_color(secondary)
                .text_size(px(11.0))
                .child("Ctrl K"),
        )
        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
            shell.open_palette();
            cx.notify();
        }))
}

fn nudge_query(query: Option<&mut QueryUi>, len: usize, delta: i32) {
    let Some(query) = query else {
        return;
    };
    if len == 0 {
        query.selected = 0;
        return;
    }
    let next = query.selected as i32 + delta;
    query.selected = next.clamp(0, len as i32 - 1) as usize;
}

fn theme_extras() -> Vec<ldnddev_theme::ColorField> {
    vec![
        ldnddev_theme::EXTRA_MODAL_HEADER,
        ldnddev_theme::EXTRA_TEXT_DISABLED,
        ldnddev_theme::EXTRA_TEXT_INVERSE,
        ldnddev_theme::EXTRA_SELECTION,
    ]
}

fn theme_editor_from(
    appearance: &Appearance,
    extras: &[ldnddev_theme::ColorField],
) -> ldnddev_theme::ThemeEditor {
    let mut editor = ldnddev_theme::ThemeEditor::new(appearance.picker.palette.clone(), extras);
    editor.save_target = appearance.picker.save_target;
    editor
}

fn theme_row_label(row: &ldnddev_theme::PickerRow) -> String {
    match row {
        ldnddev_theme::PickerRow::Follow { name } => format!("Follow desktop {name}"),
        ldnddev_theme::PickerRow::Theme(theme) => {
            format!("{} {}", theme.name, theme.mode.label())
        }
        ldnddev_theme::PickerRow::Custom => "Custom built-in".to_string(),
    }
}

fn primary_action(
    id: &'static str,
    label: &str,
    outlined: bool,
    accent: gpui::Hsla,
    raised: gpui::Hsla,
    on_accent: gpui::Hsla,
    text_accent: gpui::Hsla,
    height: f32,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(height))
        .px(px(12.0))
        .flex()
        .items_center()
        .rounded(px(4.0))
        .bg(if outlined { raised } else { accent })
        .text_color(if outlined { text_accent } else { on_accent })
        .when(outlined, |row| row.border_1().border_color(accent))
        .child(label.to_string())
}

fn animate_enter(
    el: gpui::Div,
    open: bool,
    motion: Option<(&'static str, u64, f32, u64)>,
) -> gpui::AnyElement {
    let Some((name, ms, slide, generation)) = motion.filter(|_| open) else {
        return el.into_any_element();
    };
    if ms == 0 {
        return el.into_any_element();
    }
    let easing = crate::motion::plan(name, false).easing;
    el.with_animation(
        gpui::ElementId::Name(format!("motion-{generation}").into()),
        Animation::new(std::time::Duration::from_millis(ms))
            .with_easing(move |t| easing.map(|kind| crate::motion::ease(kind, t)).unwrap_or(t)),
        move |this, delta| this.opacity(delta).mt(px(slide * (1.0 - delta))),
    )
    .into_any_element()
}

fn settings_line(line: String, color: gpui::Hsla) -> gpui::Div {
    div()
        .w_full()
        .whitespace_normal()
        .text_color(color)
        .child(line)
}

fn push_shortcut(
    groups: &mut Vec<(&'static str, Vec<crate::shortcuts::Shortcut>)>,
    row: crate::shortcuts::Shortcut,
) {
    if groups
        .last()
        .is_some_and(|(section, _)| *section == row.section)
    {
        groups.last_mut().unwrap().1.push(row);
    } else {
        groups.push((row.section, vec![row]));
    }
}

fn shortcut_column(
    groups: &[(&'static str, Vec<crate::shortcuts::Shortcut>)],
    secondary: gpui::Hsla,
    text: gpui::Hsla,
    border: gpui::Hsla,
    raised: gpui::Hsla,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(SECTION_GAP))
        .child(settings_line(
            "GUI key, then TUI key. F1 opens and closes this panel.".to_string(),
            secondary,
        ))
        .children(groups.iter().map(|(section, rows)| {
            outlined(
                section,
                border,
                raised,
                text,
                div().flex().flex_col().children(
                    rows.iter()
                        .copied()
                        .map(|row| shortcut_row(row, text, secondary)),
                ),
            )
        }))
        .child(settings_line(
            "Letters j k g G h l work only with Vim keys on, and never inside text fields."
                .to_string(),
            secondary,
        ))
}

fn shortcut_row(
    row: crate::shortcuts::Shortcut,
    text: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .h(px(24.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_color(text)
        .child(div().flex_1().min_w(px(0.0)).child(row.action.to_string()))
        .child(row.gui.to_string())
        .child(
            div()
                .w(px(104.0))
                .text_color(secondary)
                .child(row.tui.to_string()),
        )
}

fn shortcut_section(
    secondary: gpui::Hsla,
    text: gpui::Hsla,
    border: gpui::Hsla,
    raised: gpui::Hsla,
) -> gpui::Div {
    let mut groups = Vec::new();
    for row in crate::shortcuts::rows() {
        push_shortcut(&mut groups, *row);
    }
    outlined(
        "Keyboard shortcuts",
        border,
        raised,
        text,
        shortcut_column(&groups, secondary, text, border, raised),
    )
}

fn settings_panel(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    show_fix: bool,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
    text: gpui::Hsla,
    selected: gpui::Hsla,
    error: gpui::Hsla,
    raised: gpui::Hsla,
    inset: f32,
    top: f32,
    bottom: f32,
    scroll: &ScrollHandle,
) -> gpui::Stateful<gpui::Div> {
    let hint = settings_hint(settings);
    div()
        .id("settings-panel")
        .occlude()
        .absolute()
        .top(px(top))
        .right(px(0.0))
        .bottom(px(bottom))
        .w(gpui::relative(0.7))
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(panel)
        .text_color(text)
        .border_l_1()
        .border_color(border)
        .on_click(cx.listener(|_shell, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
        }))
        .child(settings_header(cx, border, secondary))
        .child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_row()
                .overflow_hidden()
                .child(settings_nav_column(
                    cx, settings, border, secondary, selected, text,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(
                            div()
                                .h(px(28.0))
                                .px(px(8.0))
                                .flex()
                                .items_center()
                                .font_weight(FontWeight::BOLD)
                                .bg(raised)
                                .border_b_1()
                                .border_color(border)
                                .child(settings.page.clone()),
                        )
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(4.0))
                                .text_color(secondary)
                                .child(hint),
                        )
                        .child(settings_body(
                            cx, settings, show_fix, secondary, text, selected, error, border,
                            raised, inset, scroll,
                        )),
                ),
        )
}

fn settings_hint(settings: &SettingsDrawer) -> String {
    if settings.query_on {
        return "type to filter    up/down move    Enter    Esc clear".to_string();
    }
    if settings.nav == 0 && settings.colors.is_some() {
        return format!(
            "j/k move    Tab section    y save {}    t target    Esc back",
            settings.save_label
        );
    }
    if settings.nav == 2 {
        return "Tab section    Esc close".to_string();
    }
    if settings.nav == 0 {
        return "j/k move    Enter    / search    Tab section    y save    t target    Esc revert"
            .to_string();
    }
    "j/k move    Enter    / search    Tab section    Esc close".to_string()
}

fn settings_nav_column(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    text: gpui::Hsla,
) -> gpui::Div {
    let query = if settings.query.is_empty() {
        "Search".to_string()
    } else {
        settings.query.clone()
    };
    let mut column = div()
        .w(px(200.0))
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .border_r_1()
        .border_color(border)
        .child(
            div()
                .id("settings-search")
                .h(px(36.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_color(if settings.query_on { text } else { secondary })
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.settings_query_on = true;
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(query),
        );
    for (index, label) in SETTINGS_NAV.iter().enumerate() {
        let on = settings.query.trim().is_empty() && settings.nav as usize == index;
        let nav = index as u8;
        column = column.child(
            div()
                .id(("settings-nav", index))
                .h(px(32.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(on, |row| row.bg(selected))
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.settings_nav = nav;
                    shell.settings_row = 0;
                    shell.settings_query.clear();
                    shell.settings_query_on = false;
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(format!("> {label}")),
        );
    }
    column
}

fn settings_header(
    cx: &mut Context<Shell>,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .flex_shrink_0()
        .h(px(48.0))
        .px(px(16.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .border_b_1()
        .border_color(border)
        .child("Settings")
        .child(div().flex_1())
        .child(div().text_color(secondary).child("F1"))
        .child(
            div()
                .id("settings-close")
                .px(px(8.0))
                .child("Close")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.close_settings();
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
}

/// Theme names are the first children of `settings-scroll` on the Themes page.
const THEME_ROW_LEAD: usize = 0;
const SECTION_GAP: f32 = 12.0;

fn settings_body(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    show_fix: bool,
    secondary: gpui::Hsla,
    text: gpui::Hsla,
    selected: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    raised: gpui::Hsla,
    inset: f32,
    scroll: &ScrollHandle,
) -> gpui::Stateful<gpui::Div> {
    let mut body = div()
        .id("settings-scroll")
        .track_scroll(scroll)
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .p(px(inset));
    if !settings.query.trim().is_empty() {
        let hits = settings_result_labels(settings);
        if hits.is_empty() {
            return body.child(settings_line(
                "(no matching settings)".to_string(),
                secondary,
            ));
        }
        for (index, label) in hits.into_iter().enumerate() {
            let on = index == settings.row;
            body = body.child(
                div()
                    .id(("settings-result", index))
                    .h(px(28.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .when(on, |row| row.bg(selected))
                    .child(label),
            );
        }
        return body;
    }
    if settings.nav == 1 {
        return body
            .child(density_section(
                cx, settings, secondary, selected, border, raised, text,
            ))
            .child(section_gap())
            .child(keys_section(
                cx, settings, secondary, selected, border, raised, text,
            ))
            .child(section_gap())
            .child(motion_section(
                cx, settings, secondary, selected, border, raised, text,
            ));
    }
    if settings.nav == 2 {
        return body.child(shortcut_section(secondary, text, border, raised));
    }
    if let Some(colors) = &settings.colors {
        return body.child(outlined(
            "Colors",
            border,
            raised,
            text,
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(color_editor(cx, colors, selected, error, text))
                .child(appearance_buttons(cx, false, false)),
        ));
    }
    for row in &settings.themes {
        body = body.child(theme_row(cx, row, selected, border));
    }
    body.child(settings_line(
        format!("Source: {} · Status: {}", settings.source, settings.status),
        secondary,
    ))
    .child(theme_actions(
        cx, settings, show_fix, selected, border, secondary,
    ))
}

fn settings_result_labels(settings: &SettingsDrawer) -> Vec<String> {
    let query = settings.query.trim().to_ascii_lowercase();
    let mut hits = Vec::new();
    for row in &settings.themes {
        if row.label.to_ascii_lowercase().contains(&query) {
            hits.push(row.label.clone());
        }
    }
    for label in ["Density", "Vim keys", "Reduced motion"] {
        if label.to_ascii_lowercase().contains(&query) {
            hits.push(label.to_string());
        }
    }
    for row in crate::shortcuts::rows() {
        if row.action.to_ascii_lowercase().contains(&query) {
            hits.push(row.action.to_string());
        }
    }
    hits
}

fn section_gap() -> gpui::Div {
    div().h(px(SECTION_GAP)).w_full()
}

/// One settings box: a header band, then the body, closed by a 1px outline.
fn outlined(
    title: &str,
    border: gpui::Hsla,
    raised: gpui::Hsla,
    text: gpui::Hsla,
    body: gpui::Div,
) -> gpui::Div {
    div()
        .w_full()
        .border_1()
        .border_color(border)
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(28.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .bg(raised)
                .text_color(text)
                .font_weight(FontWeight::BOLD)
                .border_b_1()
                .border_color(border)
                .child(title.to_string()),
        )
        .child(div().p(px(8.0)).child(body))
}

fn theme_row(
    cx: &mut Context<Shell>,
    row: &SettingsThemeRow,
    selected: gpui::Hsla,
    border: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let index = row.index;
    div()
        .id(("settings-theme", index))
        .h(px(28.0))
        .w_full()
        .px(px(8.0))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .border_l_1()
        .border_r_1()
        .border_color(border)
        .cursor_pointer()
        .when(row.selected, |line| line.bg(selected))
        .child(row.label.clone())
        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
            shell.choose_theme(index);
            cx.stop_propagation();
            cx.notify();
        }))
}

fn theme_actions(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    show_fix: bool,
    selected: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(save_target_control(
            cx,
            &settings.save_label,
            selected,
            border,
            secondary,
        ))
        .child(appearance_buttons(cx, true, show_fix))
}

fn hex_field(
    cx: &mut Context<Shell>,
    colors: &SettingsColors,
    text: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let chars: Vec<(usize, char)> = colors.hex_draft.chars().enumerate().collect();
    let len = chars.len();
    let cursor = colors.hex_cursor.min(len);
    let editing = colors.editing_hex;
    div()
        .id("settings-hex")
        .flex()
        .flex_wrap()
        .items_center()
        .text_color(text)
        .child(
            div()
                .id("settings-hex-prefix")
                .cursor_pointer()
                .child("Hex: ")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.place_hex_cursor(0);
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
        .children(chars.into_iter().map(|(index, ch)| {
            let caret = editing && index == cursor;
            div()
                .id(("settings-hex-cell", index))
                .cursor_pointer()
                .when(caret, |cell| cell.font_weight(FontWeight::BOLD))
                .child(ch.to_string())
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.place_hex_cursor(index);
                    cx.stop_propagation();
                    cx.notify();
                }))
        }))
        .child({
            let end = if editing && cursor == len {
                "█".to_string()
            } else {
                " ".to_string()
            };
            div()
                .id(("settings-hex-cell", len))
                .cursor_pointer()
                .child(end)
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.place_hex_cursor(len);
                    cx.stop_propagation();
                    cx.notify();
                }))
        })
        .when(!editing, |row| row.child("  Enter edit"))
}

fn color_editor(
    cx: &mut Context<Shell>,
    colors: &SettingsColors,
    selected: gpui::Hsla,
    error: gpui::Hsla,
    text: gpui::Hsla,
) -> gpui::Div {
    let mid = colors.rows.len().div_ceil(2);
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(16.0))
                .child(color_column(cx, &colors.rows[..mid], selected))
                .child(color_column(cx, &colors.rows[mid..], selected)),
        )
        .child(hex_field(cx, colors, text))
        .when(colors.hex_error.is_some(), |col| {
            col.child(settings_line(
                colors.hex_error.clone().unwrap_or_default(),
                error,
            ))
        })
}

fn color_column(
    cx: &mut Context<Shell>,
    rows: &[SettingsColorRow],
    selected: gpui::Hsla,
) -> gpui::Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .children(rows.iter().map(|row| {
            let index = row.index;
            div()
                .id(("settings-color", index))
                .h(px(28.0))
                .w_full()
                .px(px(8.0))
                .flex()
                .items_center()
                .when(row.selected, |line| line.bg(selected))
                .child(row.label.clone())
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.choose_color_field(index);
                    cx.stop_propagation();
                    cx.notify();
                }))
        }))
}

fn save_target_control(
    cx: &mut Context<Shell>,
    save_label: &str,
    selected: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    let global = save_label.eq_ignore_ascii_case("global");
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().text_color(secondary).child("Save to"))
        .child(
            segment_item("save-global", "Global", global, selected, border).on_click(cx.listener(
                |shell, _: &ClickEvent, _, cx| {
                    pick_save_target(shell, "global");
                    cx.stop_propagation();
                    cx.notify();
                },
            )),
        )
        .child(
            segment_item("save-local", "Local", !global, selected, border).on_click(cx.listener(
                |shell, _: &ClickEvent, _, cx| {
                    pick_save_target(shell, "local");
                    cx.stop_propagation();
                    cx.notify();
                },
            )),
        )
}

fn window_setting_row(label: &str) -> Option<usize> {
    match label {
        "Density" => Some(0),
        "Vim keys" => Some(1),
        "Reduced motion" => Some(2),
        _ => None,
    }
}

fn pick_save_target(shell: &mut Shell, label: &str) {
    let current = shell
        .appearance
        .as_ref()
        .map(|appearance| appearance.picker.save_target.label())
        .unwrap_or("");
    if !current.eq_ignore_ascii_case(label) {
        shell.toggle_save_target();
    }
}

fn density_section(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    border: gpui::Hsla,
    raised: gpui::Hsla,
    text: gpui::Hsla,
) -> gpui::Div {
    let comfortable = settings.density == "Comfortable";
    outlined(
        "Density",
        border,
        raised,
        text,
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(settings_line(
                "Row heights, padding, and type size of every panel. Saved on this machine."
                    .to_string(),
                secondary,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(
                        segment_item(
                            "density-comfortable",
                            "Comfortable",
                            comfortable,
                            selected,
                            border,
                        )
                        .on_click(cx.listener(
                            |shell, _: &ClickEvent, _, cx| {
                                shell.set_density(crate::settings::Density::Comfortable);
                                cx.stop_propagation();
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        segment_item("density-compact", "Compact", !comfortable, selected, border)
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.set_density(crate::settings::Density::Compact);
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    ),
            ),
    )
}

fn keys_section(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    border: gpui::Hsla,
    raised: gpui::Hsla,
    text: gpui::Hsla,
) -> gpui::Div {
    let on = settings.vim_on;
    outlined(
        "Keys",
        border,
        raised,
        text,
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .id("vim-toggle")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(16.0))
                            .px(px(2.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .bg(if on { selected } else { secondary })
                            .when(on, |track| track.justify_end())
                            .child(div().size(px(12.0)).rounded(px(6.0)).bg(gpui::white())),
                    )
                    .child("Vim keys")
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        let on = !shell.settings.vim_keys;
                        shell.set_vim_keys(on);
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
            .child(settings_line(
                "On by default. j / k move, g / G jump to the first or last row, and h / l collapse or expand, in the outline and the page tree.".to_string(),
                secondary,
            )),
    )
}

fn motion_section(
    cx: &mut Context<Shell>,
    settings: &SettingsDrawer,
    secondary: gpui::Hsla,
    selected: gpui::Hsla,
    border: gpui::Hsla,
    raised: gpui::Hsla,
    text: gpui::Hsla,
) -> gpui::Div {
    let on = settings.reduced_motion;
    outlined(
        "Motion",
        border,
        raised,
        text,
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .id("reduced-motion")
                    .debug_selector(|| "reduced-motion".to_string())
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(16.0))
                            .px(px(2.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .bg(if on { selected } else { secondary })
                            .when(on, |track| track.justify_end())
                            .child(div().size(px(12.0)).rounded(px(6.0)).bg(gpui::white())),
                    )
                    .child("Reduced motion")
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        let on = !shell.settings.reduced_motion;
                        shell.set_reduced_motion(on);
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
            .child(settings_line(
                "Stops title scroll and shortens transitions. Saved on this machine.".to_string(),
                secondary,
            )),
    )
}

fn appearance_buttons(cx: &mut Context<Shell>, show_edit: bool, show_fix: bool) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .when(show_edit, |row| {
            row.child(
                Button::new("appearance-edit")
                    .label("Edit colors…")
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        shell.open_color_editor();
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
        })
        .child(
            Button::new("appearance-revert")
                .label("Revert")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.revert_appearance();
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
        .child(
            Button::new("appearance-save")
                .label("Save")
                .primary()
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.save_appearance();
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
        .when(show_fix, |row| {
            row.child(
                Button::new("fix-wcag-settings")
                    .label("Fix in dd_wcag")
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        shell.fix_brand();
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
        })
}

fn segment_item(
    id: &'static str,
    label: &'static str,
    on: bool,
    selected: gpui::Hsla,
    border: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(24.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .rounded(px(4.0))
        .border_1()
        .border_color(border)
        .when(on, |item| item.bg(selected))
        .child(label)
}
fn banner(
    cx: &mut Context<Shell>,
    err: &str,
    error: gpui::Hsla,
    fill: gpui::Hsla,
    secondary: gpui::Hsla,
    border: gpui::Hsla,
) -> gpui::Div {
    div()
        .px(px(16.0))
        .py(px(8.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .bg(fill)
        .border_l_2()
        .border_color(error)
        .border_b_1()
        .child(div().text_color(error).child("Autosave failed"))
        .child(div().text_color(secondary).child(err.to_string()))
        .child(
            Button::new("save-as")
                .label("Save as…")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.request_save_as();
                    shell.portal_save_as(cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new("retry-save")
                .label("Retry")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.retry_save();
                    cx.notify();
                })),
        )
        .border_color(border)
}

fn conflict_banner(cx: &mut Context<Shell>, panel: gpui::Hsla, secondary: gpui::Hsla) -> gpui::Div {
    div()
        .px(px(16.0))
        .py(px(8.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .bg(panel)
        .child(
            div()
                .text_color(secondary)
                .child("Changed on disk. Not overwritten. Reload, or keep yours."),
        )
        .child(
            Button::new("reload-disk")
                .label("Reload")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.reload_from_disk();
                    cx.notify();
                })),
        )
        .child(
            Button::new("keep-mine")
                .label("Keep mine")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.keep_mine();
                    cx.notify();
                })),
        )
}

fn info_banner(
    cx: &mut Context<Shell>,
    text: String,
    info: gpui::Hsla,
    fill: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .px(px(16.0))
        .py(px(8.0))
        .flex()
        .gap(px(12.0))
        .bg(fill)
        .border_l_2()
        .border_color(info)
        .child(div().text_color(secondary).child(text))
        .child(
            Button::new("restore-checkpoint")
                .label("Restore checkpoint…")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.open_restore();
                    cx.notify();
                })),
        )
        .child(
            Button::new("keep-current")
                .label("Keep current")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.dismiss_backup();
                    cx.notify();
                })),
        )
}

fn welcome_card(
    cx: &mut Context<Shell>,
    rows: &[WelcomeRow],
    selected: usize,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
) -> gpui::Div {
    div().flex().flex_1().items_center().justify_center().child(
        div()
            .w(px(680.0))
            .p(px(8.0))
            .bg(panel)
            .border_1()
            .border_color(border)
            .rounded(px(8.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().text_size(px(16.0)).child("Welcome"))
            .child(div().text_color(secondary).child("dd_siteforge"))
            .child(div().text_color(placeholder).child("Type a path"))
            .children(rows.iter().enumerate().map(|(index, row)| {
                let label = row.label.clone();
                div()
                    .id(("welcome", index))
                    .px(px(8.0))
                    .py(px(4.0))
                    .child(if index == selected {
                        format!("> {label}")
                    } else {
                        label
                    })
                    .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                        shell.welcome_index = index;
                        shell.activate_welcome();
                        if shell.awaiting_choose {
                            shell.portal_choose(cx);
                        }
                        cx.notify();
                    }))
            }))
            .child(
                div()
                    .text_color(placeholder)
                    .child("↑↓ select · Enter open · Esc quit"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("open-file")
                            .label("Open…")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.request_choose_file();
                                shell.portal_choose(cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("new-site")
                            .label("New site…")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.open_new_site(None);
                                cx.notify();
                            })),
                    ),
            ),
    )
}

fn load_error_view(
    cx: &mut Context<Shell>,
    folder: &str,
    message: &str,
    backup: bool,
    error: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div().flex().flex_1().items_center().justify_center().child(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .child(format!("Couldn't load {folder}")),
            )
            .child(div().text_color(error).child(message.to_string()))
            .child(
                div()
                    .text_color(secondary)
                    .child(format!("{folder}/site.json · the file was not changed")),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("retry-load")
                            .label("Retry")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.retry_load();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("choose-file")
                            .label("Choose file…")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.request_choose_file();
                                shell.portal_choose(cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("reveal")
                            .label("Reveal in folder")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.reveal_in_folder();
                                if let Some(path) = shell.revealed.clone() {
                                    cx.reveal_path(&path);
                                }
                                cx.notify();
                            })),
                    )
                    .when(backup, |row| {
                        row.child(Button::new("open-backup").label("Open backup").on_click(
                            cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.open_restore();
                                cx.notify();
                            }),
                        ))
                    }),
            ),
    )
}

#[cfg(test)]
fn push_face_lines(lines: &mut Vec<String>, face: &BlueprintFace) {
    if !face.image.is_empty() {
        lines.push(format!("face:image:{}", face.image));
    }
    if !face.title.is_empty() {
        lines.push(format!("face:title:{}", face.title));
    }
    if !face.subtitle.is_empty() {
        lines.push(format!("face:subtitle:{}", face.subtitle));
    }
    if !face.copy.is_empty() {
        lines.push(format!("face:copy:{}", face.copy));
    }
    for link in &face.links {
        lines.push(format!("face:link:{link}"));
    }
}

fn editor_body(
    cx: &mut Context<Shell>,
    sidebar: Option<(Vec<SideRow>, String)>,
    outline: Option<Vec<OutlineRow>>,
    view: Option<InspectorView>,
    caption: Option<(String, String)>,
    filter: String,
    sidebar_index: usize,
    outline_index: usize,
    outline_width: f32,
    selected_target: &Target,
    sidebar_on: bool,
    inspector_on: bool,
    active_tab: Option<InspTab>,
    editing: Option<(String, usize)>,
    panel: gpui::Hsla,
    base: gpui::Hsla,
    raised: gpui::Hsla,
    input: gpui::Hsla,
    selected: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
    text: gpui::Hsla,
    issues: IssuesPane,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    issues_h: f32,
    title_scroll: TitleScroll,
    family: gpui::SharedString,
    enum_open: Option<String>,
    site_json: Option<PathBuf>,
    text_selection: Option<(usize, usize)>,
    page_slugs: Vec<String>,
    image_drop: Option<String>,
    page_open: Option<String>,
    grow_sidebar: bool,
    sidebar_slot: f32,
    inspector_slot: f32,
) -> gpui::Div {
    let rows = sidebar.clone().map(|(rows, _)| rows).unwrap_or_default();
    let count = sidebar.clone().map(|(_, count)| count).unwrap_or_default();
    let outline = outline.unwrap_or_default();
    let (heading, cap) = caption.unwrap_or_default();
    let workspace = div()
        .relative()
        .flex()
        .flex_1()
        .overflow_hidden()
        .child(outline_view(
            cx,
            &heading,
            &cap,
            &outline,
            outline_index,
            outline_width,
            selected_target,
            base,
            raised,
            panel,
            selected,
            secondary,
            placeholder,
            border,
            border_card,
            border_active,
            accent,
            error,
            metrics,
            keyboard,
            focus,
            site_json.as_deref(),
        ))
        .when(inspector_on, |body| {
            body.child(div().w(px(inspector_slot)).h_full().flex_shrink_0())
                .child(
                    inspector_view(
                        cx,
                        view.as_ref(),
                        active_tab,
                        editing.as_ref(),
                        panel,
                        input,
                        secondary,
                        placeholder,
                        error,
                        border,
                        text,
                        metrics,
                        keyboard,
                        focus,
                        &family,
                        enum_open.as_deref(),
                        text_selection,
                        &page_slugs,
                        site_json.as_deref(),
                        image_drop.as_deref(),
                        page_open.as_deref(),
                        selected_target,
                    )
                    .occlude()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0)),
                )
        });
    div()
        .relative()
        .flex()
        .flex_1()
        .overflow_hidden()
        .when(sidebar_on, |body| {
            body.child(div().w(px(sidebar_slot)).h_full().flex_shrink_0())
        })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .h_full()
                .overflow_hidden()
                .child(workspace)
                .when(issues.open, |col| {
                    col.child(issues_drawer(
                        cx, &issues, panel, secondary, error, accent, border, selected, issues_h,
                    ))
                }),
        )
        // The slot above keeps the resting width. The painted sidebar is wider
        // when focused and covers the outline edge instead of shrinking it.
        .when(sidebar_on, |body| {
            body.child(
                sidebar_view(
                    cx,
                    &rows,
                    &count,
                    &filter,
                    sidebar_index,
                    panel,
                    selected,
                    secondary,
                    border,
                    accent,
                    metrics,
                    keyboard,
                    focus,
                    title_scroll,
                    grow_sidebar,
                )
                .occlude()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .bottom(px(0.0)),
            )
        })
}

fn issues_drawer(
    cx: &mut Context<Shell>,
    issues: &IssuesPane,
    panel: gpui::Hsla,
    secondary: gpui::Hsla,
    error: gpui::Hsla,
    accent: gpui::Hsla,
    border: gpui::Hsla,
    selected: gpui::Hsla,
    height: f32,
) -> gpui::Div {
    let health_count = issues.health_items.iter().filter(|item| !item.ok).count();
    div()
        .h(px(height))
        .w_full()
        .bg(panel)
        .border_t_1()
        .border_color(border)
        .child(
            div()
                .id("issues-resize")
                .h(px(6.0))
                .w_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|shell, event: &MouseDownEvent, _, cx| {
                        if event.click_count >= 2 {
                            shell.issues_handle_click(event.click_count);
                        } else {
                            shell.issues_drag =
                                Some((f32::from(event.position.y), shell.issues_height));
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                    if let Some((origin_y, origin_h)) = shell.issues_drag {
                        let y = f32::from(event.position.y);
                        shell.set_issues_height(origin_h + (origin_y - y));
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|shell, _: &MouseUpEvent, _, cx| {
                        shell.issues_drag = None;
                        cx.notify();
                    }),
                ),
        )
        .flex()
        .flex_col()
        .p(px(8.0))
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Button::new("issues-validation")
                        .label(format!("Validation {}", issues.validation.len()))
                        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                            shell.issues_health = false;
                            shell.issues_index = 0;
                            shell.refresh_validation();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("issues-health")
                        .label(format!("Page health · {} {health_count}", issues.page))
                        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                            shell.open_health();
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .child(div().text_color(secondary).child(if issues.health {
                    "F4 re-check"
                } else {
                    "F3 re-validate"
                }))
                .child(
                    Button::new("issues-close")
                        .label("Close")
                        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                            shell.issues_open = false;
                            shell.issues_keys = false;
                            cx.notify();
                        })),
                ),
        )
        .child(if issues.health {
            let rows = issues.health_items.clone();
            div()
                .flex()
                .flex_col()
                .children(rows.iter().enumerate().map(|(index, item)| {
                    let mark = if item.ok { "OK" } else { "!!" };
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .when(index == issues.index, |row| row.bg(selected))
                        .text_color(if item.ok { secondary } else { error })
                        .child(format!("{mark}  {}", item.message))
                }))
        } else if issues.validation.is_empty() {
            div().text_color(accent).child("No validation errors.")
        } else {
            let rows = issues.validation.clone();
            div()
                .flex()
                .flex_col()
                .children(rows.iter().enumerate().map(|(index, issue)| {
                    let go = issue.target.is_some();
                    let show_go =
                        go_to_field_visible(go, index == issues.index, issues.hover == Some(index));
                    div()
                        .id(gpui::ElementId::Name(format!("issue-{index}").into()))
                        .px(px(8.0))
                        .py(px(4.0))
                        .when(index == issues.index, |row| row.bg(selected))
                        .child(format!("{}. {}", index + 1, issue.message))
                        .when(show_go, |row| {
                            row.child(div().text_color(secondary).child("Go to field"))
                        })
                        .on_hover(cx.listener(move |shell, hovering: &bool, _, cx| {
                            if *hovering {
                                shell.issues_hover = Some(index);
                            } else if shell.issues_hover == Some(index) {
                                shell.issues_hover = None;
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                            shell.issues_index = index;
                            shell.jump_to_issue(index);
                            cx.notify();
                        }))
                }))
        })
}

fn path_sheet_view(
    cx: &mut Context<Shell>,
    preview: bool,
    path: &str,
    error: Option<&str>,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
    error_color: gpui::Hsla,
    outlined: bool,
    accent: gpui::Hsla,
    raised: gpui::Hsla,
    on_accent: gpui::Hsla,
    text_accent: gpui::Hsla,
    button_h: f32,
) -> gpui::Div {
    let title = if preview {
        "Preview — output directory"
    } else {
        "Export — output directory"
    };
    let hint = if preview {
        "Enter or Ctrl+S: preview  |  Esc: cancel"
    } else {
        "Enter or Ctrl+S: export  |  Esc: cancel"
    };
    let primary = if preview { "Build preview" } else { "Export" };
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("output-folder")
                .w(px(440.0))
                .p(px(16.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().child(title))
                .child(div().child("Path (relative to site JSON)"))
                .child(div().child(path.to_string()))
                .when(error.is_some(), |col| {
                    col.child(
                        div()
                            .text_color(error_color)
                            .child(error.unwrap_or_default().to_string()),
                    )
                })
                .child(div().text_color(secondary).child(hint))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("path-cancel")
                                .label("Cancel")
                                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                                    shell.key_path_sheet("escape");
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("path-choose")
                                .label("Choose…")
                                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                    shell.portal_export_folder(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            primary_action(
                                "path-go",
                                primary,
                                outlined,
                                accent,
                                raised,
                                on_accent,
                                text_accent,
                                button_h,
                            )
                            .on_click(cx.listener(
                                move |shell, _: &ClickEvent, _, cx| {
                                    shell.key_path_sheet("enter");
                                    shell.settle_companion(cx);
                                    cx.notify();
                                },
                            )),
                        ),
                ),
        )
}

fn export_done_view(
    cx: &mut Context<Shell>,
    done: publish::ExportDone,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
    scrim: gpui::Hsla,
) -> gpui::Div {
    let count = done.broken_links.len();
    let broken = format!("{count} broken link{}", if count == 1 { "" } else { "s" });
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
                shell.export_done = None;
                shell.refocus(window, cx);
                cx.notify();
            }),
        )
        .child(
            div()
                .id("export-done")
                .debug_selector(|| "export-done".to_string())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                })
                .w(px(440.0))
                .max_h(px(520.0))
                .p(px(16.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .rounded(px(6.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().child("Website exported"))
                .child(div().child(format!("{} pages written", done.pages_written)))
                .child(div().child(format!("{} images", done.images_copied)))
                .child(div().child(format!("{} obsolete removed", done.obsolete_removed)))
                .child(div().child(broken))
                .when(done.wrote_404, |col| {
                    col.child(div().child("wrote 404.html"))
                })
                .child(
                    div()
                        .text_color(secondary)
                        .child(format!("Output {}", done.display)),
                )
                .children(
                    done.broken_links
                        .iter()
                        .take(8)
                        .map(|link| div().text_color(secondary).child(format!("broken:{link}"))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("export-open-folder")
                                .label("Open folder")
                                .debug_selector(|| "export-open-folder".to_string())
                                .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                    shell.reveal_export(cx);
                                    shell.refocus(window, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("export-preview")
                                .label("Preview")
                                .debug_selector(|| "export-preview".to_string())
                                .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                    shell.export_done = None;
                                    shell.begin_preview();
                                    shell.settle_companion(cx);
                                    shell.refocus(window, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("export-done-close")
                                .label("Close")
                                .debug_selector(|| "export-done-close".to_string())
                                .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                    shell.export_done = None;
                                    shell.refocus(window, cx);
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

fn export_failure_view(
    cx: &mut Context<Shell>,
    detail: String,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("export-failed")
                .w(px(440.0))
                .p(px(16.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().child("Export failed"))
                .child(div().text_color(secondary).child(detail))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("export-close")
                                .label("Close")
                                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                    shell.export_failure = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("export-retry")
                                .label("Retry")
                                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                    shell.export_failure = None;
                                    shell.begin_export();
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

fn page_action(
    cx: &mut Context<Shell>,
    id: &'static str,
    label: &'static str,
    action: fn(&mut Shell),
) -> impl IntoElement {
    Button::new(id)
        .label(label)
        .debug_selector(move || id.to_string())
        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
            shell.note_pointer();
            action(shell);
            cx.notify();
        }))
}

fn delete_page_heading(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        "Delete this page?".to_string()
    } else {
        format!("Delete page \"{trimmed}\"?")
    }
}

fn sidebar_row(
    cx: &mut Context<Shell>,
    index: usize,
    row: &SideRow,
    selected: bool,
    selected_bg: gpui::Hsla,
    accent: gpui::Hsla,
    keyboard: bool,
    focus: gpui::Hsla,
    metrics: crate::density::Metrics,
    scroll: &TitleScroll,
    wrap_selected: bool,
) -> gpui::Stateful<gpui::Div> {
    let clip = crate::overflow::sidebar_row_layout(
        &row.label,
        row.depth,
        &row.badges,
        matches!(row.target, SideTarget::Page(_)),
        metrics,
    );
    let is_page = matches!(row.target, SideTarget::Page(_));
    let grow = wrap_selected && selected && clip.truncated;
    let row_height = if grow { metrics.row * 2.0 } else { clip.height };
    let scrolls =
        !grow && crate::overflow::sidebar_scrolls(is_page, clip.truncated, scroll.reduced_motion);
    let hovering = scroll.index == Some(index);
    let phase = if scrolls {
        crate::overflow::scroll_phase(
            hovering,
            scroll.elapsed_ms,
            clip.travel_px,
            scroll.reduced_motion,
        )
    } else {
        crate::overflow::ScrollPhase::Rest
    };
    let label = row.label.clone();
    let shown = clip.shown.clone();
    let tip = clip.tooltip.clone();
    let travel = clip.travel_px;
    let title = if grow {
        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .overflow_hidden()
            .whitespace_normal()
            .child(label.clone())
            .into_any_element()
    } else if matches!(phase, crate::overflow::ScrollPhase::Rest) {
        div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .truncate()
            .child(shown)
            .into_any_element()
    } else {
        let cycle = crate::overflow::cycle_ms(travel).max(1);
        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .overflow_hidden()
            .child(div().whitespace_nowrap().child(label).with_animation(
                ("side-scroll", index),
                Animation::new(std::time::Duration::from_millis(cycle)).repeat(),
                move |el, delta| el.ml(px(-crate::overflow::offset_at_delta(delta, travel))),
            ))
            .into_any_element()
    };
    let badges = row.badges.clone();
    let disclosure = if row.expandable {
        let mark = if row.expanded { "▾" } else { "▸" };
        Some(
            div()
                .id(("side-toggle", index))
                .w(px(metrics.tree_indent))
                .flex_shrink_0()
                .child(mark)
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.note_pointer();
                    shell.toggle_sidebar_row(index);
                    cx.notify();
                }))
                .into_any_element(),
        )
    } else if matches!(row.target, SideTarget::Page(_)) {
        Some(
            div()
                .w(px(metrics.tree_indent))
                .flex_shrink_0()
                .into_any_element(),
        )
    } else {
        None
    };
    div()
        .id(("side", index))
        .h(px(row_height))
        .overflow_hidden()
        .flex()
        .when(grow, |row| row.items_start())
        .when(!grow, |row| row.items_center())
        .pl(px(
            metrics.tree_indent * row.depth as f32 + crate::overflow::ROW_PAD_LEFT
        ))
        .pr(px(crate::overflow::ROW_PAD_RIGHT))
        .when(selected, |row| {
            row.bg(selected_bg).border_l_2().border_color(accent)
        })
        .when(selected && keyboard, |row| {
            row.border_2().border_color(focus)
        })
        .children(disclosure)
        .child(title)
        .children(badges.into_iter().map(|badge| {
            div()
                .ml(px(crate::overflow::BADGE_GAP))
                .px(px(crate::overflow::BADGE_PAD_X / 2.0))
                .flex_shrink_0()
                .child(badge)
        }))
        .when_some(tip, |row, tip| {
            row.tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
        })
        .when(scrolls, |row| {
            row.on_hover(cx.listener(move |shell, hovering: &bool, _, cx| {
                if *hovering {
                    shell.arm_title_scroll(index, cx);
                } else {
                    shell.clear_title_scroll();
                    cx.notify();
                }
            }))
        })
        .on_click(cx.listener(move |shell, event: &ClickEvent, _, cx| {
            shell.note_pointer();
            shell.select_sidebar(index);
            if event.click_count() >= 2 {
                shell.begin_rename();
            }
            cx.notify();
        }))
}

fn sidebar_view(
    cx: &mut Context<Shell>,
    rows: &[SideRow],
    count: &str,
    filter: &str,
    selected: usize,
    panel: gpui::Hsla,
    selected_bg: gpui::Hsla,
    secondary: gpui::Hsla,
    border: gpui::Hsla,
    accent: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    scroll: TitleScroll,
    grow_selected: bool,
) -> gpui::Div {
    div()
        .w(px(metrics.sidebar_width))
        .h_full()
        .bg(panel)
        .border_r_1()
        .border_color(border)
        .flex()
        .flex_col()
        .child(
            div()
                .p(px(metrics.sidebar_search))
                .child(if filter.is_empty() {
                    "Filter pages…".to_string()
                } else {
                    filter.to_string()
                }),
        )
        .child(
            div()
                .px(px(12.0))
                .text_color(secondary)
                .child(format!("PAGES {count}")),
        )
        .child(
            div()
                .px(px(12.0))
                .pb(px(4.0))
                .flex()
                .gap(px(8.0))
                .child(page_action(cx, "page-new", "New", Shell::open_template))
                .child(page_action(
                    cx,
                    "page-rename",
                    "Rename",
                    Shell::begin_rename,
                ))
                .child(page_action(
                    cx,
                    "page-delete",
                    "Delete",
                    Shell::ask_delete_page,
                )),
        )
        .child(
            div()
                .id("sidebar-rows")
                .flex_1()
                .overflow_y_scroll()
                .children(rows.iter().enumerate().map(|(index, row)| {
                    sidebar_row(
                        cx,
                        index,
                        row,
                        index == selected,
                        selected_bg,
                        accent,
                        keyboard,
                        focus,
                        metrics,
                        &scroll,
                        grow_selected,
                    )
                })),
        )
}

fn outline_view(
    cx: &mut Context<Shell>,
    heading: &str,
    caption: &str,
    rows: &[OutlineRow],
    selected: usize,
    outline_width: f32,
    selected_target: &Target,
    base: gpui::Hsla,
    raised: gpui::Hsla,
    panel: gpui::Hsla,
    selected_bg: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Div {
    let blocks = outline_blocks(rows);
    div()
        .flex_1()
        .h_full()
        .bg(base)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px(px(metrics.pad_x))
                .py(px(metrics.pad_y))
                .border_b_1()
                .border_color(border)
                .child(heading.to_string())
                .child(div().text_color(secondary).child(caption.to_string())),
        )
        .child(
            div()
                .flex_1()
                .id("outline-rows")
                .overflow_y_scroll()
                .px(px(metrics.pad_x))
                .py(px(metrics.pad_y))
                .flex()
                .flex_col()
                .gap(px(metrics.outline_gap))
                .children(blocks.into_iter().map(|block| {
                    paint_outline_block(
                        cx,
                        &block,
                        rows,
                        selected,
                        outline_width,
                        selected_target,
                        raised,
                        panel,
                        selected_bg,
                        secondary,
                        placeholder,
                        border,
                        border_card,
                        border_active,
                        accent,
                        error,
                        metrics,
                        keyboard,
                        focus,
                        site_json,
                    )
                }))
                .when(rows.is_empty(), |col| {
                    col.child(div().text_color(secondary).child("No nodes on this page."))
                }),
        )
}

fn paint_outline_block(
    cx: &mut Context<Shell>,
    block: &OutlineBlock,
    rows: &[OutlineRow],
    selected: usize,
    outline_width: f32,
    selected_target: &Target,
    raised: gpui::Hsla,
    panel: gpui::Hsla,
    selected_bg: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::AnyElement {
    match block {
        OutlineBlock::Row(index) => outline_block_row(
            cx,
            rows,
            *index,
            selected,
            outline_width,
            selected_target,
            raised,
            panel,
            selected_bg,
            secondary,
            placeholder,
            border,
            border_card,
            border_active,
            accent,
            error,
            metrics,
            keyboard,
            focus,
            site_json,
        )
        .into_any_element(),
        OutlineBlock::Cards(visual) => card_grid(
            cx,
            rows,
            visual,
            selected,
            selected_bg,
            raised,
            secondary,
            border,
            accent,
            error,
            metrics,
            keyboard,
            focus,
            site_json,
        )
        .into_any_element(),
        OutlineBlock::Section { header, columns } => section_frame(
            cx,
            rows,
            *header,
            columns,
            selected,
            outline_width,
            selected_target,
            raised,
            panel,
            selected_bg,
            secondary,
            placeholder,
            border,
            border_card,
            border_active,
            accent,
            error,
            metrics,
            keyboard,
            focus,
            site_json,
        )
        .into_any_element(),
    }
}

fn column_count_label(count: usize) -> String {
    if count == 1 {
        "1 column".to_string()
    } else {
        format!("{count} columns")
    }
}

fn section_frame(
    cx: &mut Context<Shell>,
    rows: &[OutlineRow],
    header: usize,
    columns: &[crate::present::SectionColumnBlock],
    selected: usize,
    outline_width: f32,
    selected_target: &Target,
    raised: gpui::Hsla,
    panel: gpui::Hsla,
    selected_bg: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Stateful<gpui::Div> {
    let row = &rows[header];
    let node = match row.target {
        Target::Section(node) => node,
        _ => 0,
    };
    let collapsed = row.collapsed;
    let picked = header == selected;
    let label = row.label.clone();
    let count = column_count_label(columns.len());
    let mark = if collapsed { "▸" } else { "▾" };
    let tip = if collapsed {
        "Expand section"
    } else {
        "Collapse section"
    };
    let stack = section_columns_stack(columns, rows, outline_width);
    div()
        .id(("section-frame", header))
        .w_full()
        .flex()
        .flex_col()
        .gap(px(metrics.outline_gap))
        .p(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(if picked && !keyboard {
            accent
        } else if picked {
            focus
        } else {
            border
        })
        .child(
            div()
                .id(("outline", header))
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(label)
                .child(div().text_color(secondary).child(count))
                .child(div().flex_1())
                .child(
                    div()
                        .id(("section-toggle", header))
                        .w(px(24.0))
                        .h(px(24.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mark)
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(tip).build(window, cx)
                        })
                        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                            shell.note_pointer();
                            shell.select_outline(header);
                            shell.toggle_section(node);
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.note_pointer();
                    shell.select_outline(header);
                    cx.notify();
                })),
        )
        .when(!collapsed, |frame| {
            frame.child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(metrics.outline_gap))
                    .when(!stack, |band| band.flex_row())
                    .when(stack, |band| band.flex_col())
                    .children(columns.iter().map(|column| {
                        column_frame(
                            cx,
                            rows,
                            column,
                            stack,
                            selected,
                            outline_width,
                            selected_target,
                            raised,
                            panel,
                            selected_bg,
                            secondary,
                            placeholder,
                            border,
                            border_card,
                            border_active,
                            accent,
                            error,
                            metrics,
                            keyboard,
                            focus,
                            site_json,
                        )
                    })),
            )
        })
}

fn section_columns_stack(
    columns: &[crate::present::SectionColumnBlock],
    rows: &[OutlineRow],
    outline_width: f32,
) -> bool {
    if columns.len() <= 1 || outline_width <= 0.0 {
        return false;
    }
    let parts: Vec<u32> = columns
        .iter()
        .map(|column| width_share(&rows[column.header].detail).0)
        .collect();
    let whole: u32 = parts.iter().copied().sum();
    if whole == 0 {
        return true;
    }
    parts
        .iter()
        .any(|part| outline_width * (*part as f32) / (whole as f32) < NARROW_COLUMN_MIN)
}

fn column_frame(
    cx: &mut Context<Shell>,
    rows: &[OutlineRow],
    column: &crate::present::SectionColumnBlock,
    stack: bool,
    selected: usize,
    outline_width: f32,
    selected_target: &Target,
    raised: gpui::Hsla,
    panel: gpui::Hsla,
    selected_bg: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Stateful<gpui::Div> {
    let header = column.header;
    let row = &rows[header];
    let (parts, _, _) = width_share(&row.detail);
    let picked = header == selected;
    let label = row.label.clone();
    let detail = row.detail.clone();
    div()
        .id(("column-frame", header))
        .when(!stack, |card| {
            card.flex_grow(parts as f32)
                .flex_basis(px(0.0))
                .min_w(px(0.0))
        })
        .when(stack, |card| card.w_full())
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(metrics.outline_gap))
        .rounded(px(6.0))
        .border_1()
        .border_color(if picked && !keyboard {
            accent
        } else if picked {
            focus
        } else {
            border
        })
        .bg(if picked { selected_bg } else { raised })
        .child(
            div()
                .id(("outline", header))
                .w_full()
                .child(label)
                .when(!detail.is_empty(), |col| {
                    col.child(div().text_color(secondary).child(detail))
                })
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.note_pointer();
                    shell.select_outline(header);
                    cx.notify();
                })),
        )
        .children(column.body.iter().map(|block| {
            paint_outline_block(
                cx,
                block,
                rows,
                selected,
                outline_width,
                selected_target,
                raised,
                panel,
                selected_bg,
                secondary,
                placeholder,
                border,
                border_card,
                border_active,
                accent,
                error,
                metrics,
                keyboard,
                focus,
                site_json,
            )
        }))
}

fn outline_block_row(
    cx: &mut Context<Shell>,
    rows: &[OutlineRow],
    index: usize,
    selected: usize,
    outline_width: f32,
    selected_target: &Target,
    raised: gpui::Hsla,
    panel: gpui::Hsla,
    selected_bg: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Stateful<gpui::Div> {
    let row = &rows[index];
    let grid = column_grid(
        cx,
        row,
        outline_width,
        selected_target,
        panel,
        raised,
        secondary,
        placeholder,
        border,
        border_card,
        border_active,
    );
    let drag_target = row.target.clone();
    let drag_target_up = drag_target.clone();
    let show_detail = !row.detail.is_empty() && row.detail != row.face.title;
    let label = row.label.clone();
    let detail = row.detail.clone();
    let issues = row.issues;
    let bare = row.columns.is_empty();
    let face = face_nodes(
        &row.face, site_json, secondary, accent, metrics, 160.0, false,
    );
    div()
        .id(("outline", index))
        .w_full()
        .when(bare, |card| {
            card.p(px(12.0))
                .bg(if index == selected {
                    selected_bg
                } else {
                    raised
                })
                .border_1()
                .border_color(if index == selected && !keyboard {
                    accent
                } else if index == selected {
                    focus
                } else {
                    border
                })
        })
        .child(label)
        .when(show_detail, |card| {
            card.child(div().text_color(secondary).child(detail))
        })
        .when(issues > 0, |card| {
            card.child(div().text_color(error).child(format!(
                "{} issue{}",
                issues,
                if issues == 1 { "" } else { "s" }
            )))
        })
        .when(grid.is_some(), |card| card.child(grid.unwrap()))
        .children(face)
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |shell, _, _, _| {
                shell.note_pointer();
                shell.drag_arm = Some(drag_target.clone());
            }),
        )
        .on_mouse_up(
            gpui::MouseButton::Left,
            cx.listener(move |shell, _, _, cx| {
                shell.finish_row_drag(drag_target_up.clone());
                cx.notify();
            }),
        )
        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
            shell.select_outline(index);
            cx.notify();
        }))
}

fn card_grid(
    cx: &mut Context<Shell>,
    rows: &[OutlineRow],
    visual: &[Vec<usize>],
    selected: usize,
    selected_bg: gpui::Hsla,
    raised: gpui::Hsla,
    secondary: gpui::Hsla,
    border: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Stateful<gpui::Div> {
    let anchor = visual
        .first()
        .and_then(|group| group.first().copied())
        .unwrap_or(0);
    div()
        .id(("card-grid", anchor))
        .w_full()
        .flex()
        .flex_col()
        .gap(px(metrics.outline_gap))
        .children(visual.iter().map(|group| {
            card_visual_row(
                cx,
                rows,
                group,
                selected,
                selected_bg,
                raised,
                secondary,
                border,
                accent,
                error,
                metrics,
                keyboard,
                focus,
                site_json,
            )
        }))
}

fn card_visual_row(
    cx: &mut Context<Shell>,
    rows: &[OutlineRow],
    group: &[usize],
    selected: usize,
    selected_bg: gpui::Hsla,
    raised: gpui::Hsla,
    secondary: gpui::Hsla,
    border: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Div {
    let weights: Vec<(usize, f32)> = group
        .iter()
        .filter_map(|index| {
            let span = rows.get(*index)?.card_span.unwrap_or((1, 1));
            Some((*index, span_weight(span)))
        })
        .collect();
    let used: f32 = weights.iter().map(|(_, weight)| *weight).sum();
    // A short row keeps each card at its fraction. One 8/24 card stays a third wide.
    let remain = (1.0 - used).max(0.0);
    div()
        .w_full()
        .flex()
        .flex_row()
        .gap(px(metrics.outline_gap))
        .children(weights.into_iter().map(|(index, weight)| {
            card_face(
                cx,
                rows,
                index,
                weight,
                selected,
                selected_bg,
                raised,
                secondary,
                border,
                accent,
                error,
                metrics,
                keyboard,
                focus,
                site_json,
            )
        }))
        .when(remain > 0.02, |row| {
            row.child(div().flex_grow(remain).flex_basis(px(0.0)).min_w(px(0.0)))
        })
}

fn span_weight((parts, whole): (u32, u32)) -> f32 {
    parts as f32 / whole.max(1) as f32
}

fn card_face(
    cx: &mut Context<Shell>,
    rows: &[OutlineRow],
    index: usize,
    weight: f32,
    selected: usize,
    selected_bg: gpui::Hsla,
    raised: gpui::Hsla,
    secondary: gpui::Hsla,
    border: gpui::Hsla,
    accent: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    site_json: Option<&Path>,
) -> gpui::Stateful<gpui::Div> {
    let row = &rows[index];
    let issues = row.issues;
    let face = face_nodes(
        &row.face, site_json, secondary, accent, metrics, 112.0, true,
    );
    let picked = index == selected;
    div()
        .id(("card-face", index))
        .flex_grow(weight)
        .flex_basis(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .p(px(8.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .bg(if picked { selected_bg } else { raised })
        .rounded(px(6.0))
        .border_1()
        .border_color(if picked && !keyboard {
            accent
        } else if picked {
            focus
        } else {
            border
        })
        .children(face)
        .when(issues > 0, |card| {
            card.child(div().text_color(error).child(format!(
                "{} issue{}",
                issues,
                if issues == 1 { "" } else { "s" }
            )))
        })
        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
            shell.note_pointer();
            shell.select_outline(index);
            cx.notify();
        }))
}

fn image_caption(url: &str) -> String {
    let trimmed = url.trim();
    let segment = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    if segment.contains('.') {
        return segment.to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() > 48 {
        let mut out: String = chars.into_iter().take(45).collect();
        out.push_str("...");
        return out;
    }
    trimmed.to_string()
}

fn face_nodes(
    face: &BlueprintFace,
    site_json: Option<&Path>,
    secondary: gpui::Hsla,
    accent: gpui::Hsla,
    metrics: crate::density::Metrics,
    image_h: f32,
    untitled_when_blank: bool,
) -> Vec<gpui::AnyElement> {
    let mut nodes = Vec::new();
    if !face.image.is_empty() {
        if let Some(path) = site_json.and_then(|site| blueprint_image_file(site, &face.image)) {
            nodes.push(
                gpui::img(path)
                    .w_full()
                    .h(px(image_h))
                    .object_fit(gpui::ObjectFit::Cover)
                    .rounded(px(4.0))
                    .with_fallback(|| div().child("Image").into_any_element())
                    .into_any_element(),
            );
        } else {
            nodes.push(
                div()
                    .text_color(secondary)
                    .whitespace_normal()
                    .child(image_caption(&face.image))
                    .into_any_element(),
            );
        }
    }
    let title = if face.title.is_empty() && untitled_when_blank {
        "(untitled)".to_string()
    } else {
        face.title.clone()
    };
    if !title.is_empty() {
        nodes.push(div().whitespace_normal().child(title).into_any_element());
    }
    if !face.subtitle.is_empty() {
        nodes.push(
            div()
                .text_color(secondary)
                .whitespace_normal()
                .child(face.subtitle.clone())
                .into_any_element(),
        );
    }
    if !face.copy.is_empty() {
        nodes.push(
            div()
                .text_color(secondary)
                .whitespace_normal()
                .max_h(px(metrics.row * 3.0))
                .overflow_hidden()
                .child(face.copy.clone())
                .into_any_element(),
        );
    }
    if !face.links.is_empty() {
        nodes.push(
            div()
                .text_color(accent)
                .whitespace_normal()
                .child(face.links.join(" · "))
                .into_any_element(),
        );
    }
    nodes
}

fn column_grid(
    cx: &mut Context<Shell>,
    row: &OutlineRow,
    outline_width: f32,
    selected_target: &Target,
    panel: gpui::Hsla,
    raised: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    border: gpui::Hsla,
    border_card: gpui::Hsla,
    border_active: gpui::Hsla,
) -> Option<gpui::Div> {
    if row.columns.is_empty() {
        return None;
    }
    // DESIGN-GAP: Screens 33 and 34 do not draw this row. Under 140px the
    // proportional columns stack so the chips stay readable.
    let stack = column_layout(&row.columns, outline_width) == "stack";
    let columns = row.columns.clone();
    Some(
        div()
            .mt(px(8.0))
            .w_full()
            .gap(px(8.0))
            .when(!stack, |grid| grid.flex().flex_row())
            .when(stack, |grid| grid.flex().flex_col())
            .children(columns.into_iter().enumerate().map(|(index, column)| {
                let selected = column.target == *selected_target;
                let empty = column.empty;
                let label = column.label.clone();
                let md_class = column.md_class.clone();
                let chips = column.chips.clone();
                div()
                    .id(("column", index))
                    .when(!stack, |card| {
                        card.flex_grow(column.parts as f32).flex_basis(px(0.0))
                    })
                    .when(stack, |card| card.w_full())
                    .p(px(8.0))
                    .bg(panel)
                    .rounded(px(6.0))
                    .border_1()
                    .when(empty && !selected, |card| {
                        card.border_dashed().border_color(border)
                    })
                    .when(!empty && !selected, |card| card.border_color(border_card))
                    .when(selected, |card| card.border_2().border_color(border_active))
                    .child(div().text_color(secondary).child(label))
                    .child(div().text_color(secondary).child(md_class))
                    .when(empty, |card| {
                        card.child(div().text_color(placeholder).child("Empty · / to add"))
                    })
                    .children(chips.into_iter().map(|chip| {
                        div()
                            .mt(px(6.0))
                            .p(px(8.0))
                            .bg(raised)
                            .border_1()
                            .border_color(border_card)
                            .rounded(px(4.0))
                            .child(chip)
                    }))
                    .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                        shell.select_column(&column.label);
                        cx.notify();
                    }))
            })),
    )
}

fn inspector_view(
    cx: &mut Context<Shell>,
    view: Option<&InspectorView>,
    active: Option<InspTab>,
    editing: Option<&(String, usize)>,
    panel: gpui::Hsla,
    input: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    metrics: crate::density::Metrics,
    keyboard: bool,
    focus: gpui::Hsla,
    family: &gpui::SharedString,
    enum_open: Option<&str>,
    text_selection: Option<(usize, usize)>,
    page_slugs: &[String],
    site_json: Option<&Path>,
    image_drop: Option<&str>,
    page_open: Option<&str>,
    selected_target: &Target,
) -> gpui::Stateful<gpui::Div> {
    let Some(view) = view else {
        return div()
            .id("inspector-empty")
            .w(px(metrics.inspector_width))
            .bg(panel);
    };
    if view.empty {
        return div()
            .id("inspector-none")
            .w(px(metrics.inspector_width))
            .h_full()
            .bg(panel)
            .border_l_1()
            .border_color(border)
            .px(px(metrics.pad_x))
            .py(px(metrics.pad_y))
            .child("Nothing selected")
            .child(div().text_color(secondary).child(
                "Select a block in the Outline, or press Enter on a row, to edit its fields here.",
            ));
    }
    div()
        .id("inspector-fields")
        .w(px(metrics.inspector_width))
        .h_full()
        .bg(panel)
        .border_l_1()
        .border_color(border)
        .overflow_y_scroll()
        .px(px(metrics.pad_x))
        .py(px(metrics.pad_y))
        .flex()
        .flex_col()
        .gap(px(metrics.pad_y))
        .child(div().text_color(secondary).child(view.breadcrumb.clone()))
        .child(view.title.clone())
        .when(matches!(selected_target, Target::Section(_)), |col| {
            col.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("save-section")
                            .label("Save section")
                            .debug_selector(|| "save-section".to_string())
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.save_current_section();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("open-sections")
                            .label("Sections")
                            .debug_selector(|| "open-sections".to_string())
                            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                                shell.open_sections();
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    ),
            )
        })
        .when(view.tabs.len() > 1, |col| {
            col.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .children(view.tabs.iter().enumerate().map(|(index, tab)| {
                        let label = tab.label();
                        let chosen = *tab;
                        let on = active == Some(chosen);
                        div()
                            .id(("tab", index))
                            .h(px(metrics.tab))
                            .px(px(8.0))
                            .child(label)
                            .when(on, |row| {
                                row.border_b_2()
                                    .border_color(if keyboard { focus } else { border })
                            })
                            .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                                shell.select_tab(chosen);
                                cx.notify();
                            }))
                    })),
            )
        })
        .children(view.fields.iter().map(|field| {
            let caret = editing.and_then(|(id, caret)| (id == &field.id).then_some(*caret));
            let selection = caret.and(text_selection);
            field_view(
                field,
                input,
                secondary,
                placeholder,
                error,
                border,
                text,
                focus,
                metrics,
                family,
                caret,
                selection,
                enum_open == Some(field.id.as_str()),
                page_slugs,
                site_json,
                image_drop == Some(field.id.as_str()),
                page_open == Some(field.id.as_str()),
                cx,
            )
        }))
        .when_some(view.back.clone(), |col, back| {
            col.child(
                Button::new("collection-back")
                    .label(back)
                    .debug_selector(|| "collection-back".to_string())
                    .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                        shell.back_from_item();
                        shell.refocus(window, cx);
                        cx.notify();
                    })),
            )
        })
}

/// Closed control shows the current value and a chevron. Open, it lists every option.
fn select_field_view(
    field: &crate::present::FieldView,
    input: gpui::Hsla,
    secondary: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    focus: gpui::Hsla,
    metrics: crate::density::Metrics,
    family: &gpui::SharedString,
    menu_open: bool,
    cx: &mut Context<Shell>,
) -> gpui::AnyElement {
    let field_id = field.id.clone();
    let label_id = field_id.clone();
    let header_id = field_id.clone();
    let label = label_line(
        &field.label,
        field.required,
        secondary,
        error,
        metrics,
        family,
    );
    let options = field.options.clone();
    let current = field.value.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(metrics.label_gap))
        .child(
            div()
                .id(gpui::SharedString::from(format!("label-{}", field.id)))
                .child(label)
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    shell.focus_field_from_click(&label_id, window, cx);
                })),
        )
        .child(
            div()
                .id(gpui::SharedString::from(format!("field-{}", field.id)))
                .w_full()
                .h(px(metrics.input))
                .px(px(8.0))
                .flex()
                .items_center()
                .justify_between()
                .bg(input)
                .border_1()
                .border_color(if menu_open { focus } else { border })
                .rounded(px(4.0))
                .child(current.clone())
                .child(div().text_color(secondary).child("▾"))
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    shell.toggle_enum_menu(&header_id);
                    shell.focus.focus(window, cx);
                    cx.notify();
                })),
        )
        .when(menu_open, |col| {
            col.child(
                div()
                    .id(gpui::SharedString::from(format!("enum-list-{}", field.id)))
                    .w_full()
                    .max_h(px(metrics.input * 8.0_f32))
                    .overflow_y_scroll()
                    .bg(input)
                    .border_1()
                    .border_color(border)
                    .rounded(px(4.0))
                    .children(options.into_iter().enumerate().map(|(index, option)| {
                        let field_id = field_id.clone();
                        let chosen = option == current;
                        let label = option.clone();
                        div()
                            .id(gpui::SharedString::from(format!(
                                "enum-{}-{index}",
                                field.id
                            )))
                            .w_full()
                            .px(px(8.0))
                            .py(px(4.0))
                            .when(chosen, |row| row.border_l_2().border_color(focus))
                            .child(label.clone())
                            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                shell.choose_enum_option(&field_id, &label);
                                shell.focus.focus(window, cx);
                                cx.notify();
                            }))
                    })),
            )
        })
        .when(field.error.is_some(), |col| {
            col.child(
                div()
                    .text_color(error)
                    .child(field.error.clone().unwrap_or_default()),
            )
        })
        .into_any_element()
}

fn single_line_field(chrome: FieldChrome) -> bool {
    matches!(
        chrome,
        FieldChrome::Text | FieldChrome::Select | FieldChrome::Page | FieldChrome::Width
    )
}

fn field_view(
    field: &crate::present::FieldView,
    input: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    text: gpui::Hsla,
    focus: gpui::Hsla,
    metrics: crate::density::Metrics,
    family: &gpui::SharedString,
    caret: Option<usize>,
    selection: Option<(usize, usize)>,
    menu_open: bool,
    pages: &[String],
    site_json: Option<&Path>,
    drop_hot: bool,
    page_menu: bool,
    cx: &mut Context<Shell>,
) -> gpui::AnyElement {
    if field.chrome == FieldChrome::Select {
        return select_field_view(
            field, input, secondary, error, border, focus, metrics, family, menu_open, cx,
        );
    }
    let focused = caret.is_some();
    let value_color = if focused {
        text
    } else if field.placeholder || field.value == "Empty" {
        placeholder
    } else {
        secondary
    };
    let label = label_line(
        &field.label,
        field.required,
        secondary,
        error,
        metrics,
        family,
    );
    if field.chrome == FieldChrome::Toggle {
        let field_id = field.id.clone();
        return div()
            .id(gpui::SharedString::from(format!("field-{}", field.id)))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(4.0))
            .border_1()
            .border_color(if focused { focus } else { border })
            .rounded(px(4.0))
            .child(label.flex_1().min_w(px(0.0)))
            .child(switch_control(
                &field.id,
                &field.value,
                focus,
                border,
                text,
                cx,
            ))
            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                shell.focus_field_from_click(&field_id, window, cx);
            }))
            .into_any_element();
    }
    if field.chrome == FieldChrome::Collection {
        return collection_field_view(field, input, secondary, error, border, metrics, family, cx);
    }
    let field_id = field.id.clone();
    let label = div()
        .id(gpui::SharedString::from(format!("label-{}", field.id)))
        .child(label)
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.focus_field_from_click(&field_id, window, cx);
        }));
    let image = field.chrome == FieldChrome::Image;
    let single = single_line_field(field.chrome);
    let show_caret = caret.filter(|_| {
        matches!(
            field.chrome,
            FieldChrome::Text | FieldChrome::Page | FieldChrome::Width | FieldChrome::Markdown
        )
    });
    let value_layout = crate::overflow::field_value_layout(&field.value, metrics);
    let source = if focused && field.placeholder {
        String::new()
    } else {
        field.value.clone()
    };
    let shown = if show_caret.is_some() {
        String::new()
    } else if single {
        value_layout.clip.shown.clone()
    } else {
        field.value.clone()
    };
    let tip = if single && show_caret.is_none() {
        value_layout.clip.tooltip.clone()
    } else {
        None
    };
    let max_chars = (crate::overflow::value_available(metrics) / crate::overflow::CHAR_PX)
        .floor()
        .max(1.0) as usize;
    let value_id = field.id.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(metrics.label_gap))
        .child(label)
        .child(
            div()
                .id(gpui::SharedString::from(format!("field-{}", field.id)))
                .w_full()
                .min_w(px(0.0))
                .when(!single, |row| row.p(px(8.0)))
                .when(single, |row| {
                    row.px(px(crate::overflow::VALUE_PAD_X))
                        .h(px(value_layout.clip.height))
                        .flex()
                        .items_center()
                })
                .when(single && show_caret.is_none(), |row| row.truncate())
                .when(single && show_caret.is_some(), |row| {
                    row.overflow_hidden().whitespace_nowrap()
                })
                .when(!single && !image, |row| {
                    // A fixed one-line height let the copy paint over the rows below.
                    row.min_h(px(metrics.input))
                        .max_h(px(metrics.input * 4.0))
                        .overflow_hidden()
                        .overflow_y_scroll()
                        .whitespace_normal()
                })
                .bg(input)
                .border_1()
                .border_color(if drop_hot {
                    focus
                } else if focused {
                    focus
                } else {
                    border
                })
                .when(drop_hot, |row| row.border_2())
                .rounded(px(4.0))
                .text_color(value_color)
                .when(drop_hot, |row| {
                    row.debug_selector(|| "image-drop".to_string())
                })
                .when_some(show_caret, |row, caret| {
                    row.child(caret_text(
                        &field.id, &source, caret, selection, single, max_chars, text, focus, cx,
                    ))
                })
                .when(show_caret.is_none(), |row| row.child(shown))
                .when_some(tip, |row, tip| {
                    row.tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                    })
                })
                .when(image, |row| {
                    let drop_id = field.id.clone();
                    let hover_id = field.id.clone();
                    let exit_id = field.id.clone();
                    row.on_hover(cx.listener(move |shell, hovered: &bool, _, cx| {
                        if shell.note_image_drag(&hover_id, *hovered, cx.has_active_drag()) {
                            cx.notify();
                        }
                    }))
                    .on_file_drop_exit(cx.listener(move |shell, _: &gpui::FileDropEvent, _, cx| {
                        if shell.note_image_drag(&exit_id, false, false) {
                            cx.notify();
                        }
                    }))
                    .on_drop(cx.listener(
                        move |shell, paths: &gpui::ExternalPaths, _, cx| {
                            if let Some(path) = paths.paths().first().cloned() {
                                shell.drop_on_image(&drop_id, path);
                            }
                            cx.notify();
                        },
                    ))
                })
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    shell.focus_field_from_click(&value_id, window, cx);
                })),
        )
        .when(image, |col| {
            let field_id = field.id.clone();
            let thumb = site_json.and_then(|path| blueprint_image_file(path, &field.stored));
            let dims = thumb
                .as_ref()
                .and_then(|path| crate::images::pixel_size(path));
            col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new(gpui::SharedString::from(format!("browse-{}", field.id)))
                            .label("Browse…")
                            .debug_selector({
                                let id = field.id.clone();
                                move || format!("browse-{id}")
                            })
                            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                shell.browse_image_field(&field_id);
                                shell.refocus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child({
                        let field_id = field.id.clone();
                        Button::new(gpui::SharedString::from(format!("library-{}", field.id)))
                            .label("Library")
                            .debug_selector({
                                let id = field.id.clone();
                                move || format!("library-{id}")
                            })
                            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                shell.open_media_library(&field_id);
                                shell.refocus(window, cx);
                                cx.notify();
                            }))
                    })
                    .when_some(thumb, |row, path| {
                        let field_id = field.id.clone();
                        row.child(
                            div()
                                .id(gpui::SharedString::from(format!(
                                    "image-thumb-{}",
                                    field.id
                                )))
                                .debug_selector(|| "image-thumb".to_string())
                                .w(px(72.0))
                                .h(px(48.0))
                                .child(
                                    img(path)
                                        .w(px(72.0))
                                        .h(px(48.0))
                                        .object_fit(ObjectFit::Contain),
                                )
                                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                    shell.open_media_library(&field_id);
                                    shell.refocus(window, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .when_some(dims, |row, (width, height)| {
                        row.child(
                            div()
                                .text_color(secondary)
                                .child(format!("{width} × {height}")),
                        )
                    }),
            )
        })
        .when(field.chrome == FieldChrome::Page, |col| {
            let field_id = field.id.clone();
            col.child(
                Button::new(gpui::SharedString::from(format!(
                    "page-picker-{}",
                    field.id
                )))
                .label("Pages")
                .debug_selector({
                    let id = field.id.clone();
                    move || format!("page-picker-{id}")
                })
                .on_click(cx.listener(
                    move |shell, _: &ClickEvent, window, cx| {
                        shell.toggle_page_menu(&field_id);
                        shell.refocus(window, cx);
                        cx.notify();
                    },
                )),
            )
            .when(page_menu, |col| {
                col.child(
                    div()
                        .id(gpui::SharedString::from(format!("page-list-{}", field.id)))
                        .w_full()
                        .max_h(px(metrics.input * 8.0))
                        .overflow_y_scroll()
                        .bg(input)
                        .border_1()
                        .border_color(border)
                        .rounded(px(4.0))
                        .children(pages.iter().enumerate().map(|(index, slug)| {
                            let field_id = field.id.clone();
                            let slug = slug.clone();
                            div()
                                .id(gpui::SharedString::from(format!(
                                    "page-option-{}-{index}",
                                    field.id
                                )))
                                .debug_selector(move || format!("page-option-{index}"))
                                .w_full()
                                .px(px(8.0))
                                .py(px(4.0))
                                .child(slug.clone())
                                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                    shell.choose_page(&field_id, &slug);
                                    shell.refocus(window, cx);
                                    cx.notify();
                                }))
                        })),
                )
            })
        })
        .when(field.toolbar, |col| {
            // S7: insert buttons only. The preview eye is not drawn.
            let field_id = field.id.clone();
            col.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .children(MarkdownInsert::BUTTONS.iter().copied().enumerate().map(
                        |(index, insert)| {
                            let field_id = field_id.clone();
                            let label = insert.label().to_string();
                            div()
                                .id(gpui::SharedString::from(format!("md-{}-{index}", field.id)))
                                .px(px(4.0))
                                .child(label)
                                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                    shell.apply_markdown_button(&field_id, insert);
                                    shell.focus.focus(window, cx);
                                    cx.notify();
                                }))
                        },
                    ))
                    .child({
                        let field_id = field.id.clone();
                        Button::new(gpui::SharedString::from(format!("expand-{}", field.id)))
                            .label("Expand")
                            .debug_selector({
                                let id = field.id.clone();
                                move || format!("expand-{id}")
                            })
                            .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                                shell.open_expanded_markdown(&field_id);
                                shell.refocus(window, cx);
                                cx.notify();
                            }))
                    }),
            )
        })
        .when_some(field.reset.clone(), |col, default| {
            let field_id = field.id.clone();
            col.child(
                Button::new(gpui::SharedString::from(format!("reset-{}", field.id)))
                    .label("Reset")
                    .debug_selector({
                        let id = field.id.clone();
                        move || format!("reset-{id}")
                    })
                    .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                        shell.reset_field(&field_id, &default);
                        shell.refocus(window, cx);
                        cx.notify();
                    })),
            )
        })
        .when(field.meta.is_some(), |col| {
            col.child(
                div()
                    .text_color(secondary)
                    .child(field.meta.clone().unwrap_or_default()),
            )
        })
        .when(field.error.is_some(), |col| {
            col.child(
                div()
                    .text_color(error)
                    .child(field.error.clone().unwrap_or_default()),
            )
        })
        .into_any_element()
}

/// Each card entry is its own row. A click opens that entry.
fn collection_field_view(
    field: &crate::present::FieldView,
    input: gpui::Hsla,
    secondary: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    metrics: crate::density::Metrics,
    family: &gpui::SharedString,
    cx: &mut Context<Shell>,
) -> gpui::AnyElement {
    let field_id = field.id.clone();
    let label_id = field_id.clone();
    let label = label_line(
        &field.label,
        field.required,
        secondary,
        error,
        metrics,
        family,
    );
    let rows: Vec<String> = if field.value.trim().is_empty() {
        vec!["(no items; Ctrl+A to add)".to_string()]
    } else {
        field.value.lines().map(str::to_string).collect()
    };
    let empty = rows.len() == 1 && rows[0].starts_with("(no items");
    div()
        .flex()
        .flex_col()
        .gap(px(metrics.label_gap))
        .child(
            div()
                .id(gpui::SharedString::from(format!("label-{}", field.id)))
                .child(label)
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    shell.focus_field_from_click(&label_id, window, cx);
                })),
        )
        .children(rows.into_iter().enumerate().map(|(index, line)| {
            let field_id = field.id.clone();
            div()
                .id(gpui::SharedString::from(format!(
                    "collection-{}-{index}",
                    field.id
                )))
                .w_full()
                .p(px(8.0))
                .bg(input)
                .border_1()
                .border_color(border)
                .rounded(px(4.0))
                .child(line)
                .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
                    if empty {
                        shell.focus_field_from_click(&field_id, window, cx);
                    } else {
                        shell.edit_collection_item(&field_id, index);
                        shell.focus.focus(window, cx);
                        cx.notify();
                    }
                }))
        }))
        .child({
            let add_id = field.id.clone();
            let remove_id = field.id.clone();
            let up_id = field.id.clone();
            let down_id = field.id.clone();
            div()
                .flex()
                .gap(px(8.0))
                .child(collection_button(
                    cx,
                    &field.id,
                    "add",
                    "Add",
                    move |shell| shell.collection_change(&add_id, None, false, true),
                ))
                .child(collection_button(
                    cx,
                    &field.id,
                    "delete",
                    "Delete",
                    move |shell| shell.collection_change(&remove_id, None, true, false),
                ))
                .child(collection_button(cx, &field.id, "up", "Up", move |shell| {
                    shell.collection_change(&up_id, Some(false), false, false)
                }))
                .child(collection_button(
                    cx,
                    &field.id,
                    "down",
                    "Down",
                    move |shell| shell.collection_change(&down_id, Some(true), false, false),
                ))
        })
        .when(field.meta.is_some(), |col| {
            col.child(
                div()
                    .text_color(secondary)
                    .child(field.meta.clone().unwrap_or_default()),
            )
        })
        .when(field.error.is_some(), |col| {
            col.child(
                div()
                    .text_color(error)
                    .child(field.error.clone().unwrap_or_default()),
            )
        })
        .into_any_element()
}

fn collection_button(
    cx: &mut Context<Shell>,
    field_id: &str,
    action: &'static str,
    label: &'static str,
    apply: impl Fn(&mut Shell) + 'static,
) -> impl IntoElement {
    let selector = format!("collection-{action}-{field_id}");
    Button::new(gpui::SharedString::from(selector.clone()))
        .label(label)
        .debug_selector(move || selector.clone())
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            apply(shell);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

fn switch_control(
    field_id: &str,
    value: &str,
    on_color: gpui::Hsla,
    off_color: gpui::Hsla,
    thumb: gpui::Hsla,
    _cx: &mut Context<Shell>,
) -> gpui::Stateful<gpui::Div> {
    let on = matches!(value.to_ascii_lowercase().as_str(), "true" | "on");
    let selector = format!("switch-{field_id}");
    div()
        .id(gpui::SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .w(px(36.0))
        .h(px(20.0))
        .px(px(2.0))
        .flex()
        .items_center()
        .flex_shrink_0()
        .rounded(px(10.0))
        .bg(if on { on_color } else { off_color })
        .when(on, |track| track.justify_end())
        .child(div().w(px(16.0)).h(px(16.0)).rounded(px(8.0)).bg(thumb))
}

fn label_line(
    label: &str,
    required: bool,
    secondary: gpui::Hsla,
    error: gpui::Hsla,
    metrics: crate::density::Metrics,
    family: &gpui::SharedString,
) -> gpui::Div {
    let layout = crate::overflow::field_label_layout(label, required, metrics);
    let mut text = label.to_string();
    let label_bytes = text.len();
    if required {
        text.push_str(" *");
    }
    let mut font = gpui::Font::default();
    font.family = family.clone();
    let mut runs = vec![gpui::TextRun {
        len: label_bytes,
        font: font.clone(),
        color: secondary,
        background_color: None,
        underline: None,
        strikethrough: None,
    }];
    if required {
        runs.push(gpui::TextRun {
            len: " *".len(),
            font,
            color: error,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    div()
        .w_full()
        .min_w(px(0.0))
        .min_h(px(layout.lines as f32 * crate::overflow::label_line_px()))
        .whitespace_normal()
        .child(gpui::StyledText::new(text).with_runs(runs))
}

fn footer_narrow(width: f32) -> bool {
    width < 80.0_f32 * 8.0
}

fn footer_tokens(
    width: f32,
    settings_open: bool,
) -> (&'static str, Option<&'static str>, &'static str) {
    if footer_narrow(width) {
        (
            "F1:Settings",
            settings_open.then_some("Esc:Close"),
            "^Q:Quit",
        )
    } else {
        (
            "F1: Settings",
            settings_open.then_some("Esc: Close"),
            "Ctrl+Q: Quit",
        )
    }
}

#[cfg(test)]
fn footer_chrome(width: f32, settings_open: bool) -> String {
    let (lead, close, quit) = footer_tokens(width, settings_open);
    match close {
        Some(close) => format!("{lead}  {close}  {quit}"),
        None => format!("{lead}  {quit}"),
    }
}

const BUSY_BARS: [char; 4] = ['▃', '▅', '█', '▅'];
const BUSY_FRAME_MS: u128 = 150;

fn busy_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0)
}

fn busy_label(now_ms: u128) -> String {
    let bar = BUSY_BARS[(now_ms / BUSY_FRAME_MS) as usize % BUSY_BARS.len()];
    format!("{bar} d_d {bar}")
}

#[cfg(test)]
fn hex_field_text(draft: &str, cursor: usize, editing: bool) -> String {
    if !editing {
        return format!("Hex: {draft}   Enter edit");
    }
    let chars: Vec<char> = draft.chars().collect();
    let at = cursor.min(chars.len());
    let before: String = chars[..at].iter().collect();
    let after: String = chars[at..].iter().collect();
    format!("Hex: {before}█{after}")
}

fn status_bar(
    screen: Screen,
    save: &str,
    meta: &str,
    issues: usize,
    preview: &str,
    build: &str,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    error: gpui::Hsla,
    border: gpui::Hsla,
    height: f32,
    settings_open: bool,
    width: f32,
    cx: &mut Context<Shell>,
) -> gpui::Div {
    let preview_color = if screen == Screen::Error || preview.contains("failed") {
        error
    } else {
        placeholder
    };
    let (lead, close, quit) = footer_tokens(width, settings_open);
    let show_context = !settings_open && !footer_narrow(width);
    div()
        .debug_selector(|| "status-bar".to_string())
        .h(px(height))
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .border_t_1()
        .border_color(border)
        .child(
            div()
                .id("footer-settings")
                .text_color(secondary)
                .child(lead),
        )
        .when(show_context, |row| {
            row.child(
                div()
                    .id("preview-status")
                    .text_color(preview_color)
                    .child(preview.to_string())
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        shell.open_preview();
                        shell.settle_companion(cx);
                        cx.notify();
                    })),
            )
        })
        .child(div().flex_1())
        .when(show_context && screen == Screen::Editor, |row| {
            row.child(
                div()
                    .id("issues-count")
                    .text_color(secondary)
                    .child(format!("Issues {issues}"))
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        shell.toggle_issues();
                        cx.notify();
                    })),
            )
            .child(div().text_color(secondary).child(meta.to_string()))
            .child(
                div()
                    .id("open-history")
                    .debug_selector(|| "open-history".to_string())
                    .text_color(secondary)
                    .child("History")
                    .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                        shell.open_history();
                        shell.refocus(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("build-indicator")
                    .text_color(secondary)
                    .child(build.to_string())
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        shell.begin_build();
                        cx.notify();
                    })),
            )
        })
        .when(show_context && screen == Screen::Error, |row| {
            row.child(div().text_color(secondary).child("Issues 1"))
        })
        .when(show_context && !save.is_empty(), |row| {
            row.child(
                div()
                    .id("save-indicator")
                    .text_color(secondary)
                    .child(save.to_string()),
            )
        })
        .when(close.is_some(), |row| {
            row.child(div().text_color(secondary).child(close.unwrap_or_default()))
        })
        .child(div().id("footer-quit").text_color(secondary).child(quit))
}

fn new_site_field_box(
    cx: &mut Context<Shell>,
    id: &'static str,
    selector: &'static str,
    label: &'static str,
    value: &str,
    focused: bool,
    which: u8,
    border: gpui::Hsla,
    border_active: gpui::Hsla,
    input: gpui::Hsla,
    text: gpui::Hsla,
    placeholder: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let shown = if value.is_empty() {
        " ".to_string()
    } else {
        value.to_string()
    };
    div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .w_full()
        .px(px(8.0))
        .py(px(6.0))
        .bg(input)
        .border_1()
        .border_color(if focused { border_active } else { border })
        .rounded(px(4.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(placeholder)
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .text_color(if value.is_empty() { placeholder } else { text })
                .child(shown)
                .when(focused, |row| {
                    row.child(div().ml(px(1.0)).w(px(1.0)).h(px(16.0)).bg(text))
                }),
        )
        .on_click(cx.listener(move |shell, _: &ClickEvent, window, cx| {
            shell.focus_new_site_field(which);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

fn new_site_sheet(
    cx: &mut Context<Shell>,
    folder: &str,
    project: &str,
    template: &str,
    field: u8,
    slug: &str,
    error: Option<&str>,
    create_enabled: bool,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    border_active: gpui::Hsla,
    secondary: gpui::Hsla,
    placeholder: gpui::Hsla,
    text: gpui::Hsla,
    input: gpui::Hsla,
    outlined: bool,
    accent: gpui::Hsla,
    raised: gpui::Hsla,
    on_accent: gpui::Hsla,
    text_accent: gpui::Hsla,
    button_h: f32,
) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("new-site")
                .w(px(520.0))
                .p(px(16.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .rounded(px(6.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().child("New site"))
                .child(div().text_color(secondary).child("Ctrl Shift N"))
                .child(new_site_field_box(
                    cx,
                    "new-site-folder",
                    "new-site-folder",
                    "Folder",
                    folder,
                    field == 0,
                    0,
                    border,
                    border_active,
                    input,
                    text,
                    placeholder,
                ))
                .child(
                    Button::new("browse-folder")
                        .label("Browse…")
                        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                            shell.portal_folder(cx);
                            cx.notify();
                        })),
                )
                .child(new_site_field_box(
                    cx,
                    "new-site-name",
                    "new-site-name",
                    "Site name",
                    project,
                    field == 1,
                    1,
                    border,
                    border_active,
                    input,
                    text,
                    placeholder,
                ))
                .child(div().text_color(secondary).child(format!("Slug: {slug}")))
                .child(
                    Button::new("site-template")
                        .label(format!("Template: {template}"))
                        .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                            shell.cycle_site_template();
                            cx.notify();
                        })),
                )
                .child(div().text_color(secondary).child(
                    "Creates site.json and the starter kit (Gruntfile.js, package.json, .lando.yml, .ddev/config.yaml, source/, templates).",
                ))
                .child(div().text_color(secondary).child(
                    "The site name is public. The folder name is the project slug. Left or Right changes the template.",
                ))
                .when(error.is_some(), |col| col.child(div().child(error.unwrap_or("").to_string())))
                .when(error.is_some_and(|err| err.contains("already exists")), |col| {
                    col.child(
                        Button::new("open-existing")
                            .label("Open it")
                            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                shell.open_existing_from_sheet();
                                cx.notify();
                            })),
                    )
                })
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("cancel-new")
                                .label("Cancel")
                                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                    shell.new_site.open = false;
                                    cx.notify();
                                })),
                        )
                        .when(create_enabled, |row| {
                            row.child(
                                primary_action(
                                    "create-site",
                                    "Create",
                                    outlined,
                                    accent,
                                    raised,
                                    on_accent,
                                    text_accent,
                                    button_h,
                                )
                                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                                    let _ = shell.submit_new_site();
                                    cx.notify();
                                })),
                            )
                        }),
                ),
        )
}

fn template_sheet(
    cx: &mut Context<Shell>,
    selected: usize,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    selected_bg: gpui::Hsla,
    _secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(420.0))
                .p(px(12.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .child("New page — choose template")
                .children(
                    PAGE_TEMPLATE_LABELS
                        .iter()
                        .enumerate()
                        .map(|(index, name)| {
                            div()
                                .id(("template", index))
                                .px(px(8.0))
                                .py(px(4.0))
                                .when(index == selected, |row| row.bg(selected_bg))
                                .child(*name)
                                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                                    shell.template_index = index;
                                    shell.commit_template();
                                    cx.notify();
                                }))
                        }),
                ),
        )
}

fn switcher_menu(
    cx: &mut Context<Shell>,
    recents: &[session::RecentSite],
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    div()
        .absolute()
        .top(px(44.0))
        .left(px(48.0))
        .w(px(320.0))
        .p(px(4.0))
        .bg(panel)
        .border_1()
        .border_color(border)
        .rounded(px(6.0))
        .child(div().text_color(secondary).child("Recent sites"))
        .children(recents.iter().enumerate().map(|(index, recent)| {
            let label = recent.summary();
            div()
                .id(("recent", index))
                .px(px(8.0))
                .py(px(4.0))
                .child(label)
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.switcher = false;
                    let path = shell.recents().get(index).map(|recent| recent.path.clone());
                    if let Some(path) = path {
                        shell.open_site(&path);
                    }
                    cx.notify();
                }))
        }))
        .child(
            Button::new("switcher-open")
                .label("Open…")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.switcher = false;
                    shell.request_choose_file();
                    cx.notify();
                })),
        )
        .child(
            Button::new("switcher-new")
                .label("New site…")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.switcher = false;
                    shell.open_new_site(None);
                    cx.notify();
                })),
        )
}

fn confirm_dialog(
    cx: &mut Context<Shell>,
    title: &str,
    body: &str,
    confirm: &str,
    danger: bool,
    panel: gpui::Hsla,
    border: gpui::Hsla,
    secondary: gpui::Hsla,
) -> gpui::Div {
    let confirm_label = confirm.to_string();
    let is_quit = danger && confirm == "Quit anyway";
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(480.0))
                .p(px(16.0))
                .bg(panel)
                .border_1()
                .border_color(border)
                .rounded(px(8.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(title.to_string())
                .child(div().text_color(secondary).child(body.to_string()))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            Button::new("dialog-cancel")
                                .label("Cancel")
                                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                                    if is_quit {
                                        shell.cancel_quit();
                                    } else {
                                        shell.restore_open = false;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(Button::new("dialog-confirm").label(confirm_label).on_click(
                            cx.listener(move |shell, _: &ClickEvent, _, cx| {
                                if is_quit {
                                    shell.confirm_quit();
                                } else {
                                    shell.confirm_restore();
                                }
                                cx.notify();
                            }),
                        )),
                ),
        )
}

fn centered(lines: Vec<String>, secondary: gpui::Hsla) -> gpui::Div {
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .flex_col()
        .gap(px(8.0))
        .children(lines.into_iter().enumerate().map(|(index, line)| {
            div()
                .when(index > 0, |row| row.text_color(secondary))
                .child(line)
        }))
}

fn is_clipboard_paste(event: &KeyDownEvent) -> bool {
    let mods = event.keystroke.modifiers;
    (mods.control || mods.platform)
        && !mods.shift
        && !mods.alt
        && event.keystroke.key.eq_ignore_ascii_case("v")
}

/// A platform that delivers a paste as one `key_char` rather than Ctrl+V.
/// A single typed character stays on the normal key path.
fn pasted_block(event: &KeyDownEvent) -> Option<&str> {
    let mods = event.keystroke.modifiers;
    if mods.control || mods.platform || mods.alt || mods.function {
        return None;
    }
    let text = event.keystroke.key_char.as_deref()?;
    let mut chars = text.chars();
    chars.next()?;
    if chars.next().is_none() {
        return None;
    }
    Some(text)
}

pub(crate) fn chord(event: &KeyDownEvent) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mods = event.keystroke.modifiers;
    if mods.control || mods.platform {
        parts.push("ctrl".to_string());
    }
    if mods.shift {
        parts.push("shift".to_string());
    }
    if mods.alt {
        parts.push("alt".to_string());
    }
    parts.push(event.keystroke.key.to_ascii_lowercase());
    parts.join("-")
}

fn is_text(key: &str) -> bool {
    key.chars().count() == 1 && !key.chars().any(|ch| ch.is_control())
}

/// Character a chord should insert. Live key events prefer `key_char`; this
/// covers the chord form (`space`, `shift-a`) used by tests and by keys that
/// arrive without a character.
fn typed_char(key: &str) -> Option<char> {
    if key == "space" {
        return Some(' ');
    }
    if let Some(rest) = key.strip_prefix("shift-") {
        return shifted_char(rest);
    }
    if is_text(key) {
        return key.chars().next();
    }
    None
}

fn shifted_char(key: &str) -> Option<char> {
    let mut chars = key.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(match ch {
        'a'..='z' => ch.to_ascii_uppercase(),
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '-' => '_',
        '=' => '+',
        '[' => '{',
        ']' => '}',
        '\\' => '|',
        ';' => ':',
        '\'' => '"',
        ',' => '<',
        '.' => '>',
        '/' => '?',
        '`' => '~',
        _ => return None,
    })
}

fn caret_bar(focus: gpui::Hsla) -> gpui::Div {
    div().w(px(1.0)).h(px(14.0)).flex_shrink_0().bg(focus)
}

fn caret_text(
    field_id: &str,
    source: &str,
    caret: usize,
    selection: Option<(usize, usize)>,
    single: bool,
    max_chars: usize,
    text_color: gpui::Hsla,
    focus: gpui::Hsla,
    cx: &mut Context<Shell>,
) -> gpui::AnyElement {
    let all: Vec<(usize, char)> = source.chars().enumerate().take(800).collect();
    let len = all.len();
    let caret = caret.min(len);
    let (window_start, window_end) = if single && len > max_chars.max(1) {
        let width = max_chars.max(1);
        let mut start = caret.saturating_sub(width / 2);
        let end = (start + width).min(len);
        if end.saturating_sub(start) < width {
            start = end.saturating_sub(width);
        }
        (start, end)
    } else {
        (0, len)
    };
    let mut lines: Vec<Vec<(usize, char)>> = vec![Vec::new()];
    for (index, ch) in all
        .into_iter()
        .filter(|(index, _)| *index >= window_start && *index < window_end)
    {
        if ch == '\n' && !single {
            lines.last_mut().expect("line").push((index, '\n'));
            lines.push(Vec::new());
        } else {
            lines.last_mut().expect("line").push((index, ch));
        }
    }
    let last = lines.len().saturating_sub(1);
    let rows = lines.into_iter().enumerate().map(|(line_index, line)| {
        let mut row = div().flex().items_center().min_w(px(0.0));
        for (index, ch) in line {
            if index == caret {
                row = row.child(caret_bar(focus));
            }
            row = row.child(caret_cell(
                cx, field_id, index, ch, selection, text_color, focus,
            ));
        }
        if line_index == last {
            if caret == len {
                row = row.child(caret_bar(focus));
            }
            row = row.child(caret_hit(cx, field_id, len, true, text_color, focus));
        }
        row
    });
    div()
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .children(rows)
        .into_any_element()
}

fn caret_cell(
    cx: &mut Context<Shell>,
    field_id: &str,
    index: usize,
    ch: char,
    selection: Option<(usize, usize)>,
    text_color: gpui::Hsla,
    focus: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let selected = selection.is_some_and(|(from, to)| index >= from && index < to);
    let label = if ch == '\n' {
        String::new()
    } else {
        ch.to_string()
    };
    let wide = ch == '\n' || ch == ' ' || ch == '\t';
    caret_hit(cx, field_id, index, wide, text_color, focus)
        .when(selected, |cell| cell.bg(focus))
        .child(label)
}

fn caret_hit(
    cx: &mut Context<Shell>,
    field_id: &str,
    index: usize,
    wide: bool,
    text_color: gpui::Hsla,
    _focus: gpui::Hsla,
) -> gpui::Stateful<gpui::Div> {
    let selector = format!("caret-cell-{index}");
    let down_id = field_id.to_string();
    let hover_id = field_id.to_string();
    let click_id = field_id.to_string();
    div()
        .id(gpui::SharedString::from(format!(
            "caret-{field_id}-{index}"
        )))
        .debug_selector(move || selector.clone())
        .text_color(text_color)
        .when(wide, |cell| cell.min_w(px(6.0)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                shell.begin_caret_drag(&down_id, index, event.modifiers.shift, event.click_count);
                cx.notify();
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(move |shell, _: &MouseUpEvent, _, cx| {
                shell.finish_caret_drag();
                cx.notify();
            }),
        )
        .on_hover(cx.listener(move |shell, inside: &bool, _, cx| {
            if *inside && shell.drag_caret_over(&hover_id, index) {
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |shell, event: &ClickEvent, window, cx| {
            shell.click_caret(&click_id, index, event.modifiers().shift);
            shell.refocus(window, cx);
            cx.notify();
        }))
}

fn region_name(region: &SideTarget) -> &'static str {
    match region {
        SideTarget::Header => "header",
        SideTarget::Footer => "footer",
        SideTarget::Site => "site",
        _ => "page",
    }
}

fn site_root_path(path: &Path) -> PathBuf {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve_site_path(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join("site.json")
    } else {
        path.to_path_buf()
    }
}

fn folder_name(path: &Path) -> String {
    path.parent()
        .and_then(|parent| parent.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn backup_note(path: &Path) -> Option<String> {
    let backup = checkpoint_path(path);
    let current = std::fs::read(path).ok()?;
    let previous = std::fs::read(&backup).ok()?;
    if current == previous {
        return None;
    }
    let when = std::fs::metadata(&backup)
        .and_then(|meta| meta.modified())
        .map(crate::document::backup_stamp)
        .unwrap_or_else(|_| "an earlier checkpoint".to_string());
    Some(format!(
        "Loaded state differs from last manual save ({when})."
    ))
}

fn ensure_section_ids(site: &mut Site) {
    dd_siteforge_core::edits::ensure_section_ids(site);
}

fn current_cursor(region: &SideTarget, page: usize, target: &Target) -> Option<Cursor> {
    match target {
        Target::SiteSettings => Some(Cursor::Site),
        Target::PageHead => Some(Cursor::PageHead { page }),
        Target::Hero(node) => Some(Cursor::PageHero { page, node: *node }),
        Target::Section(node) | Target::Column { node, .. } => {
            Some(Cursor::PageSection { page, node: *node })
        }
        Target::Component {
            node,
            column,
            component,
        }
        | Target::CardItem {
            node,
            column,
            component,
            ..
        } => Some(Cursor::PageComponent {
            page,
            node: *node,
            col: *column,
            comp: *component,
            items: Vec::new(),
        }),
        Target::RegionRoot => match region {
            SideTarget::Header => Some(Cursor::HeaderRoot),
            SideTarget::Footer => Some(Cursor::FooterRoot),
            _ => None,
        },
        Target::HeaderAlert => Some(Cursor::HeaderAlert),
        Target::RegionSection(index) => match region {
            SideTarget::Header => Some(Cursor::HeaderSection { sec: *index }),
            SideTarget::Footer => Some(Cursor::FooterSection { sec: *index }),
            _ => None,
        },
        Target::RegionColumn { section, .. } => match region {
            SideTarget::Header => Some(Cursor::HeaderSection { sec: *section }),
            SideTarget::Footer => Some(Cursor::FooterSection { sec: *section }),
            _ => None,
        },
        Target::RegionComponent {
            section,
            column,
            component,
        } => match region {
            SideTarget::Header => Some(Cursor::HeaderComponent {
                sec: *section,
                col: *column,
                comp: *component,
                items: Vec::new(),
            }),
            SideTarget::Footer => Some(Cursor::FooterComponent {
                sec: *section,
                col: *column,
                comp: *component,
                items: Vec::new(),
            }),
            _ => None,
        },
    }
}

fn dedup_page(pages: &[Page], page: &mut Page) {
    let taken = |id: &str| pages.iter().any(|existing| existing.id == id);
    if !taken(&page.id) {
        return;
    }
    let base_id = page.id.clone();
    let base_slug = page.slug.clone();
    for n in 2..10_000 {
        let candidate = format!("{base_id}-{n}");
        if !taken(&candidate) {
            page.id = candidate;
            page.slug = format!("{base_slug}-{n}");
            return;
        }
    }
}

#[cfg(test)]
mod chrome_contract {
    use super::{busy_label, footer_chrome};

    #[test]
    fn busy_mark_uses_the_four_frames() {
        assert_eq!(busy_label(0), "▃ d_d ▃");
        assert_eq!(busy_label(149), "▃ d_d ▃");
        assert_eq!(busy_label(150), "▅ d_d ▅");
        assert_eq!(busy_label(300), "█ d_d █");
        assert_eq!(busy_label(450), "▅ d_d ▅");
        assert_eq!(busy_label(600), "▃ d_d ▃");
    }

    #[test]
    fn footer_names_settings_and_quit() {
        assert_eq!(footer_chrome(1280.0, false), "F1: Settings  Ctrl+Q: Quit");
        assert_eq!(footer_chrome(400.0, false), "F1:Settings  ^Q:Quit");
        assert_eq!(
            footer_chrome(1280.0, true),
            "F1: Settings  Esc: Close  Ctrl+Q: Quit"
        );
        assert_eq!(
            footer_chrome(400.0, true),
            "F1:Settings  Esc:Close  ^Q:Quit"
        );
    }
}
