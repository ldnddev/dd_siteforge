//! In-process build, export, preview, and init. The GUI calls the same core
//! functions as the CLI and TUI. Wording matches those frontends.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dd_siteforge_core::asset_build::AssetBuildCommand;
use dd_siteforge_core::export::{ExportReport, export_site, join_inside};
use dd_siteforge_core::model::Site;
use dd_siteforge_core::scaffold::{self, SeedReport as KitReport};
use dd_siteforge_core::templates::{self, SeedReport as TemplateReport};

use crate::document::clock_label;

#[derive(Debug)]
pub struct RanExport {
    pub report: ExportReport,
    pub output: PathBuf,
    pub normalized: String,
    pub display: String,
}

pub fn normalize_relative_path(raw: &str) -> String {
    let mut s = raw.trim();
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.trim_start_matches('/');
    }
    s.trim_end_matches('/').to_string()
}

pub fn display_relative_path(normalized: &str, out: &Path) -> String {
    if normalized.is_empty() {
        out.display().to_string()
    } else {
        format!("./{normalized}/")
    }
}

/// Export `site` into `root`/`rel`, the same call the CLI makes once the path
/// is resolved. Empty and outside paths use the TUI sentences.
pub fn run_export(site: &Site, root: &Path, rel: &str) -> Result<RanExport, String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err("Export path required.".to_string());
    }
    let Some(output) = join_inside(root, trimmed) else {
        return Err("Export path must stay inside the site directory.".to_string());
    };
    let normalized = normalize_relative_path(trimmed);
    match export_site(site, &output, Some(root)) {
        Ok(report) => {
            let display = display_relative_path(&normalized, &output);
            Ok(RanExport {
                report,
                output,
                normalized,
                display,
            })
        }
        Err(err) => Err(format!("Export failed: {err}")),
    }
}

#[derive(Clone, Debug)]
pub struct ExportDone {
    pub pages_written: usize,
    pub images_copied: usize,
    pub obsolete_removed: usize,
    pub wrote_404: bool,
    pub broken_links: Vec<String>,
    pub display: String,
}

impl ExportDone {
    pub fn from_report(report: &ExportReport, display: &str) -> Self {
        Self {
            pages_written: report.pages_written,
            images_copied: report.images_copied,
            obsolete_removed: report.obsolete_removed,
            wrote_404: report.wrote_404,
            broken_links: report.broken_links.clone(),
            display: display.to_string(),
        }
    }
}

pub fn export_toast(report: &ExportReport, display: &str) -> String {
    let extra = if report.wrote_404 {
        " (wrote 404.html)"
    } else {
        ""
    };
    format!(
        "Exported {} page(s) to {} · {} images · {} obsolete removed{extra}",
        report.pages, display, report.images_copied, report.obsolete_removed
    )
}

pub fn exporting_line(pages: usize, display: &str) -> String {
    format!("Exporting {pages} page(s) to {display}…")
}

pub const EXPORT_CARD_TITLE: &str = "Export run";
pub const EXPORT_CARD_WIDTH_PX: f32 = 360.0;

#[derive(Clone, Debug)]
pub struct ExportRunCard {
    pub title: &'static str,
    pub sentence: String,
    pub width_px: f32,
    pub bar: &'static str,
}

/// The 360 px `Export run` card. The sentence is the same one the panel used.
pub fn export_run_card(pages: usize, display: &str, reduced_motion: bool) -> ExportRunCard {
    ExportRunCard {
        title: EXPORT_CARD_TITLE,
        sentence: exporting_line(pages, display),
        width_px: EXPORT_CARD_WIDTH_PX,
        bar: crate::motion::export_bar(reduced_motion),
    }
}

pub fn build_running(cmd: &AssetBuildCommand) -> String {
    format!("Running `{}`…", cmd.display())
}

pub const BUILD_IDLE: &str = "Build CSS/JS";
pub const BUILD_ALREADY: &str = "Build already running.";
pub const BUILD_STOPPED: &str = "Build thread stopped.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewView {
    Closed,
    NotBuilt,
    Building,
    Live,
    Stale { edits: u64 },
    Error,
}

pub fn preview_status(view: PreviewView, live_at: SystemTime) -> String {
    match view {
        PreviewView::Closed => "Preview closed · Ctrl+P".to_string(),
        PreviewView::NotBuilt => "Preview not built · Ctrl+P".to_string(),
        PreviewView::Building => "Building… (autosave)".to_string(),
        PreviewView::Live => format!("Preview live {}", clock_label(live_at)),
        PreviewView::Stale { edits } => format!("{edits} edits since last render"),
        PreviewView::Error => "Preview failed · Show issue".to_string(),
    }
}

pub fn kit_notes(report: &KitReport) -> Vec<String> {
    let mut notes = Vec::new();
    if !report.written.is_empty() {
        notes.push(format!("Wrote {} scaffold file(s)", report.written.len()));
    }
    if !report.skipped.is_empty() {
        notes.push(format!(
            "Skipped {} existing (use --force to overwrite)",
            report.skipped.len()
        ));
    }
    notes
}

pub fn template_notes(root: &Path, report: &TemplateReport) -> Vec<String> {
    let mut notes = Vec::new();
    let dest = templates::templates_dir(root);
    if !report.written.is_empty() {
        notes.push(format!(
            "Wrote to {}: {}",
            dest.display(),
            report.written.join(", ")
        ));
    }
    if !report.skipped.is_empty() {
        notes.push(format!(
            "Skipped existing (use --force to overwrite): {}",
            report.skipped.join(", ")
        ));
    }
    if !report.stale.is_empty() {
        notes.push(format!(
            "Out of date: {} (run init-templates --force to refresh)",
            report.stale.join(", ")
        ));
    }
    notes
}

pub fn seed_kit(root: &Path, project: &str) -> Result<Vec<String>, String> {
    let overlay = scaffold::overlay_if_present();
    let report = scaffold::seed_scaffold(
        root,
        scaffold::SeedOpts {
            force: false,
            project_name: Some(project),
            overlay: overlay.as_deref(),
        },
    )
    .map_err(|err| err.to_string())?;
    Ok(kit_notes(&report))
}

pub fn seed_template_files(root: &Path) -> Result<Vec<String>, String> {
    let report = templates::seed_templates(root, false, None).map_err(|err| err.to_string())?;
    Ok(template_notes(root, &report))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewWidth {
    Desktop,
    Tablet,
    Mobile,
}

impl PreviewWidth {
    pub fn px(self) -> u32 {
        match self {
            Self::Desktop => 1280,
            Self::Tablet => 768,
            Self::Mobile => 390,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Tablet => "Tablet",
            Self::Mobile => "Mobile",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreviewChrome {
    pub url: String,
    pub status: String,
    pub follow: bool,
    pub site_name: String,
    pub width: PreviewWidth,
}

#[cfg(test)]
mod tests {
    use super::*;
    use dd_siteforge_core::storage::save_site;

    fn list_files(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out.sort();
        out
    }

    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push(rel);
            }
        }
    }

    fn normalize(rel: &str, bytes: &[u8]) -> Vec<u8> {
        if rel != "sitemap.xml" {
            return bytes.to_vec();
        }
        let text = String::from_utf8_lossy(bytes);
        let mut out = String::new();
        let mut rest = text.as_ref();
        while let Some(start) = rest.find("<lastmod>") {
            out.push_str(&rest[..start]);
            out.push_str("<lastmod>");
            rest = &rest[start + "<lastmod>".len()..];
            if let Some(end) = rest.find("</lastmod>") {
                out.push_str("DATE");
                rest = &rest[end..];
            }
        }
        out.push_str(rest);
        out.into_bytes()
    }

    #[test]
    fn gui_export_matches_the_cli_tree() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        std::fs::create_dir_all(&root).unwrap();
        let site = Site::starter();
        save_site(root.join("site.json"), &site).unwrap();
        let ran = run_export(&site, &root, "./web/").unwrap();
        let cli = root.join("web-cli");
        let cli_report = export_site(&site, &cli, Some(&root)).unwrap();
        assert_eq!(ran.report.pages, cli_report.pages);
        assert_eq!(ran.report.wrote_404, cli_report.wrote_404);
        assert_eq!(ran.display, "./web/");
        let gui_files = list_files(&ran.output);
        let cli_files = list_files(&cli);
        assert_eq!(gui_files, cli_files);
        for rel in &gui_files {
            let left = normalize(rel, &std::fs::read(ran.output.join(rel)).unwrap());
            let right = normalize(rel, &std::fs::read(cli.join(rel)).unwrap());
            assert_eq!(left, right, "{rel}");
        }
        assert!(export_toast(&ran.report, &ran.display).starts_with("Exported "));
        assert_eq!(
            exporting_line(site.pages.len(), "./web/"),
            format!("Exporting {} page(s) to ./web/…", site.pages.len())
        );
    }

    #[test]
    fn export_path_errors_match_the_tui() {
        let dir = tempfile::tempdir().unwrap();
        let site = Site::starter();
        assert_eq!(
            run_export(&site, dir.path(), "  ").unwrap_err(),
            "Export path required."
        );
        assert_eq!(
            run_export(&site, dir.path(), "../outside").unwrap_err(),
            "Export path must stay inside the site directory."
        );
    }

    #[test]
    fn preview_status_uses_the_designed_sentences() {
        assert_eq!(
            preview_status(PreviewView::Closed, SystemTime::UNIX_EPOCH),
            "Preview closed · Ctrl+P"
        );
        assert_eq!(
            preview_status(PreviewView::Building, SystemTime::UNIX_EPOCH),
            "Building… (autosave)"
        );
        assert_eq!(
            preview_status(PreviewView::Stale { edits: 2 }, SystemTime::UNIX_EPOCH),
            "2 edits since last render"
        );
        assert_eq!(
            preview_status(PreviewView::Error, SystemTime::UNIX_EPOCH),
            "Preview failed · Show issue"
        );
        assert_eq!(
            preview_status(PreviewView::NotBuilt, SystemTime::UNIX_EPOCH),
            "Preview not built · Ctrl+P"
        );
    }

    #[test]
    fn followup_export_run_card_is_360_with_the_existing_sentence() {
        let card = export_run_card(3, "./web/", false);
        assert_eq!(card.title, EXPORT_CARD_TITLE);
        assert_eq!(card.title, "Export run");
        assert_eq!(card.width_px, EXPORT_CARD_WIDTH_PX);
        assert_eq!(card.width_px, 360.0);
        assert_eq!(card.sentence, "Exporting 3 page(s) to ./web/…");
        assert_eq!(card.bar, "indeterminate-bar");
        assert_eq!(export_run_card(1, "./web/", true).bar, "bar-40");
    }
}
