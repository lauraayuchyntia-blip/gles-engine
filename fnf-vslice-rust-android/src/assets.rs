use std::fs;
use std::path::{Path, PathBuf};

/// Manages reading bundled FNF V-Slice assets from internal app storage.
/// On Android, `extract_from_assets` reads `bundle_index.txt` from the APK AssetManager
/// and extracts files into `files_dir/assets/` once (or when version changes).
pub struct AssetStore {
    pub root: PathBuf,
    pub mods: crate::mods::ModManager,
}

impl AssetStore {
    pub fn new(root: PathBuf) -> Self {
        let base = root.parent().unwrap_or(&root);
        let mods = crate::mods::ModManager::scan(base);
        Self { root, mods }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.mods.resolve_asset(rel).unwrap_or_else(|| self.root.join(rel))
    }

    pub fn read_bytes(&self, rel: &str) -> Option<Vec<u8>> {
        let p = self.path(rel);
        fs::read(p).ok()
    }

    pub fn read_string(&self, rel: &str) -> Option<String> {
        let bytes = self.read_bytes(rel)?;
        String::from_utf8(bytes).ok()
    }

    pub fn exists(&self, rel: &str) -> bool {
        self.path(rel).exists()
    }

    pub fn list_songs(&self) -> Vec<String> {
        let dir = self.path("data/songs");
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                if e.path().is_dir() {
                    if let Some(name) = e.file_name().to_str() {
                        out.push(name.to_string());
                    }
                }
            }
        }
        for extra in self.mods.extra_songs() {
            if !out.contains(&extra) { out.push(extra); }
        }
        out.sort();
        if out.is_empty() {
            // Canonical Week 1 + Tutorial fallback order so menus always render
            out = vec![
                "bopeebo".into(),
                "fresh".into(),
                "dad-battle".into(),
                "tutorial".into(),
            ];
        }
        out
    }

    pub fn ensure_dir(p: &Path) {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
    }
}

#[cfg(target_os = "android")]
pub fn sync_apk_assets(app: &android_activity::AndroidApp) -> PathBuf {
    use std::ffi::CString;
    let base = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp/fnf_vslice"));
    let dest_root = base.join("vslice_assets");
    let _ = fs::create_dir_all(&dest_root);

    let am = app.asset_manager();
    let index_name = CString::new("vslice/bundle_index.txt").unwrap();
    let Some(mut index_asset) = am.open(&index_name) else {
        log::warn!("vslice/bundle_index.txt not found in APK assets");
        return dest_root;
    };
    let Ok(index_bytes) = index_asset.buffer() else {
        return dest_root;
    };
    let Ok(index_str) = std::str::from_utf8(index_bytes) else {
        return dest_root;
    };

    let marker = dest_root.join(".bundle_hash");
    let current_hash = format!("{}", index_str.len());
    if fs::read_to_string(&marker).ok().as_deref() == Some(current_hash.as_str()) {
        return dest_root;
    }

    for line in index_str.lines() {
        let rel = line.trim();
        if rel.is_empty() || rel.starts_with('#') {
            continue;
        }
        let apk_path = format!("vslice/{rel}");
        let Ok(cpath) = CString::new(apk_path) else {
            continue;
        };
        if let Some(mut asset) = am.open(&cpath) {
            if let Ok(buf) = asset.buffer() {
                let target = dest_root.join(rel);
                AssetStore::ensure_dir(&target);
                if let Err(e) = fs::write(&target, buf) {
                    log::warn!("Failed extracting {rel}: {e}");
                }
            }
        }
    }
    let _ = fs::write(&marker, current_hash);
    log::info!("Extracted V-Slice assets to {:?}", dest_root);
    dest_root
}
