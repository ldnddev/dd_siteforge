//! Saved copies of `site.json`, kept beside the 20-step undo stack.
//!
//! A checkpoint writes one snapshot. Restoring a snapshot replaces the open
//! site only after the caller confirms.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;

use crate::model::{Site, unix_secs_to_ymd};

/// Newest snapshots stay. Older files past this count are deleted.
pub const REVISION_CAP: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub id: String,
    pub label: String,
}

pub fn revisions_dir(site_json: &Path) -> PathBuf {
    site_json
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(".siteforge")
        .join("revisions")
}

/// Copy the site file that was just written. The same bytes are kept once.
pub fn record_saved_file(site_json: &Path) -> anyhow::Result<()> {
    let bytes =
        fs::read(site_json).with_context(|| format!("failed to read '{}'", site_json.display()))?;
    store_bytes(site_json, &bytes)
}

/// Keep the open site before a restore replaces it.
pub fn remember_site(site_json: &Path, site: &Site) -> anyhow::Result<()> {
    let bytes = serde_json::to_string_pretty(site).context("failed to serialize site to JSON")?;
    store_bytes(site_json, bytes.as_bytes())
}

pub fn list_revisions(site_json: &Path) -> Vec<Revision> {
    let mut ids = revision_ids(&revisions_dir(site_json));
    ids.sort_by(|left, right| revision_key(right).cmp(&revision_key(left)));
    ids.into_iter()
        .map(|id| Revision {
            label: label_from_id(&id),
            id,
        })
        .collect()
}

pub fn load_revision(site_json: &Path, id: &str) -> anyhow::Result<Site> {
    let path = revision_path(site_json, id)?;
    let json = fs::read_to_string(&path)
        .with_context(|| format!("failed to read revision '{}'", path.display()))?;
    serde_json::from_str(&json).context("failed to parse site JSON")
}

fn store_bytes(site_json: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let dir = revisions_dir(site_json);
    fs::create_dir_all(&dir).with_context(|| format!("failed to create '{}'", dir.display()))?;
    let mut ids = revision_ids(&dir);
    ids.sort_by(|left, right| revision_key(left).cmp(&revision_key(right)));
    if let Some(newest) = ids.last() {
        let path = dir.join(newest);
        if fs::read(&path).ok().as_deref() == Some(bytes) {
            return Ok(());
        }
    }
    let mut stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut id = format!("{stamp}.json");
    while dir.join(&id).exists() {
        stamp += 1;
        id = format!("{stamp}.json");
    }
    let dest = dir.join(&id);
    fs::write(&dest, bytes).with_context(|| format!("failed to write '{}'", dest.display()))?;
    ids.push(id);
    while ids.len() > REVISION_CAP {
        let oldest = ids.remove(0);
        let _ = fs::remove_file(dir.join(oldest));
    }
    Ok(())
}

fn revision_ids(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if path.is_file() && name.ends_with(".json") && revision_key(&name) > 0 {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}

fn revision_path(site_json: &Path, id: &str) -> anyhow::Result<PathBuf> {
    if !id.ends_with(".json") || id.contains('/') || id.contains('\\') || id.contains("..") {
        anyhow::bail!("That revision is not a site snapshot.");
    }
    let path = revisions_dir(site_json).join(id);
    if !path.is_file() {
        anyhow::bail!("That revision is missing.");
    }
    Ok(path)
}

fn revision_key(id: &str) -> u128 {
    id.trim_end_matches(".json").parse().unwrap_or(0)
}

fn label_from_id(id: &str) -> String {
    let secs = (revision_key(id) / 1_000_000_000) as u64;
    let (year, month, day) = unix_secs_to_ymd(secs);
    let clock = secs % 86_400;
    let hour = clock / 3_600;
    let minute = (clock % 3_600) / 60;
    let second = clock % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::save_site;
    use std::thread;
    use std::time::Duration;

    fn temp_site() -> (PathBuf, PathBuf) {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dd_revisions_{n}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("site.json");
        save_site(&path, &Site::starter()).unwrap();
        (dir, path)
    }

    #[test]
    fn a_second_save_of_the_same_bytes_does_not_add_a_snapshot() {
        let (dir, path) = temp_site();
        record_saved_file(&path).unwrap();
        record_saved_file(&path).unwrap();
        assert_eq!(list_revisions(&path).len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_newest_twenty_snapshots_stay_and_one_loads() {
        let (dir, path) = temp_site();
        for n in 0..21 {
            let mut site = Site::starter();
            site.name = format!("Revision {n}");
            save_site(&path, &site).unwrap();
            record_saved_file(&path).unwrap();
            thread::sleep(Duration::from_millis(2));
        }
        let listed = list_revisions(&path);
        assert_eq!(listed.len(), REVISION_CAP);
        let newest = load_revision(&path, &listed[0].id).unwrap();
        assert_eq!(newest.name, "Revision 20");
        let oldest = load_revision(&path, &listed[REVISION_CAP - 1].id).unwrap();
        assert_eq!(oldest.name, "Revision 1");
        assert!(listed[0].label.contains("UTC"));
        let _ = fs::remove_dir_all(dir);
    }
}
