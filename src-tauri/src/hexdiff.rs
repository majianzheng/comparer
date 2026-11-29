//! Byte level comparison. Files are memory-mapped for scanning, and the UI
//! fetches small windows on demand so even multi-GB files stay responsive.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HexRequest {
    pub left: String,
    pub right: String,
    pub offset: u64,
    pub len: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HexPage {
    pub offset: u64,
    pub left: Vec<u8>,
    pub right: Vec<u8>,
    pub left_size: u64,
    pub right_size: u64,
}

fn file_size(path: &str) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn read_range(path: &str, offset: u64, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut file = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return out,
    };
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return out;
    }
    out.reserve(len);
    let _ = file.take(len as u64).read_to_end(&mut out);
    out
}

pub fn page(req: &HexRequest) -> HexPage {
    let len = req.len.min(1024 * 1024) as usize;
    HexPage {
        offset: req.offset,
        left: read_range(&req.left, req.offset, len),
        right: read_range(&req.right, req.offset, len),
        left_size: file_size(&req.left),
        right_size: file_size(&req.right),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HexStats {
    pub left_size: u64,
    pub right_size: u64,
    pub differing_bytes: u64,
    pub first_diff: Option<u64>,
}

fn mmap_file(path: &str) -> Option<memmap2::Mmap> {
    let file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    unsafe { memmap2::Mmap::map(&file).ok() }
}

pub fn stats(left: &str, right: &str) -> HexStats {
    let la = file_size(left);
    let lb = file_size(right);
    let ma = mmap_file(left);
    let mb = mmap_file(right);
    let mut differing = 0u64;
    let mut first = None;

    if let (Some(a), Some(b)) = (&ma, &mb) {
        let n = a.len().min(b.len());
        let mut i = 0usize;
        while i < n {
            let end = (i + 64 * 1024).min(n);
            if a[i..end] != b[i..end] {
                for j in i..end {
                    if a[j] != b[j] {
                        differing += 1;
                        if first.is_none() {
                            first = Some(j as u64);
                        }
                    }
                }
            }
            i = end;
        }
        if a.len() != b.len() {
            let (long, short) = if a.len() > b.len() { (a.len(), b.len()) } else { (b.len(), a.len()) };
            differing += (long - short) as u64;
            if first.is_none() && long > short {
                first = Some(short as u64);
            }
        }
    } else {
        // One of the files is empty (or unreadable): every byte of the other counts.
        let long = la.max(lb);
        differing = long;
        if long > 0 {
            first = Some(0);
        }
    }

    HexStats {
        left_size: la,
        right_size: lb,
        differing_bytes: differing,
        first_diff: first,
    }
}

/// Finds the next (dir > 0) or previous (dir < 0) differing byte offset.
pub fn next_diff(left: &str, right: &str, from: u64, dir: i32) -> Option<u64> {
    let la = file_size(left);
    let lb = file_size(right);
    let ma = mmap_file(left);
    let mb = mmap_file(right);

    let (a, b): (&[u8], &[u8]) = match (&ma, &mb) {
        (Some(x), Some(y)) => (&x[..], &y[..]),
        _ => {
            // Degenerate case: one side is empty.
            let (short, long) = (la.min(lb), la.max(lb));
            if short == long {
                return None;
            }
            return if dir >= 0 {
                if from <= short {
                    Some(short)
                } else {
                    None
                }
            } else if from > short {
                Some(short)
            } else {
                None
            };
        }
    };

    let n = a.len().min(b.len());

    if dir >= 0 {
        let start = (from as usize).min(n);
        for i in start..n {
            if a[i] != b[i] {
                return Some(i as u64);
            }
        }
        if a.len() != b.len() {
            return Some(n as u64);
        }
        None
    } else {
        let end = (from as usize).min(n);
        if end > 0 {
            for i in (0..end).rev() {
                if a[i] != b[i] {
                    return Some(i as u64);
                }
            }
        }
        if a.len() != b.len() && from > n as u64 {
            return Some(n as u64);
        }
        None
    }
}
