//! 图片像素级比较。
//!
//! 放在 Rust 里做而不是前端 canvas：asset 协议的图片在 WebView 里会污染画布，
//! getImageData 抛 SecurityError（表现为「image diff failed」），
//! 而且大图在 JS 里逐像素也要慢一个数量级。

use image::{imageops, RgbaImage};
use serde::Serialize;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 差值图最长边上限：再大对判断没有帮助，只会拖慢 PNG 编码
const MAX_DIM: u32 = 2400;
/// 单通道差超过这个值才算「不同像素」（抗压缩噪声）
const TOL: i32 = 8;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageDiffResult {
    /// 差值图（PNG）在临时目录里的路径，前端用 asset 协议直接显示
    pub path: String,
    pub changed: u32,
    pub width: u32,
    pub height: u32,
    pub left_width: u32,
    pub left_height: u32,
    pub right_width: u32,
    pub right_height: u32,
    pub same_size: bool,
}

fn open(path: &str) -> Result<RgbaImage, String> {
    // 按内容而不是扩展名解码：改过名的图片（.dat/.bin）也能比
    let bytes = std::fs::read(path).map_err(|e| format!("无法读取图片：{e}"))?;
    let img = image::load_from_memory(&bytes)
        .or_else(|_| image::open(path))
        .map_err(|e| format!("无法解码图片：{e}"))?;
    Ok(img.to_rgba8())
}

/// 清掉上一次运行留下的差值图，避免临时目录里堆一堆 PNG。
fn sweep() {
    let dir = std::env::temp_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    let now = SystemTime::now();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("comparer-imgdiff-") || !name.ends_with(".png") {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .map(|d| d.as_secs() > 3600)
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn temp_path() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("comparer-imgdiff-{stamp}.png"))
}

pub fn diff(left: &str, right: &str) -> Result<ImageDiffResult, String> {
    sweep();
    let a = open(left)?;
    let b = open(right)?;
    let (lw, lh) = (a.width(), a.height());
    let (rw, rh) = (b.width(), b.height());
    let same_size = lw == rw && lh == rh;

    // 尺寸不同时统一画布（保持直接拉伸，差值图只用于定位“哪里不一样”）
    let max_w = lw.max(rw);
    let max_h = lh.max(rh);
    let scale = (MAX_DIM as f32 / max_w.max(max_h).max(1) as f32).min(1.0);
    let w = ((max_w as f32 * scale).round() as u32).max(1);
    let h = ((max_h as f32 * scale).round() as u32).max(1);

    let fit = |img: &RgbaImage| -> RgbaImage {
        if img.width() == w && img.height() == h {
            img.clone()
        } else {
            imageops::resize(img, w, h, imageops::FilterType::Triangle)
        }
    };
    let a = fit(&a);
    let b = fit(&b);

    let mut out = RgbaImage::new(w, h);
    let mut changed = 0u32;
    for (x, y, pa) in a.enumerate_pixels() {
        let pb = b.get_pixel(x, y);
        let dr = (pa[0] as i32 - pb[0] as i32).abs();
        let dg = (pa[1] as i32 - pb[1] as i32).abs();
        let db = (pa[2] as i32 - pb[2] as i32).abs();
        let da = (pa[3] as i32 - pb[3] as i32).abs();
        let d = dr.max(dg).max(db).max(da);
        if d > TOL {
            changed += 1;
        }
        let lum = (pa[0] as f32 + pa[1] as f32 + pa[2] as f32) / 3.0;
        let base = lum * 0.22;
        let hot = (d as f32) * 1.5;
        let px = out.get_pixel_mut(x, y);
        px[0] = (base + hot).min(255.0) as u8;
        px[1] = base.min(255.0) as u8;
        px[2] = (base * 1.15).min(255.0) as u8;
        px[3] = 255;
    }

    let path = temp_path();
    out.save(&path)
        .map_err(|e| format!("无法写入差值图：{e}"))?;

    Ok(ImageDiffResult {
        path: path.to_string_lossy().to_string(),
        changed,
        width: w,
        height: h,
        left_width: lw,
        left_height: lh,
        right_width: rw,
        right_height: rh,
        same_size,
    })
}
