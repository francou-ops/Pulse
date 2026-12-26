use crate::models::{CacheStats, CoverArtPayload, LyricsPayload};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_COVER_CACHE_BYTES: u64 = 250 * 1024 * 1024; // 250 MB LRU limit
const DEFAULT_ACCENT_RGB: &str = "168, 85, 247"; // Subtle violet fallback

pub struct DiskCache {
    covers_dir: PathBuf,
    lyrics_dir: PathBuf,
}

impl DiskCache {
    pub fn new() -> Result<Self, String> {
        let base = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("com.pulse.music");
        Self::with_base_dir(base)
    }

    pub fn with_base_dir(base: PathBuf) -> Result<Self, String> {
        let covers_dir = base.join("covers");
        let lyrics_dir = base.join("lyrics");
        fs::create_dir_all(&covers_dir)
            .map_err(|e| format!("Error creando caché de portadas: {e}"))?;
        fs::create_dir_all(&lyrics_dir)
            .map_err(|e| format!("Error creando caché de letras: {e}"))?;
        Ok(Self {
            covers_dir,
            lyrics_dir,
        })
    }

    fn key_hash(key: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(key.as_bytes());
        hex::encode(hasher.finalize())
    }

    pub fn cover_url(&self, key: &str) -> Option<String> {
        let path = self.covers_dir.join(format!("{}.bin", Self::key_hash(key)));
        if !path.is_file() {return None;}
        reqwest::Url::from_file_path(path).ok().map(|u|u.to_string())
    }

    pub fn get_cover(&self, key: &str) -> Option<CoverArtPayload> {
        let hash = Self::key_hash(key);
        let img_path = self.covers_dir.join(format!("{hash}.bin"));
        let meta_path = self.covers_dir.join(format!("{hash}.meta"));
        let bytes = fs::read(&img_path).ok()?;
        let meta = fs::read_to_string(&meta_path).unwrap_or_default();
        let mut parts = meta.lines();
        let mime = parts.next().unwrap_or("image/jpeg");
        let accent_rgb = parts
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_ACCENT_RGB)
            .to_string();
        // Touch access time by updating metadata indirectly via rename/write not needed; mtime update keeps LRU fresh.
        let _ = fs::write(&meta_path, format!("{mime}\n{accent_rgb}"));
        Some(CoverArtPayload {
            data_url: format!("data:{mime};base64,{}", BASE64.encode(bytes)),
            accent_rgb,
        })
    }

    pub fn store_cover_file(&self, key: &str, bytes: &[u8], mime: &str) -> String {
        let accent_rgb = extract_dominant_accent(bytes).unwrap_or_else(|| DEFAULT_ACCENT_RGB.to_string());
        self.write_cover(key, bytes, mime, &accent_rgb);
        accent_rgb
    }

    pub fn store_cover_without_accent(&self, key: &str, bytes: &[u8], mime: &str) {
        self.write_cover(key, bytes, mime, "");
    }

    pub fn accent_for_cover(path: &Path) -> Option<String> {
        let metadata = fs::read_to_string(path.with_extension("meta")).unwrap_or_default();
        if let Some(accent) = metadata.lines().nth(1).filter(|accent| !accent.is_empty()) {
            return Some(accent.to_owned());
        }
        let bytes = fs::read(path).ok()?;
        extract_dominant_accent(&bytes)
    }

    fn write_cover(&self, key: &str, bytes: &[u8], mime: &str, accent_rgb: &str) {
        let hash = Self::key_hash(key);
        let img_path = self.covers_dir.join(format!("{hash}.bin"));
        let meta_path = self.covers_dir.join(format!("{hash}.meta"));
        let _ = fs::write(&img_path, bytes);
        let _ = fs::write(&meta_path, format!("{mime}\n{accent_rgb}"));
        self.evict_covers_if_needed();
    }

    pub fn put_cover(&self, key: &str, bytes: &[u8], mime: &str) -> CoverArtPayload {
        let accent_rgb = self.store_cover_file(key, bytes, mime);
        CoverArtPayload {
            data_url: format!("data:{mime};base64,{}", BASE64.encode(bytes)),
            accent_rgb,
        }
    }

    pub fn get_lyrics(&self, song_id: &str) -> Option<LyricsPayload> {
        let hash = Self::key_hash(song_id);
        let path = self.lyrics_dir.join(format!("{hash}.json"));
        let content = fs::read_to_string(path).ok()?;
        serde_json::from_str(&content).ok()
    }

    pub fn put_lyrics(&self, song_id: &str, lyrics: &LyricsPayload) {
        let hash = Self::key_hash(song_id);
        let path = self.lyrics_dir.join(format!("{hash}.json"));
        if let Ok(json) = serde_json::to_string(lyrics) {
            let _ = fs::write(path, json);
        }
    }

    pub fn stats(&self) -> CacheStats {
        let (cover_count, cover_bytes) = dir_stats(&self.covers_dir, "bin");
        let (lyrics_count, lyrics_bytes) = dir_stats(&self.lyrics_dir, "json");
        CacheStats {
            cover_count,
            lyrics_count,
            total_bytes: cover_bytes + lyrics_bytes,
        }
    }

    pub fn clear(&self) -> Result<(), String> {
        clear_dir(&self.covers_dir)?;
        clear_dir(&self.lyrics_dir)?;
        Ok(())
    }

    fn evict_covers_if_needed(&self) {
        let Ok(entries) = fs::read_dir(&self.covers_dir) else {
            return;
        };
        let mut items: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_bytes: u64 = 0;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("bin") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let len = meta.len();
                total_bytes += len;
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                items.push((path, len, modified));
            }
        }

        if total_bytes <= MAX_COVER_CACHE_BYTES {
            return;
        }

        items.sort_by_key(|item| item.2);
        for (path, len, _) in items {
            if total_bytes <= MAX_COVER_CACHE_BYTES * 8 / 10 {
                break;
            }
            let meta_path = path.with_extension("meta");
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(&meta_path);
            total_bytes = total_bytes.saturating_sub(len);
        }
    }
}

fn dir_stats(dir: &Path, ext: &str) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                bytes += meta.len();
                if path.extension().and_then(|e| e.to_str()) == Some(ext) {
                    count += 1;
                }
            }
        }
    }
    (count, bytes)
}

fn clear_dir(dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Error leyendo caché: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}

/// Extract a visually pleasing dominant accent color from cover art bytes.
/// Downsamples to 24x24 so this takes <1 ms and minimal memory.
fn extract_dominant_accent(bytes: &[u8]) -> Option<String> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.thumbnail_exact(24, 24).to_rgb8();

    let mut best_score: f32 = -1.0;
    let mut best_rgb: (u8, u8, u8) = (168, 85, 247);

    let mut sum_r: f32 = 0.0;
    let mut sum_g: f32 = 0.0;
    let mut sum_b: f32 = 0.0;
    let mut count: f32 = 0.0;

    // Group into coarse 32-level buckets to find the most vibrant dominant hue
    use std::collections::HashMap;
    let mut buckets: HashMap<(u8, u8, u8), (u32, f32, f32, f32)> = HashMap::new();

    for pixel in small.pixels() {
        let [r, g, b] = pixel.0;
        let rf = r as f32 / 255.0;
        let gf = g as f32 / 255.0;
        let bf = b as f32 / 255.0;

        sum_r += r as f32;
        sum_g += g as f32;
        sum_b += b as f32;
        count += 1.0;

        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let delta = max - min;
        let lum = (max + min) * 0.5;
        let sat = if delta == 0.0 {
            0.0
        } else {
            delta / (1.0 - (2.0 * lum - 1.0).abs()).max(0.001)
        };

        // Ignore near-black and near-white pixels
        if lum < 0.14 || lum > 0.88 {
            continue;
        }

        let key = (r / 32, g / 32, b / 32);
        let entry = buckets.entry(key).or_insert((0, 0.0, 0.0, 0.0));
        entry.0 += 1;
        entry.1 += r as f32;
        entry.2 += g as f32;
        entry.3 += b as f32;

        let _ = sat;
    }

    for (_, (n, sr, sg, sb)) in buckets {
        let avg_r = sr / n as f32;
        let avg_g = sg / n as f32;
        let avg_b = sb / n as f32;
        let rf = avg_r / 255.0;
        let gf = avg_g / 255.0;
        let bf = avg_b / 255.0;
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let delta = max - min;
        let lum = (max + min) * 0.5;
        let sat = if delta == 0.0 {
            0.0
        } else {
            delta / (1.0 - (2.0 * lum - 1.0).abs()).max(0.001)
        };

        let weight = (n as f32).sqrt() * (sat * 1.8 + 0.25) * (1.0 - (lum - 0.5).abs());
        if weight > best_score {
            best_score = weight;
            best_rgb = (avg_r as u8, avg_g as u8, avg_b as u8);
        }
    }

    if best_score < 0.0 && count > 0.0 {
        best_rgb = (
            (sum_r / count) as u8,
            (sum_g / count) as u8,
            (sum_b / count) as u8,
        );
    }

    // Gently boost brightness if too dark so glows remain legible on #0B0B0F
    let max_c = best_rgb.0.max(best_rgb.1).max(best_rgb.2) as f32;
    if max_c > 0.0 && max_c < 140.0 {
        let factor = 155.0 / max_c;
        best_rgb.0 = (best_rgb.0 as f32 * factor).min(255.0) as u8;
        best_rgb.1 = (best_rgb.1 as f32 * factor).min(255.0) as u8;
        best_rgb.2 = (best_rgb.2 as f32 * factor).min(255.0) as u8;
    }

    Some(format!("{}, {}, {}", best_rgb.0, best_rgb.1, best_rgb.2))
}


#[cfg(test)]
mod regressions {
    use super::*;

    #[test]
    fn deferred_cover_accent_matches_eager_and_keeps_cached_bytes() {
        use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
        use std::io::Cursor;

        let directory = tempfile::tempdir().unwrap();
        let cache = DiskCache::with_base_dir(directory.path().to_owned()).unwrap();
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(RgbImage::from_pixel(24, 24, Rgb([55, 100, 180])))
            .write_to(&mut bytes, ImageFormat::Png).unwrap();
        let eager = cache.store_cover_file("eager", bytes.get_ref(), "image/png");
        cache.store_cover_without_accent("lazy", bytes.get_ref(), "image/png");
        let path = reqwest::Url::parse(&cache.cover_url("lazy").unwrap()).unwrap()
            .to_file_path().unwrap();
        assert_eq!(DiskCache::accent_for_cover(&path), Some(eager));
        assert_eq!(fs::read(path).unwrap(), bytes.into_inner());
    }
}
