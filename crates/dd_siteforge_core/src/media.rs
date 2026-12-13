//! Files in `source/images` and the site fields that point at them.
//!
//! The list is the directory. A replace writes new bytes over one of those
//! files and keeps its name, so every `assets/images/…` reference stays put.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::export::join_inside;
use crate::model::Site;
use crate::og_image::{self, source_image_rel};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryImage {
    /// Path relative to `source/images`, with `/` separators.
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// `page · block` labels, in walk order, without duplicates.
    pub uses: Vec<String>,
}

/// Image files under `site_root/source/images`, skipping dotfiles.
///
/// Each file includes the pages and blocks whose saved values point at it.
pub fn list(site_root: &Path, site: &Site) -> Vec<LibraryImage> {
    let images = site_root.join("source").join("images");
    let mut names = Vec::new();
    collect_files(&images, "", &mut names);
    names.sort();
    let uses = image_uses(site);
    names
        .into_iter()
        .map(|name| {
            let (width, height) = header_size(&images.join(&name));
            let mut places = Vec::new();
            for (rel, place) in &uses {
                if rel == &name && !places.contains(place) {
                    places.push(place.clone());
                }
            }
            LibraryImage {
                name,
                width,
                height,
                uses: places,
            }
        })
        .collect()
}

/// Overwrite `source/images/{name}` with `source` when the extension matches.
pub fn replace_file(site_root: &Path, name: &str, source: &Path) -> Result<(), String> {
    let images = site_root.join("source").join("images");
    let dest = join_inside(&images, name)
        .ok_or_else(|| "That image is outside source/images.".to_string())?;
    if !dest.is_file() {
        return Err(format!("{name} is not in the media library."));
    }
    let wanted = extension_of(&dest);
    let got = extension_of(source);
    if wanted.is_empty() || wanted != got {
        return Err(format!("Replacement must be a .{wanted} file."));
    }
    let bytes = fs::read(source).map_err(|err| format!("Replace failed: {err}"))?;
    let tmp = dest.with_extension(format!("{wanted}.siteforge-tmp"));
    fs::write(&tmp, &bytes).map_err(|err| format!("Replace failed: {err}"))?;
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Replace failed: {err}"));
    }
    Ok(())
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn collect_files(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(raw) = entry.file_name().into_string() else {
            continue;
        };
        if raw.starts_with('.') || raw.contains('\n') || raw.contains('\\') {
            continue;
        }
        let name = if prefix.is_empty() {
            raw
        } else {
            format!("{prefix}/{raw}")
        };
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, &name, out);
        } else if path.is_file() {
            out.push(name);
        }
    }
}

fn header_size(path: &Path) -> (Option<u32>, Option<u32>) {
    let Ok(mut file) = fs::File::open(path) else {
        return (None, None);
    };
    let mut buf = vec![0u8; 256 * 1024];
    let Ok(read) = file.read(&mut buf) else {
        return (None, None);
    };
    buf.truncate(read);
    match og_image::raster_size(&buf) {
        Some(size) => (Some(size.width), Some(size.height)),
        None => (None, None),
    }
}

fn image_uses(site: &Site) -> Vec<(String, String)> {
    let Ok(value) = serde_json::to_value(site) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let ctx = Walk {
        page: String::new(),
        block: String::new(),
        in_page: false,
        at_root: true,
    };
    walk(&value, &ctx, &mut out);
    out
}

#[derive(Clone)]
struct Walk {
    page: String,
    block: String,
    in_page: bool,
    at_root: bool,
}

fn walk(value: &Value, ctx: &Walk, out: &mut Vec<(String, String)>) {
    let Value::Object(map) = value else {
        if let Value::Array(items) = value {
            for item in items {
                walk(item, ctx, out);
            }
        }
        return;
    };
    let mut ctx = ctx.clone();
    if ctx.in_page && map.contains_key("nodes") {
        if let Some(slug) = map.get("slug").and_then(Value::as_str) {
            ctx.page = slug.to_string();
        }
    }
    if let Some(kind) = map.get("node_type").and_then(Value::as_str) {
        ctx.block = kind.to_string();
    }
    if let Some(kind) = map.get("component_type").and_then(Value::as_str) {
        ctx.block = kind.to_string();
    }
    for (key, child) in map {
        let mut next = ctx.clone();
        next.at_root = false;
        if key == "pages" {
            next.in_page = true;
        } else if ctx.at_root && key == "header" {
            next.page = "header".to_string();
            next.block = "header".to_string();
        } else if ctx.at_root && key == "footer" {
            next.page = "footer".to_string();
            next.block = "footer".to_string();
        }
        if let Some(rel) = child.as_str().and_then(source_image_rel) {
            out.push((rel.to_string(), place(&next, key)));
            continue;
        }
        walk(child, &next, out);
    }
}

fn place(ctx: &Walk, key: &str) -> String {
    let page = if ctx.page.is_empty() {
        "site"
    } else {
        &ctx.page
    };
    let block = if !ctx.block.is_empty() {
        ctx.block.as_str()
    } else if key == "default_og_image" {
        "share image"
    } else {
        key
    };
    format!("{page} · {block}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(prefix: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("dd_media_{prefix}_{n}"));
        fs::create_dir_all(path.join("source/images")).unwrap();
        path
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H',
            b'D', b'R',
        ];
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 2, 0, 0, 0]);
        bytes
    }

    #[test]
    fn library_lists_files_and_where_the_starter_uses_them() {
        let root = tmp("list");
        let images = root.join("source/images");
        fs::write(images.join("hero.jpg"), png(8, 6)).unwrap();
        fs::write(images.join(".gitkeep"), b"keep").unwrap();
        fs::write(images.join("extra.png"), png(4, 4)).unwrap();
        let site = Site::starter();
        let listed = list(&root, &site);
        assert!(listed.iter().all(|file| !file.name.starts_with('.')));
        let hero = listed.iter().find(|file| file.name == "hero.jpg").unwrap();
        assert_eq!(hero.width, Some(8));
        assert_eq!(hero.height, Some(6));
        assert!(
            hero.uses.iter().any(|place| place == "index · hero"),
            "{:?}",
            hero.uses
        );
        let extra = listed.iter().find(|file| file.name == "extra.png").unwrap();
        assert!(extra.uses.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn replace_keeps_the_name_and_rejects_a_different_extension() {
        let root = tmp("replace");
        let images = root.join("source/images");
        fs::write(images.join("hero.jpg"), png(8, 6)).unwrap();
        let png_path = images.join("other.png");
        fs::write(&png_path, png(2, 2)).unwrap();
        let err = replace_file(&root, "hero.jpg", &png_path).unwrap_err();
        assert!(err.contains("must be a .jpg file"), "{err}");
        assert!(replace_file(&root, "../secret.jpg", &png_path).is_err());
        let wider = root.join("wider.jpg");
        fs::write(&wider, png(20, 10)).unwrap();
        replace_file(&root, "hero.jpg", &wider).unwrap();
        let site = Site::starter();
        let hero = list(&root, &site)
            .into_iter()
            .find(|file| file.name == "hero.jpg")
            .unwrap();
        assert_eq!((hero.width, hero.height), (Some(20), Some(10)));
        assert!(hero.uses.iter().any(|place| place == "index · hero"));
        let _ = fs::remove_dir_all(&root);
    }
}
