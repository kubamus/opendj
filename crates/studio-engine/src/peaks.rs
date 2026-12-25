//! Waveform overviews of audio files for the Arrangement and the sample
//! editor: how loud each hundredth of a second is, read once per file on a
//! thread of its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Peaks per second of audio.
pub const RATE: f64 = 100.0;

/// A file's overview: the loudest sample in each 1/[`RATE`] s, 0..255.
pub struct Peaks {
    pub peaks: Vec<u8>,
}

impl Peaks {
    /// The loudest peak from second `a` to second `b`, 0..1 (0 outside
    /// the file).
    pub fn max(&self, a: f64, b: f64) -> f32 {
        let (a, b) = (a.min(b), a.max(b));
        let i = (a * RATE).floor().max(0.0) as usize;
        let j = ((b * RATE).ceil().max(0.0) as usize).max(i + 1);
        self.peaks
            .get(i.min(self.peaks.len())..j.min(self.peaks.len()))
            .and_then(|s| s.iter().max())
            .map_or(0.0, |&p| p as f32 / 255.0)
    }
}

enum Entry {
    Reading,
    Done(Arc<Peaks>),
    Failed,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Entry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

static VERSION: AtomicU64 = AtomicU64::new(0);

/// Goes up each time a file's overview is ready, so the view redraws.
pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

/// `path`'s overview when it has been read; the first ask starts reading.
pub fn get(path: &Path) -> Option<Arc<Peaks>> {
    let mut c = cache().lock().ok()?;
    match c.get(path) {
        Some(Entry::Done(p)) => return Some(p.clone()),
        Some(_) => return None,
        None => {}
    }
    c.insert(path.to_path_buf(), Entry::Reading);
    drop(c);
    if let Some(q) = queue() {
        let _ = q.lock().map(|q| q.send(path.to_path_buf()));
    }
    None
}

/// Files wait their turn and are read one at a time, so opening a long
/// set doesn't decode every file at once.
fn queue() -> Option<&'static Mutex<std::sync::mpsc::Sender<PathBuf>>> {
    static QUEUE: OnceLock<Option<Mutex<std::sync::mpsc::Sender<PathBuf>>>> = OnceLock::new();
    QUEUE
        .get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
            std::thread::Builder::new()
                .name("studio-peaks".into())
                .spawn(move || {
                    for path in rx {
                        let entry = match read(&path) {
                            Ok(p) => Entry::Done(Arc::new(p)),
                            Err(_) => Entry::Failed,
                        };
                        if let Ok(mut c) = cache().lock() {
                            c.insert(path, entry);
                        }
                        VERSION.fetch_add(1, Ordering::Relaxed);
                    }
                })
                .ok()
                .map(|_| Mutex::new(tx))
        })
        .as_ref()
}

fn read(path: &Path) -> Result<Peaks, String> {
    let decoder = opendj_engine::decode::Decoder::open(path)?;
    let mut peaks = Vec::new();
    let mut loudest = 0.0f32;
    let mut n = 0usize;
    let mut per = 0usize;
    decoder.stream(|rate, stereo| {
        if per == 0 {
            per = ((rate as f64 / RATE) as usize).max(1);
        }
        for f in stereo.as_chunks::<2>().0 {
            loudest = loudest.max(f[0].abs()).max(f[1].abs());
            n += 1;
            if n == per {
                peaks.push((loudest.min(1.0) * 255.0) as u8);
                loudest = 0.0;
                n = 0;
            }
        }
        true
    })?;
    if n > 0 {
        peaks.push((loudest.min(1.0) * 255.0) as u8);
    }
    Ok(Peaks { peaks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudest_peak_in_a_stretch() {
        let p = Peaks {
            peaks: vec![0, 51, 255, 0],
        };
        assert_eq!(p.max(0.0, 0.015), 0.2);
        assert_eq!(p.max(0.0, 0.03), 1.0);
        assert_eq!(p.max(1.0, 2.0), 0.0);
    }
}
