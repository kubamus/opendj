//! Background analysis: tempo, beat grid, key and phrases for tracks in
//! triage, and for tracks the DJ asks to analyse, on a thread of its own and
//! one track at a time, so preparing tracks doesn't wait for each to be
//! loaded on a deck. Results are cached as a deck load would cache them,
//! and handed back to the browser to save. Tracks the DJ asks to analyse
//! that have no cover also get the first one found online, on a thread of
//! its own so the next track's analysis doesn't wait for it, and the
//! closest lyrics on LRCLIB when they have none (see
//! [`crate::lrclib::fetch_closest`]), on a third thread. With Show
//! vocals on, each track also gets its vocal pass (see
//! [`opendj_engine::vocals`]), so the decks have it at once.
//!
//! The threads run at low priority, so the UI and the audio come first.
//! While nothing plays, a few tracks are analysed side by side (see
//! [`workers`]); as soon as a deck plays, the extra workers stop taking
//! tracks and the first one takes one core and rests between tracks (see
//! [`opendj_engine::background`]). The DJ can pause it between tracks and
//! move a waiting track to the front, from the Background panel.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use opendj_engine::background::{self, Task};
use opendj_engine::loader::analyse_file;
use opendj_engine::{cover, tags, vocals, Source, Track};

use crate::{coverart, lrclib};

/// What `running` holds while nothing is being analysed.
const IDLE: usize = usize::MAX;

struct Request {
    track: Arc<Track>,
    /// Analyse again even when the cache has the track.
    fresh: bool,
    /// Look for a cover online if the track has none, and lyrics if it
    /// has none: the tracks the DJ asked to analyse.
    cover: bool,
    /// How much audio there is to listen to, in seconds (see [`audio_ahead`]).
    audio: f64,
    /// The queue's generation when sent; a cancel moves it on, and the
    /// thread skips requests from before.
    generation: u64,
}

/// The tracks waiting, shared with the analysis thread.
#[derive(Default)]
struct Waiting {
    requests: Mutex<VecDeque<Request>>,
    added: Condvar,
}

impl Waiting {
    fn push(&self, r: Request) {
        self.requests.lock().unwrap().push_back(r);
        self.added.notify_one();
    }

    /// Hands a request back to the front of the queue, for another worker.
    fn put_back(&self, r: Request) {
        self.requests.lock().unwrap().push_front(r);
        self.added.notify_one();
    }

    /// The next request, waiting for one.
    fn next(&self) -> Request {
        let mut q = self.requests.lock().unwrap();
        loop {
            if let Some(r) = q.pop_front() {
                return r;
            }
            q = self.added.wait(q).unwrap();
        }
    }
}

pub struct AnalysisQueue {
    waiting: Arc<Waiting>,
    done: Receiver<Track>,
    /// See [`Self::take_unmeasured`].
    unmeasured: Receiver<usize>,
    /// Covers found online: the track's id and the image file's bytes.
    covers: Receiver<(usize, Vec<u8>)>,
    /// Tracks whose lyrics were found online and saved, by id.
    lyrics: Receiver<usize>,
    /// Ids sent and not yet back, so a track isn't queued twice, each with
    /// how much audio there is to listen to (see [`audio_ahead`]).
    queued: HashMap<usize, f64>,
    /// The id of the track each worker is analysing now, or [`IDLE`].
    running: Arc<[AtomicUsize]>,
    /// Moves on each time a worker starts or finishes a track.
    changes: Arc<AtomicUsize>,
    generation: Arc<AtomicU64>,
    /// How long the last tracks done from their cached analysis took on
    /// average, in milliseconds (0 until one is done), for the time left.
    took: Arc<AtomicU64>,
    /// How long the last tracks that were listened to took for each minute
    /// of their audio, in milliseconds (0 until one is done).
    pace: Arc<AtomicU64>,
    /// Tracks queued, and those back, since the queue was last empty: the
    /// footer's "Analyzing 3 of 12".
    total: usize,
    finished: usize,
}

impl AnalysisQueue {
    pub fn start() -> Self {
        let waiting = Arc::new(Waiting::default());
        let rx = waiting.clone();
        let (tx, done) = channel();
        let running: Arc<[AtomicUsize]> = (0..workers()).map(|_| AtomicUsize::new(IDLE)).collect();
        let changes = Arc::new(AtomicUsize::new(0));
        let generation = Arc::new(AtomicU64::new(0));
        let took = Arc::new(AtomicU64::new(0));
        let pace = Arc::new(AtomicU64::new(0));
        let (lookups, wanted) = channel::<(usize, coverart::Wanted)>();
        let (found, covers) = channel();
        std::thread::Builder::new()
            .name("cover-lookup".into())
            .spawn(move || {
                background::lower_priority();
                for (id, w) in wanted {
                    let Some(path) = &w.path else { continue };
                    // A picture that can't be shown is still the DJ's.
                    if cover::has_cover(path, &w.album) || tags::hides_picture(path).unwrap_or(true)
                    {
                        continue;
                    }
                    if let Some(data) = coverart::first_online(&w, coverart::AUTO_MIN) {
                        if found.send((id, data)).is_err() {
                            break;
                        }
                    }
                }
            })
            .expect("spawn cover lookup thread");
        let (lyric_lookups, lyrics_wanted) =
            channel::<(usize, std::path::PathBuf, lrclib::Query)>();
        let (lyrics_saved, lyrics) = channel();
        std::thread::Builder::new()
            .name("lyrics-lookup".into())
            .spawn(move || {
                background::lower_priority();
                let mut last: Option<Instant> = None;
                for (id, path, q) in lyrics_wanted {
                    // Asked when the queue reached the track, and again now:
                    // the DJ may have turned it off since.
                    if !lrclib::on_analyze() {
                        continue;
                    }
                    // One track at a time, a little apart, well inside
                    // LRCLIB's limits.
                    if let Some(at) = last {
                        std::thread::sleep(LYRICS_APART.saturating_sub(at.elapsed()));
                    }
                    let result = lrclib::fetch_closest(&path, &q);
                    if result != lrclib::Fetched::Skipped {
                        last = Some(Instant::now());
                    }
                    if result == lrclib::Fetched::Saved && lyrics_saved.send(id).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn lyrics lookup thread");
        let (no_energy, unmeasured) = channel();
        for slot in 0..running.len() {
            let worker = Worker {
                slot,
                waiting: rx.clone(),
                running: running.clone(),
                changes: changes.clone(),
                generation: generation.clone(),
                took: took.clone(),
                pace: pace.clone(),
                done: tx.clone(),
                unmeasured: no_energy.clone(),
                covers: lookups.clone(),
                lyrics: lyric_lookups.clone(),
            };
            std::thread::Builder::new()
                .name(format!("background-analysis-{}", slot + 1))
                .spawn(move || worker.run())
                .expect("spawn background analysis thread");
        }
        Self {
            waiting,
            done,
            unmeasured,
            covers,
            lyrics,
            queued: HashMap::new(),
            running,
            changes,
            generation,
            took,
            pace,
            total: 0,
            finished: 0,
        }
    }

    /// Whether a track still needs its tempo or key found.
    pub fn needs(t: &Track) -> bool {
        !t.info.missing && (t.bpm <= 0.0 || t.key.is_empty() || t.grid.is_empty())
    }

    /// Queues every track of a list, folder or stage (Analyze All): one
    /// analysed before keeps its cached analysis, so it is done in a moment
    /// rather than decoded and analysed again, while the others are
    /// analysed. All get a cover and lyrics looked up if they have none.
    /// Long recordings (see [`LONG`]) wait until the others are done, so
    /// an hour-long file among the tracks doesn't hold them up. Returns how
    /// many were queued.
    pub fn add_all<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Arc<Track>>) -> usize {
        long_last(tracks.into_iter().filter(|t| !t.info.missing))
            .into_iter()
            .filter(|t| self.send(t, false, true))
            .count()
    }

    /// Queues tracks that need analysing and aren't queued yet.
    pub fn add<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Arc<Track>>) {
        for t in tracks {
            if Self::needs(t) {
                self.send(t, false, false);
            }
        }
    }

    /// Queues tracks the DJ asked to analyse, to be analysed afresh even
    /// when they were before, and given a cover if they have none. Returns
    /// how many were queued.
    pub fn add_fresh<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Arc<Track>>) -> usize {
        tracks
            .into_iter()
            .filter(|t| !t.info.missing && self.send(t, true, true))
            .count()
    }

    /// Queues tracks for a quiet pass from their cached analysis (no
    /// cover or lyrics lookup), such as finding their keys again with
    /// another detector. Returns how many were queued.
    pub fn add_quietly<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Arc<Track>>) -> usize {
        tracks
            .into_iter()
            .filter(|t| !t.info.missing && self.send(t, false, false))
            .count()
    }

    /// Queues a track whose grid is to be fitted again (from the cached
    /// beats when it can be) in a new grid mode.
    pub fn add_refit(&mut self, t: &Arc<Track>) {
        if !t.info.missing {
            self.send(t, false, false);
        }
    }

    fn send(&mut self, t: &Arc<Track>, fresh: bool, cover: bool) -> bool {
        if self.queued.contains_key(&t.id) {
            return false;
        }
        let audio = audio_ahead(t, fresh);
        self.queued.insert(t.id, audio);
        self.waiting.push(Request {
            track: t.clone(),
            fresh,
            cover,
            audio,
            generation: self.generation.load(Ordering::Relaxed),
        });
        self.total += 1;
        true
    }

    /// Drops the tracks still waiting; the one being analysed finishes.
    pub fn cancel(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.waiting.requests.lock().unwrap().clear();
        self.queued.clear();
        self.total = 0;
        self.finished = 0;
    }

    /// Tracks analysed since the last call.
    pub fn take(&mut self) -> Vec<Track> {
        let done: Vec<Track> = self.done.try_iter().collect();
        for t in &done {
            if self.queued.remove(&t.id).is_some() {
                self.finished += 1;
            }
        }
        if self.queued.is_empty() {
            self.total = 0;
            self.finished = 0;
        }
        done
    }

    /// Tracks (by id) analysed since the last call that have no energy to
    /// measure (silence): asking again at the next start would find the
    /// same.
    pub fn take_unmeasured(&mut self) -> Vec<usize> {
        self.unmeasured.try_iter().collect()
    }

    /// Covers found online since the last call, by track id.
    pub fn take_covers(&mut self) -> Vec<(usize, Vec<u8>)> {
        self.covers.try_iter().collect()
    }

    /// Tracks given lyrics found online since the last call, by id.
    pub fn take_lyrics(&mut self) -> Vec<usize> {
        self.lyrics.try_iter().collect()
    }

    /// Whether a track is waiting (1) or being analysed (2); 0 if neither.
    pub fn state(&self, id: usize) -> i32 {
        if !self.queued.contains_key(&id) {
            0
        } else if self.running.iter().any(|r| r.load(Ordering::Relaxed) == id) {
            2
        } else {
            1
        }
    }

    /// Changes whenever a track is queued, finishes or starts.
    pub fn signature(&self) -> (usize, usize, usize) {
        (
            self.queued.len(),
            self.finished,
            self.changes.load(Ordering::Relaxed),
        )
    }

    /// How many tracks are queued, the one being analysed included.
    pub fn len(&self) -> usize {
        self.queued.len()
    }

    /// The track being analysed now, if one is (the first worker's, when
    /// several are busy).
    pub fn current(&self) -> Option<usize> {
        self.running
            .iter()
            .map(|r| r.load(Ordering::Relaxed))
            .find(|&id| id != IDLE && self.queued.contains_key(&id))
    }

    /// The first `n` tracks waiting, in the order they will be analysed.
    pub fn next_up(&self, n: usize) -> Vec<Arc<Track>> {
        let generation = self.generation.load(Ordering::Relaxed);
        self.waiting
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.generation == generation)
            .take(n)
            .map(|r| r.track.clone())
            .collect()
    }

    /// Moves a waiting track to the front of the queue.
    pub fn do_next(&self, id: usize) {
        let mut q = self.waiting.requests.lock().unwrap();
        if let Some(at) = q.iter().position(|r| r.track.id == id) {
            if let Some(r) = q.remove(at) {
                q.push_front(r);
            }
        }
    }

    /// About how long the tracks left will take, once one has been timed:
    /// those still to be listened to by how much audio they hold, the
    /// others (done in a moment from their cached analysis) by their number.
    /// A rough guide: the averages are each worker's own time, shared out
    /// over the workers running now, so it is off for a few tracks after
    /// the decks start or stop, and the rests while a deck plays aren't
    /// counted.
    pub fn time_left(&self) -> Option<Duration> {
        let side_by_side = if background::slow_down() {
            1
        } else {
            self.running.len()
        };
        time_left_ms(
            self.queued.values().copied(),
            self.took.load(Ordering::Relaxed),
            self.pace.load(Ordering::Relaxed),
            side_by_side,
        )
        .map(Duration::from_millis)
    }

    /// The track being analysed, counting from 1, and how many there are
    /// in all; None when the queue is empty.
    pub fn progress(&self) -> Option<(usize, usize)> {
        (!self.queued.is_empty()).then(|| ((self.finished + 1).min(self.total), self.total))
    }
}

/// A recording longer than this many seconds (20 minutes) is more a set
/// than a track: Analyze All leaves it for last (and those over
/// [`TOO_LONG`] out).
const LONG: f64 = 20.0 * 60.0;

/// A recording longer than this many seconds (30 minutes) is left out of
/// Analyze All, as the Mixed Sets folder is: hours of many tempos and
/// keys, or speech, that would hold the queue for a long time. Analyze
/// Track still analyses one.
const TOO_LONG: f64 = 30.0 * 60.0;

/// Whether Analyze All takes `t`: not a recording over [`TOO_LONG`].
pub fn in_analyze_all(t: &Track) -> bool {
    t.duration <= TOO_LONG
}

/// `tracks` in their order, with the [`LONG`] ones after the others.
fn long_last<'a>(tracks: impl Iterator<Item = &'a Arc<Track>>) -> Vec<&'a Arc<Track>> {
    let (long, mut ordered): (Vec<_>, Vec<_>) = tracks.partition(|t| t.duration > LONG);
    ordered.extend(long);
    ordered
}

/// The length taken for a track that doesn't know its own yet, in seconds.
const USUAL_LENGTH: f64 = 5.0 * 60.0;

/// How many seconds of audio analysing `t` means listening to: its length
/// when it is analysed afresh or still lacks a tempo, key or grid, and 0
/// when its cached analysis should do.
fn audio_ahead(t: &Track, fresh: bool) -> f64 {
    if !fresh && !AnalysisQueue::needs(t) {
        0.0
    } else if t.duration > 0.0 {
        t.duration
    } else {
        USUAL_LENGTH
    }
}

/// Which average a finished track goes into.
#[derive(Debug, PartialEq)]
enum Timed {
    /// Milliseconds per track, for those done from their cached analysis.
    Took,
    /// Milliseconds per minute of audio, for those listened to.
    Pace,
}

/// A track is taken to have come from its cached analysis when it was
/// done faster than this many times its own length: decoding alone is
/// slower, and such a track (one that has no tempo to find, say) would
/// otherwise pull the pace towards nothing.
const FASTEST_LISTEN: f64 = 500.0;

/// What a track with `audio` seconds to listen to (see [`audio_ahead`])
/// that took `worked` adds to the averages, at least 1 so 0 still means
/// not timed. Short files count as a minute long: their few fixed
/// milliseconds would otherwise read as a very slow pace.
fn timed(audio: f64, worked: Duration) -> (Timed, u64) {
    let ms = worked.as_millis() as f64;
    if audio > 0.0 && ms * FASTEST_LISTEN >= audio * 1000.0 {
        let minutes = audio.max(60.0) / 60.0;
        (Timed::Pace, ((ms / minutes) as u64).max(1))
    } else {
        (Timed::Took, (ms as u64).max(1))
    }
}

/// The time left in milliseconds for tracks with these seconds of audio to
/// listen to (see [`audio_ahead`]), `side_by_side` at a time, when the last
/// tracks done from their cached analysis took `took` ms each and those
/// listened to took `pace` ms for each minute of audio (0 for either not
/// timed yet). None for no tracks, and until what is left has been timed:
/// the listening when any track needs it, which is nearly all of the time.
fn time_left_ms(
    audio: impl Iterator<Item = f64>,
    took: u64,
    pace: u64,
    side_by_side: usize,
) -> Option<u64> {
    let (mut quick, mut seconds, mut any) = (0u64, 0.0, false);
    for a in audio {
        any = true;
        if a > 0.0 {
            seconds += a;
        } else {
            quick += 1;
        }
    }
    let timed = if seconds > 0.0 { pace > 0 } else { took > 0 };
    (any && timed).then(|| {
        let listening = (seconds / 60.0 * pace as f64) as u64;
        (listening + quick * took) / side_by_side.max(1) as u64
    })
}

/// The longest the queue rests between two tracks while a deck plays.
const MOST_REST: Duration = Duration::from_secs(10);

/// While a deck plays, rests about as long as the last track took (up to
/// [`MOST_REST`]), so analysis takes at most half of one core's time and
/// the set always comes first. Stops resting when the decks stop or the
/// queue is cancelled.
fn rest(worked: Duration, generation: &AtomicU64, sent: u64) {
    let until = Instant::now() + worked.min(MOST_REST);
    while background::slow_down()
        && generation.load(Ordering::Relaxed) == sent
        && Instant::now() < until
    {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// How many tracks are analysed side by side while nothing plays: a
/// quarter of the cores, between 1 and 3. Each holds a decoded track (about
/// 100 MB for five minutes), and Beat This! runs one track at a time, so
/// more would mostly wait.
fn workers() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get() / 4)
        .clamp(1, 3)
}

/// One analysis thread. The first always runs (gently while a deck plays);
/// the others only take tracks while nothing plays.
struct Worker {
    slot: usize,
    waiting: Arc<Waiting>,
    running: Arc<[AtomicUsize]>,
    changes: Arc<AtomicUsize>,
    generation: Arc<AtomicU64>,
    took: Arc<AtomicU64>,
    pace: Arc<AtomicU64>,
    done: Sender<Track>,
    unmeasured: Sender<usize>,
    covers: Sender<(usize, coverart::Wanted)>,
    lyrics: Sender<(usize, std::path::PathBuf, lrclib::Query)>,
}

impl Worker {
    /// Whether this worker should leave tracks to the first one now.
    fn stand_aside(&self) -> bool {
        self.slot > 0 && background::slow_down()
    }

    fn run(self) {
        background::lower_priority();
        let current = &self.generation;
        loop {
            while self.stand_aside() {
                std::thread::sleep(Duration::from_millis(200));
            }
            let r = self.waiting.next();
            // A deck started while this one waited for a track: the first
            // worker takes it.
            if self.stand_aside() {
                self.waiting.put_back(r);
                continue;
            }
            // Paused: the track waits its turn here.
            background::wait_while_held(Task::Analyze, || {
                r.generation == current.load(Ordering::Relaxed)
            });
            if r.generation != current.load(Ordering::Relaxed) {
                continue;
            }
            self.running[self.slot].store(r.track.id, Ordering::Relaxed);
            self.changes.fetch_add(1, Ordering::Relaxed);
            let started = Instant::now();
            let result = analyse_file(&r.track, r.fresh);
            // Show vocals: the vocal pass too, kept for the decks.
            if let (Ok(_), Source::File(path)) = (&result, &r.track.source) {
                if crate::wave_look::show_vocals() {
                    let keep_going = || {
                        crate::wave_look::show_vocals()
                            && r.generation == current.load(Ordering::Relaxed)
                    };
                    if let Err(e) = vocals::analyse(path, None, keep_going) {
                        eprintln!("no vocals for {}: {e}", r.track.title);
                    }
                }
            }
            let worked = started.elapsed();
            let (average, ms) = timed(r.audio, worked);
            let average = if average == Timed::Pace {
                &self.pace
            } else {
                &self.took
            };
            let before = average.load(Ordering::Relaxed);
            average.store(
                if before == 0 {
                    ms
                } else {
                    (before * 3 + ms) / 4
                },
                Ordering::Relaxed,
            );
            rest(worked, current, r.generation);
            self.running[self.slot].store(IDLE, Ordering::Relaxed);
            self.changes.fetch_add(1, Ordering::Relaxed);
            let failed = result.is_err();
            let t = match result {
                Ok(t) => {
                    if r.cover {
                        if let Some(w) = wanted_cover(&t) {
                            let _ = self.covers.send((t.id, w));
                        }
                        if lrclib::on_analyze() {
                            if let Some((path, q)) = wanted_lyrics(&t) {
                                let _ = self.lyrics.send((t.id, path, q));
                            }
                        }
                    }
                    t
                }
                // Sent back as it was, so it leaves the queue.
                Err(e) => {
                    eprintln!("can't analyse {}: {e}", r.track.title);
                    (*r.track).clone()
                }
            };
            if !failed && no_energy(&t) {
                let _ = self.unmeasured.send(t.id);
            }
            if self.done.send(t).is_err() {
                break;
            }
        }
    }
}

/// Whether analysing the file `t` went through and yet gave no energy:
/// there is none to measure (silence), so the next time would end the
/// same. A file that couldn't be analysed isn't one: a drive that is away
/// comes back, and a file half copied gets whole.
fn no_energy(t: &Track) -> bool {
    opendj_engine::energy::enabled()
        && t.info.energy.is_none()
        && matches!(t.source, Source::File(_))
}

/// The least time between two lyrics look-ups (each is up to two requests).
const LYRICS_APART: Duration = Duration::from_secs(2);

/// The file and what to look its lyrics up by, if `t` is a file with a title.
fn wanted_lyrics(t: &Track) -> Option<(std::path::PathBuf, lrclib::Query)> {
    let Source::File(path) = &t.source else {
        return None;
    };
    if t.title.trim().is_empty() {
        return None;
    }
    Some((
        path.clone(),
        lrclib::Query {
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            duration: t.duration,
        },
    ))
}

/// What to look for a cover of `t` by, if it is a file with something to
/// search by.
fn wanted_cover(t: &Track) -> Option<coverart::Wanted> {
    let Source::File(path) = &t.source else {
        return None;
    };
    if t.artist.trim().is_empty() && t.album.trim().is_empty() && t.title.trim().is_empty() {
        return None;
    }
    Some(coverart::Wanted {
        path: Some(path.clone()),
        artist: t.artist.clone(),
        album: t.album.clone(),
        title: t.title.clone(),
        discogs_token: crate::settings::discogs_token(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: usize, minutes: f64, analysed: bool) -> Arc<Track> {
        let mut t = Arc::unwrap_or_clone(opendj_engine::sample_library().remove(0));
        t.id = id;
        t.duration = minutes * 60.0;
        if analysed {
            t.grid = opendj_engine::BeatGrid::new(vec![opendj_engine::GridMarker {
                seconds: 0.0,
                bpm: t.bpm,
            }]);
        }
        assert_eq!(AnalysisQueue::needs(&t), !analysed);
        Arc::new(t)
    }

    #[test]
    fn analyze_all_leaves_long_recordings_for_last() {
        let tracks = [
            track(1, 4.0, false),
            track(2, 95.0, false),
            track(3, 6.0, true),
            track(4, 21.0, false),
            track(5, 20.0, false),
        ];
        let ids: Vec<usize> = long_last(tracks.iter()).iter().map(|t| t.id).collect();
        assert_eq!(ids, [1, 3, 5, 2, 4]);
    }

    #[test]
    fn analyze_all_leaves_out_recordings_over_half_an_hour() {
        assert!(in_analyze_all(&track(1, 6.0, false)));
        assert!(in_analyze_all(&track(1, 30.0, false)));
        assert!(!in_analyze_all(&track(1, 31.0, false)));
        // A length not read yet is no reason to leave a track out.
        assert!(in_analyze_all(&track(1, 0.0, false)));
    }

    #[test]
    fn only_tracks_to_listen_to_count_their_audio() {
        assert_eq!(audio_ahead(&track(1, 6.0, true), false), 0.0);
        assert_eq!(audio_ahead(&track(1, 6.0, true), true), 360.0);
        assert_eq!(audio_ahead(&track(1, 6.0, false), false), 360.0);
        // A length not read yet counts as a usual track's.
        assert_eq!(audio_ahead(&track(1, 0.0, false), false), USUAL_LENGTH);
    }

    #[test]
    fn tracks_are_timed_by_the_minute_listened_to() {
        let ms = Duration::from_millis;
        // Five minutes listened to in ten seconds: two seconds a minute.
        assert_eq!(timed(300.0, ms(10_000)), (Timed::Pace, 2000));
        // A one-second sample's fixed 200 ms isn't a pace of 12 s a minute.
        assert_eq!(timed(1.0, ms(200)), (Timed::Pace, 200));
        // An hour with no tempo to find, back from its cache in 5 ms, and
        // a cached track, say nothing about the pace.
        assert_eq!(timed(3600.0, ms(5)), (Timed::Took, 5));
        assert_eq!(timed(0.0, ms(40)), (Timed::Took, 40));
        assert_eq!(timed(0.0, ms(0)), (Timed::Took, 1));
    }

    #[test]
    fn time_left_goes_by_the_audio_left() {
        // Nothing queued, or nothing timed yet.
        assert_eq!(time_left_ms([].into_iter(), 100, 2000, 2), None);
        assert_eq!(time_left_ms([300.0].into_iter(), 0, 0, 2), None);
        // Ten cached tracks at 100 ms each, two at a time.
        assert_eq!(time_left_ms([0.0; 10].into_iter(), 100, 0, 2), Some(500));
        // An hour-long set takes twelve times a five-minute track, where
        // counting tracks said the same for both.
        let pace = 2000;
        let track = time_left_ms([300.0].into_iter(), 100, pace, 1).unwrap();
        let set = time_left_ms([3600.0].into_iter(), 100, pace, 1).unwrap();
        assert_eq!((track, set), (10_000, 120_000));
        // Cached tracks done quickly say nothing about the ones to listen
        // to: no guess until one of those has been timed.
        assert_eq!(time_left_ms([0.0, 300.0].into_iter(), 100, 0, 1), None);
        assert_eq!(
            time_left_ms([0.0, 300.0].into_iter(), 100, pace, 1),
            Some(10_100)
        );
    }
}
