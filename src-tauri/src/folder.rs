//! Recursive folder comparison. Both trees are walked once, merged by relative
//! path, then equal-sized candidates are hashed in parallel with BLAKE3.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

use rayon::prelude::*;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FolderOptions {
    pub recursive: bool,
    /// "sizeTime" | "size" | "content"
    pub compare_mode: String,
    pub filters: Vec<String>,
    pub show_hidden: bool,
    pub ignore_case_names: bool,
}

impl Default for FolderOptions {
    fn default() -> Self {
        Self {
            recursive: true,
            compare_mode: "sizeTime".into(),
            filters: Vec::new(),
            show_hidden: false,
            ignore_case_names: false,
        }
    }
}

struct FilterSet {
    set: Option<globset::GlobSet>,
}

impl FilterSet {
    fn new(patterns: &[String]) -> Self {
        let mut builder = globset::GlobSetBuilder::new();
        let mut any = false;
        for raw in patterns {
            let p = raw.trim();
            if p.is_empty() {
                continue;
            }
            let pat = if p.contains('*') || p.contains('?') || p.contains('[') {
                p.to_string()
            } else {
                format!("*{p}*")
            };
            if let Ok(glob) = globset::GlobBuilder::new(&pat)
                .case_insensitive(true)
                .literal_separator(false)
                .build()
            {
                builder.add(glob);
                any = true;
            }
        }
        Self {
            set: if any { builder.build().ok() } else { None },
        }
    }

    fn matches(&self, rel: &str) -> bool {
        match &self.set {
            Some(s) => s.is_match(rel),
            None => false,
        }
    }

    fn active(&self) -> bool {
        self.set.is_some()
    }
}

#[derive(Debug, Clone)]
struct Side {
    rel: String,
    size: u64,
    mtime: i64,
    is_dir: bool,
    hash: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideMeta {
    pub size: u64,
    pub mtime: i64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub rel: String,
    pub name: String,
    pub depth: u32,
    pub is_dir: bool,
    pub status: String,
    pub left: Option<SideMeta>,
    pub right: Option<SideMeta>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStats {
    pub total: u32,
    pub same: u32,
    pub differ: u32,
    pub left_only: u32,
    pub right_only: u32,
    pub conflict: u32,
    pub left_size: u64,
    pub right_size: u64,
    pub left_files: u32,
    pub right_files: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderCompareResult {
    pub left_root: String,
    pub right_root: String,
    pub entries: Vec<FolderEntry>,
    pub stats: FolderStats,
    pub elapsed_ms: u64,
}

fn norm_key(rel: &str, ignore_case: bool) -> String {
    if ignore_case {
        rel.to_lowercase()
    } else {
        rel.to_string()
    }
}

fn rel_string(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn scan(root: &Path, opts: &FolderOptions, filters: &FilterSet) -> Result<BTreeMap<String, Side>, String> {
    if !root.is_dir() {
        return Err(format!("不是有效的文件夹：{}", root.display()));
    }
    let max_depth = if opts.recursive { usize::MAX } else { 1 };
    let mut map: BTreeMap<String, Side> = BTreeMap::new();

    let walker = WalkDir::new(root)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter();

    for item in walker.filter_entry(|e| {
        if e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        if !opts.show_hidden && name.starts_with('.') {
            return false;
        }
        if filters.active() {
            let rel = e
                .path()
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if filters.matches(&rel) {
                return false;
            }
        }
        true
    }) {
        let entry = match item {
            Ok(e) => e,
            Err(_) => continue,
        };
        if entry.depth() == 0 {
            continue;
        }
        let rel = rel_string(root, entry.path());
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let key = norm_key(&rel, opts.ignore_case_names);
        map.insert(
            key,
            Side {
                rel,
                size: if is_dir { 0 } else { meta.len() },
                mtime,
                is_dir,
                hash: None,
            },
        );
    }
    Ok(map)
}

fn hash_file(path: &Path) -> Option<u64> {
    let mut file = fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let bytes = digest.as_bytes();
    let mut v = [0u8; 8];
    v.copy_from_slice(&bytes[..8]);
    Some(u64::from_le_bytes(v))
}

fn diff_ms(a: i64, b: i64) -> i64 {
    (a - b).abs()
}

pub fn compare(left: &str, right: &str, opts: &FolderOptions) -> Result<FolderCompareResult, String> {
    let started = std::time::Instant::now();
    let lroot = PathBuf::from(left);
    let rroot = PathBuf::from(right);
    let filters = FilterSet::new(&opts.filters);

    let (lmap, rmap) = rayon::join(|| scan(&lroot, opts, &filters), || scan(&rroot, opts, &filters));
    let mut lmap = lmap?;
    let mut rmap = rmap?;

    // Hash candidates in parallel when the user asked for content comparison.
    if opts.compare_mode == "content" {
        let pairs: Vec<(String, PathBuf, PathBuf)> = lmap
            .iter()
            .filter_map(|(k, l)| {
                let r = rmap.get(k)?;
                if l.is_dir || r.is_dir || l.size != r.size {
                    return None;
                }
                Some((k.clone(), lroot.join(&l.rel), rroot.join(&r.rel)))
            })
            .collect();

        let hashes: Vec<(String, Option<u64>, Option<u64>)> = pairs
            .par_iter()
            .map(|(k, lp, rp)| (k.clone(), hash_file(lp), hash_file(rp)))
            .collect();

        for (k, lh, rh) in hashes {
            if let Some(side) = lmap.get_mut(&k) {
                side.hash = lh;
            }
            if let Some(side) = rmap.get_mut(&k) {
                side.hash = rh;
            }
        }
    }

    let mut keys: BTreeSet<String> = BTreeSet::new();
    keys.extend(lmap.keys().cloned());
    keys.extend(rmap.keys().cloned());

    let mut entries: Vec<FolderEntry> = Vec::with_capacity(keys.len());
    let mut stats = FolderStats::default();

    for key in &keys {
        let l = lmap.get(key);
        let r = rmap.get(key);
        let rel = l
            .map(|s| s.rel.clone())
            .or_else(|| r.map(|s| s.rel.clone()))
            .unwrap_or_else(|| key.clone());
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let depth = rel.matches('/').count() as u32;
        let is_dir = l.map(|s| s.is_dir).or_else(|| r.map(|s| s.is_dir)).unwrap_or(false);

        let status = match (l, r) {
            (Some(a), Some(b)) => {
                if a.is_dir && b.is_dir {
                    "same".to_string()
                } else if a.is_dir != b.is_dir {
                    "conflict".to_string()
                } else if a.size != b.size {
                    "differ".to_string()
                } else {
                    match opts.compare_mode.as_str() {
                        "content" => match (a.hash, b.hash) {
                            (Some(x), Some(y)) if x == y => "same".to_string(),
                            (Some(_), Some(_)) => "differ".to_string(),
                            _ => "same".to_string(),
                        },
                        "size" => "same".to_string(),
                        _ => {
                            if diff_ms(a.mtime, b.mtime) > 2000 {
                                if a.mtime > b.mtime {
                                    "newerLeft".to_string()
                                } else {
                                    "newerRight".to_string()
                                }
                            } else {
                                "same".to_string()
                            }
                        }
                    }
                }
            }
            (Some(_), None) => "leftOnly".to_string(),
            (None, Some(_)) => "rightOnly".to_string(),
            (None, None) => continue,
        };

        match status.as_str() {
            "same" => {
                if !is_dir {
                    stats.same += 1;
                }
            }
            "differ" | "newerLeft" | "newerRight" => {
                stats.differ += 1;
            }
            "leftOnly" => stats.left_only += 1,
            "rightOnly" => stats.right_only += 1,
            "conflict" => stats.conflict += 1,
            _ => {}
        }

        if let Some(a) = l {
            if !a.is_dir {
                stats.left_size += a.size;
                stats.left_files += 1;
            }
        }
        if let Some(b) = r {
            if !b.is_dir {
                stats.right_size += b.size;
                stats.right_files += 1;
            }
        }

        entries.push(FolderEntry {
            rel,
            name,
            depth,
            is_dir,
            status,
            left: l.map(|s| SideMeta {
                size: s.size,
                mtime: s.mtime,
                is_dir: s.is_dir,
            }),
            right: r.map(|s| SideMeta {
                size: s.size,
                mtime: s.mtime,
                is_dir: s.is_dir,
            }),
        });
    }

    // Propagate differences up to parent folders so collapsed trees still show it.
    let mut dirty: HashMap<String, ()> = HashMap::new();
    for e in &entries {
        if matches!(e.status.as_str(), "differ" | "newerLeft" | "newerRight" | "leftOnly" | "rightOnly" | "conflict") {
            let mut path = e.rel.clone();
            while let Some(idx) = path.rfind('/') {
                path.truncate(idx);
                if dirty.insert(path.clone(), ()).is_some() {
                    break;
                }
            }
        }
    }
    for e in &mut entries {
        if e.is_dir && e.status == "same" && dirty.contains_key(&e.rel) {
            e.status = "differ".into();
        }
    }

    stats.total = entries.len() as u32;

    Ok(FolderCompareResult {
        left_root: left.to_string(),
        right_root: right.to_string(),
        entries,
        stats,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}
