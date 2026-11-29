//! Three-way merge: the middle file is the base, left/right are the variants.
//! Each row is classified so the UI can offer "take left / take right".

use serde::{Deserialize, Serialize};
use similar::{capture_diff_slices, Algorithm, DiffOp};

use crate::textdiff;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MergeRequest {
    pub left: String,
    pub center: String,
    pub right: String,
    pub ignore_whitespace: bool,
    pub ignore_case: bool,
}

impl Default for MergeRequest {
    fn default() -> Self {
        Self {
            left: String::new(),
            center: String::new(),
            right: String::new(),
            ignore_whitespace: false,
            ignore_case: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRow {
    pub l: Option<String>,
    pub c: Option<String>,
    pub r: Option<String>,
    pub ln: Option<u32>,
    pub cn: Option<u32>,
    pub rn: Option<u32>,
    /// equal | leftChanged | rightChanged | bothSame | conflict | leftOnly | rightOnly
    pub k: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    pub rows: Vec<MergeRow>,
    pub conflicts: u32,
    pub left_changes: u32,
    pub right_changes: u32,
    pub center_path: String,
    pub center_encoding: String,
    pub center_eol: String,
}

struct Align {
    /// base index -> other index
    map: Vec<Option<usize>>,
    /// base boundary -> inserted other indexes
    ins: Vec<Vec<usize>>,
}

fn align(base_keys: &[String], other_keys: &[String]) -> Align {
    let mut a = Align {
        map: vec![None; base_keys.len()],
        ins: vec![Vec::new(); base_keys.len() + 1],
    };
    for op in capture_diff_slices(Algorithm::Patience, base_keys, other_keys) {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for i in 0..len {
                    a.map[old_index + i] = Some(new_index + i);
                }
            }
            DiffOp::Delete { .. } => {}
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => {
                for i in 0..new_len {
                    a.ins[old_index].push(new_index + i);
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                // Pair up replaced lines so the merge grid shows them side by side
                // instead of an unrelated delete + insert pair.
                let pair = old_len.min(new_len);
                for i in 0..pair {
                    a.map[old_index + i] = Some(new_index + i);
                }
                let boundary = (old_index + old_len).min(base_keys.len());
                for i in pair..new_len {
                    a.ins[boundary].push(new_index + i);
                }
            }
        }
    }
    a
}

fn norm(line: &str, ws: bool, ic: bool) -> String {
    let mut s = if ws {
        line.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        line.to_string()
    };
    if ic {
        s = s.to_lowercase();
    }
    s
}

pub fn compare(req: &MergeRequest) -> Result<MergeResult, String> {
    let left = textdiff::load(&req.left)?;
    let center = textdiff::load(&req.center)?;
    let right = textdiff::load(&req.right)?;

    let ck: Vec<String> = center
        .lines
        .iter()
        .map(|l| norm(l, req.ignore_whitespace, req.ignore_case))
        .collect();
    let lk: Vec<String> = left
        .lines
        .iter()
        .map(|l| norm(l, req.ignore_whitespace, req.ignore_case))
        .collect();
    let rk: Vec<String> = right
        .lines
        .iter()
        .map(|l| norm(l, req.ignore_whitespace, req.ignore_case))
        .collect();

    let al = align(&ck, &lk);
    let ar = align(&ck, &rk);

    let mut rows: Vec<MergeRow> = Vec::new();
    let mut conflicts = 0u32;
    let mut left_changes = 0u32;
    let mut right_changes = 0u32;

    let n = ck.len();
    for i in 0..=n {
        let li = &al.ins[i];
        let ri = &ar.ins[i];
        let maxn = li.len().max(ri.len());
        for j in 0..maxn {
            let lv = li.get(j).map(|&x| left.lines[x].clone());
            let rv = ri.get(j).map(|&x| right.lines[x].clone());
            let (k, is_conflict) = match (&lv, &rv) {
                (Some(a), Some(b)) => {
                    if a == b {
                        ("bothSame", false)
                    } else {
                        ("conflict", true)
                    }
                }
                (Some(_), None) => ("leftOnly", false),
                (None, Some(_)) => ("rightOnly", false),
                (None, None) => continue,
            };
            if is_conflict {
                conflicts += 1;
            } else if k == "leftOnly" {
                left_changes += 1;
            } else if k == "rightOnly" {
                right_changes += 1;
            }
            rows.push(MergeRow {
                ln: li.get(j).map(|&x| x as u32 + 1),
                cn: None,
                rn: ri.get(j).map(|&x| x as u32 + 1),
                l: lv,
                c: None,
                r: rv,
                k: k.into(),
            });
        }

        if i == n {
            break;
        }

        let cv = center.lines[i].clone();
        let lv = al.map[i].map(|x| left.lines[x].clone());
        let rv = ar.map[i].map(|x| right.lines[x].clone());

        let l_diff = match &lv {
            Some(v) => *v != cv,
            None => true,
        };
        let r_diff = match &rv {
            Some(v) => *v != cv,
            None => true,
        };

        let (k, is_conflict) = match (l_diff, r_diff) {
            (false, false) => ("equal", false),
            (true, false) => ("leftChanged", false),
            (false, true) => ("rightChanged", false),
            (true, true) => {
                if lv == rv {
                    ("bothSame", false)
                } else {
                    ("conflict", true)
                }
            }
        };

        if matches!(k, "leftChanged") {
            left_changes += 1;
        } else if matches!(k, "rightChanged") {
            right_changes += 1;
        } else if is_conflict {
            conflicts += 1;
        }

        rows.push(MergeRow {
            l: lv,
            c: Some(cv),
            r: rv,
            ln: al.map[i].map(|x| x as u32 + 1),
            cn: Some(i as u32 + 1),
            rn: ar.map[i].map(|x| x as u32 + 1),
            k: k.into(),
        });
    }

    Ok(MergeResult {
        rows,
        conflicts,
        left_changes,
        right_changes,
        center_path: req.center.clone(),
        center_encoding: center.encoding,
        center_eol: center.eol,
    })
}
