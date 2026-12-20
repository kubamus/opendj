//! Long recordings played from disk: only the stretch around the
//! playhead (and where the clip comes in) is decoded, so a two-hour
//! Arrangement doesn't hold its files in memory.
//!
//! A [`Stream`] is a file cut into chunks, a few of which sit decoded in a
//! fixed pool of buffers. The audio thread reads frames from whichever
//! chunks are there (silence for the rest) and says where it is playing; a
//! loader thread decodes the chunks around that place and the clip's entry
//! point, and lets go of the ones far away. Buffers hold atomics, and the
//! audio thread checks a buffer still holds its chunk after reading, so
//! the two threads never lock or wait on each other.

use opendj_engine::decode::Decoder;
use opendj_engine::engine::Frames;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

/// Frames per chunk (about 1.4 s at 48 kHz).
pub const CHUNK: usize = 1 << 16;
/// Chunks kept before and after the playhead.
const BEHIND: usize = 1;
const AHEAD: usize = 4;
/// Chunks kept where the clip comes in.
const ENTRY: usize = 2;
/// Buffers per stream: enough for the window and the entry point.
const POOL: usize = BEHIND + 1 + AHEAD + ENTRY;
/// Files shorter than this are decoded whole instead.
pub const STREAM_OVER_SECONDS: f64 = 60.0;
/// How often the loader looks at what the streams need.
const TICK: Duration = Duration::from_millis(5);

/// No chunk (in `owner`), or no buffer (in `table`).
const NONE: u32 = u32::MAX;

/// A file played from disk.
pub struct Stream {
    pub path: PathBuf,
    pub sample_rate: u32,
    /// Frames in the file.
    pub len: usize,
    /// The buffer holding each chunk, or NONE.
    table: Box<[AtomicU32]>,
    /// The chunk each buffer holds, or NONE.
    owner: [AtomicU32; POOL],
    /// Each buffer: interleaved left and right as f32 bits.
    pool: Box<[Box<[AtomicU32]>]>,
    /// The frame the audio thread last asked for.
    playhead: AtomicU64,
    /// The frame the clip comes in on.
    entry: AtomicU64,
    /// Reads that found their chunk not loaded.
    misses: AtomicU64,
}

impl Stream {
    /// Opens `path` for streaming, to come in at `entry` seconds. The
    /// loader starts decoding at once. Fails for a file whose headers
    /// don't give its length.
    pub fn open(path: &Path, entry: f64) -> Result<Arc<Stream>, String> {
        Stream::from_decoder(path, Decoder::open(path)?, entry)
    }

    /// As [`Stream::open`], with the file already opened.
    pub fn from_decoder(path: &Path, decoder: Decoder, entry: f64) -> Result<Arc<Stream>, String> {
        let Some((sample_rate, len)) = decoder.frames() else {
            return Err(format!("{}: length unknown", path.display()));
        };
        let len = len as usize;
        let chunks = len.div_ceil(CHUNK).max(1);
        let stream = Arc::new(Stream {
            path: path.to_path_buf(),
            sample_rate,
            len,
            table: (0..chunks).map(|_| AtomicU32::new(NONE)).collect(),
            owner: std::array::from_fn(|_| AtomicU32::new(NONE)),
            pool: (0..POOL)
                .map(|_| (0..2 * CHUNK).map(|_| AtomicU32::new(0)).collect())
                .collect(),
            playhead: AtomicU64::new(u64::MAX),
            entry: AtomicU64::new((entry.max(0.0) * sample_rate as f64) as u64),
            misses: AtomicU64::new(0),
        });
        loader().add(&stream, decoder);
        Ok(stream)
    }

    pub fn duration(&self) -> f64 {
        self.len as f64 / self.sample_rate.max(1) as f64
    }

    /// Tells the loader where playing goes on from (a frame of the file).
    /// Cheap; the audio thread calls it every block.
    pub fn play_from(&self, frame: f64) {
        self.playhead
            .store(frame.max(0.0) as u64, Ordering::Relaxed);
    }

    /// The clip stopped: the loader can let its playhead's chunks go.
    pub fn idle(&self) {
        self.playhead.store(u64::MAX, Ordering::Relaxed);
    }

    /// Reads that found their chunk not loaded yet.
    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }

    /// Whether the chunks to play from `frame` are loaded.
    pub fn ready_at(&self, frame: usize) -> bool {
        self.table
            .get(frame / CHUNK)
            .is_none_or(|b| b.load(Ordering::Acquire) != NONE)
    }

    /// Whether every chunk it wants (around the playhead and where the
    /// clip comes in) is loaded: an offline render waits for this so it
    /// never reads a hole.
    pub fn settled(&self) -> bool {
        self.wanted()
            .iter()
            .all(|&c| self.table[c].load(Ordering::Acquire) != NONE)
    }

    /// The chunks it wants loaded, nearest first.
    fn wanted(&self) -> Vec<usize> {
        let chunks = self.table.len();
        let mut want = Vec::with_capacity(POOL);
        let head = self.playhead.load(Ordering::Relaxed);
        if head != u64::MAX {
            let c = (head as usize / CHUNK).min(chunks - 1);
            want.push(c);
            for k in 1..=AHEAD {
                if c + k < chunks {
                    want.push(c + k);
                }
            }
            for k in 1..=BEHIND {
                if let Some(b) = c.checked_sub(k) {
                    want.push(b);
                }
            }
        }
        let e = (self.entry.load(Ordering::Relaxed) as usize / CHUNK).min(chunks - 1);
        for k in 0..ENTRY {
            if e + k < chunks && !want.contains(&(e + k)) {
                want.push(e + k);
            }
        }
        want.truncate(POOL);
        want
    }
}

impl Frames for Stream {
    #[inline]
    fn frame(&self, i: usize) -> [f32; 2] {
        let c = i / CHUNK;
        let Some(slot) = self.table.get(c) else {
            return [0.0; 2];
        };
        let b = slot.load(Ordering::Acquire);
        if b == NONE {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return [0.0; 2];
        }
        let buf = &self.pool[b as usize];
        let k = 2 * (i % CHUNK);
        let f = [
            f32::from_bits(buf[k].load(Ordering::Relaxed)),
            f32::from_bits(buf[k + 1].load(Ordering::Relaxed)),
        ];
        // The loader may have taken the buffer for another chunk while we
        // read: then it's silence, never another place's sound.
        if self.owner[b as usize].load(Ordering::Acquire) != c as u32 {
            return [0.0; 2];
        }
        f
    }
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Stream({}, {} frames)", self.path.display(), self.len)
    }
}

/// The loader thread's state for one stream.
struct Open {
    stream: Weak<Stream>,
    decoder: Decoder,
    /// The frame the decoder reads next.
    at: u64,
    stereo: Vec<f32>,
    /// Decoded frames past a chunk's end, for the next chunk.
    spill: Vec<f32>,
}

struct Loader {
    streams: Mutex<Vec<Open>>,
}

fn loader() -> &'static Loader {
    static LOADER: OnceLock<&'static Loader> = OnceLock::new();
    LOADER.get_or_init(|| {
        let l: &'static Loader = Box::leak(Box::new(Loader {
            streams: Mutex::new(Vec::new()),
        }));
        std::thread::Builder::new()
            .name("studio-stream".into())
            .spawn(move || loop {
                if !l.tick() {
                    std::thread::sleep(TICK);
                }
            })
            .expect("stream loader thread");
        l
    })
}

impl Loader {
    fn add(&self, stream: &Arc<Stream>, decoder: Decoder) {
        if let Ok(mut s) = self.streams.lock() {
            s.push(Open {
                stream: Arc::downgrade(stream),
                decoder,
                at: 0,
                stereo: Vec::new(),
                spill: Vec::new(),
            });
        }
    }

    /// Loads at most one chunk; returns whether it did, so it goes again
    /// at once while there is work.
    fn tick(&self) -> bool {
        let Ok(mut streams) = self.streams.lock() else {
            return false;
        };
        streams.retain(|o| o.stream.strong_count() > 0);
        // The chunk nearest a playhead first, across streams.
        let mut best: Option<(usize, usize, usize)> = None;
        for (i, o) in streams.iter().enumerate() {
            let Some(s) = o.stream.upgrade() else {
                continue;
            };
            for (rank, c) in s.wanted().into_iter().enumerate() {
                if s.table[c].load(Ordering::Acquire) == NONE {
                    if best.is_none_or(|(r, _, _)| rank < r) {
                        best = Some((rank, i, c));
                    }
                    break;
                }
            }
        }
        let Some((_, i, c)) = best else {
            return false;
        };
        let o = &mut streams[i];
        let Some(s) = o.stream.upgrade() else {
            return true;
        };
        if let Err(e) = o.load(&s, c) {
            // The file can't be read: it plays as silence from here on.
            eprintln!("{e}");
            streams.remove(i);
        }
        true
    }
}

impl Open {
    /// Decodes chunk `c` of `s` into a buffer it no longer needs.
    fn load(&mut self, s: &Stream, c: usize) -> Result<(), String> {
        let want = s.wanted();
        // A free buffer, else one holding a chunk it doesn't want.
        let b = (0..POOL)
            .find(|&b| s.owner[b].load(Ordering::Relaxed) == NONE)
            .or_else(|| {
                (0..POOL).find(|&b| {
                    let held = s.owner[b].load(Ordering::Relaxed) as usize;
                    !want.contains(&held)
                })
            })
            .ok_or_else(|| format!("{}: no buffer free", s.path.display()))?;
        let old = s.owner[b].load(Ordering::Relaxed);
        if old != NONE {
            s.table[old as usize].store(NONE, Ordering::Release);
        }
        s.owner[b].store(NONE, Ordering::Release);
        // Read on if the decoder is there already, else seek.
        let first = (c * CHUNK) as u64;
        if self.at != first {
            let skip = self.decoder.seek_frame(first)?;
            self.spill.clear();
            // Seeking lands on the packet holding the frame, `skip` before it.
            let mut to_skip = 2 * skip as usize;
            self.at = first;
            while to_skip > 0 {
                if self.decoder.next_stereo(&mut self.stereo)?.is_none() {
                    break;
                }
                let n = self.stereo.len().min(to_skip);
                to_skip -= n;
                self.spill.extend_from_slice(&self.stereo[n..]);
            }
        }
        let buf = &s.pool[b];
        let mut k = 0;
        let take = |data: &[f32], k: &mut usize| -> usize {
            let n = data.len().min(buf.len() - *k);
            for (dst, v) in buf[*k..*k + n].iter().zip(data) {
                dst.store(v.to_bits(), Ordering::Relaxed);
            }
            *k += n;
            n
        };
        let spill = std::mem::take(&mut self.spill);
        let used = take(&spill, &mut k);
        self.spill = spill[used..].to_vec();
        while k < buf.len() {
            if self.decoder.next_stereo(&mut self.stereo)?.is_none() {
                break;
            }
            let used = take(&self.stereo, &mut k);
            self.spill.extend_from_slice(&self.stereo[used..]);
        }
        // Past the file's end: silence.
        for dst in &buf[k..] {
            dst.store(0, Ordering::Relaxed);
        }
        self.at = first + CHUNK as u64;
        s.owner[b].store(c as u32, Ordering::Release);
        s.table[c].store(b as u32, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV of `seconds` where each frame's left value is its index
    /// scaled down, so a read can be checked against where it came from.
    fn ramp_wav(seconds: f64) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ramp.wav");
        let rate = 44_100u32;
        let n = (seconds * rate as f64) as usize;
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..n {
            let v = (i % 1_000_000) as f32 / 1_000_000.0;
            w.write_sample(v).unwrap();
            w.write_sample(-v).unwrap();
        }
        w.finalize().unwrap();
        (dir, path)
    }

    fn wait_for(s: &Stream, frame: usize) {
        for _ in 0..2_000 {
            if s.ready_at(frame) {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("chunk at {frame} never loaded");
    }

    #[test]
    fn reads_the_right_frames_around_the_playhead_and_after_a_jump() {
        let (_dir, path) = ramp_wav(20.0);
        let s = Stream::open(&path, 0.0).unwrap();
        assert_eq!(s.len, 20 * 44_100);
        wait_for(&s, 0);
        assert_eq!(s.frame(1234), [0.001234, -0.001234]);
        // Jump far in: silence until it's loaded, then the right frames.
        let far = 15 * 44_100 + 7;
        s.play_from(far as f64);
        wait_for(&s, far);
        let f = s.frame(far);
        assert!((f[0] - far as f32 / 1_000_000.0).abs() < 1e-6, "{f:?}");
        // And the chunk after it, read on without seeking.
        wait_for(&s, far + CHUNK);
        let g = s.frame(far + CHUNK);
        assert!((g[0] - (far + CHUNK) as f32 / 1_000_000.0).abs() < 1e-6);
        // Past the end is silence.
        assert_eq!(s.frame(s.len + 10), [0.0; 2]);
    }

    #[test]
    fn keeps_only_a_few_chunks_decoded() {
        let (_dir, path) = ramp_wav(30.0);
        let s = Stream::open(&path, 0.0).unwrap();
        // Walk through the file as playback would.
        for sec in 0..30 {
            let at = sec * 44_100;
            s.play_from(at as f64);
            wait_for(&s, at);
            let f = s.frame(at);
            assert!(
                (f[0] - (at % 1_000_000) as f32 / 1_000_000.0).abs() < 1e-6,
                "{sec}: {f:?}"
            );
        }
        let loaded = s
            .table
            .iter()
            .filter(|b| b.load(Ordering::Relaxed) != NONE)
            .count();
        assert!(loaded <= POOL, "{loaded}");
    }
}
