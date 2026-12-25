//! What a helper does once its plugin is loaded, shared by the helper
//! process (`opendj-plugin-host`) and helpers that run inside openDJ on a
//! thread of their own (see [`crate::client::IN_PROCESS`]): describing the
//! plugin, running its blocks, keeping its parameters in step and serving
//! openDJ's state requests.

use std::io::Read;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::client::Transport;
use crate::effects::{Effect, Info, MainThread};
use crate::shm::{self, Midi, Shm, CHANNELS, MAX_EVENTS, MAX_PARAMS};

/// Tabs and newlines would break the line format.
pub fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

/// Describes the plugin to openDJ (`name`, `latency`, `param`, `all` and
/// `page` lines; then the caller says `ready`), and starts the shared
/// parameters at its current values, so openDJ changes only what the DJ
/// touches.
pub fn describe(info: &Info, h: &shm::Header, say: &dyn Fn(&str)) {
    say(&format!("name\t{}", clean(&info.name)));
    say(&format!("latency\t{}", info.latency));
    h.latency.store(info.latency, Ordering::Release);
    for (i, p) in info.params.iter().enumerate() {
        shm::store_f32(&h.params[i], p.value as f32);
        say(&format!(
            "param\t{}\t{}\t{}\t{}\t{}\t{}",
            p.min,
            p.max,
            p.default,
            p.value,
            p.id,
            clean(&p.name)
        ));
    }
    for (id, name) in &info.all {
        say(&format!("all\t{id}\t{}", clean(name)));
    }
    for name in &info.pages {
        say(&format!("page\t{}", clean(name)));
    }
}

/// Passes on the plug-in's latency if it changed (see
/// [`MainThread::latency`]); openDJ reads it with
/// [`crate::client::Helper::latency`].
pub fn serve_latency(m: &mut dyn MainThread, h: &shm::Header) {
    if let Some(latency) = m.latency() {
        h.latency.store(latency, Ordering::Release);
    }
}

/// Does what openDJ asked about the plugin's state, if anything: saves it
/// to the state file (through a temporary file, so a reader never sees half
/// of it) or loads it from there. True when it loaded one.
pub fn serve_state(
    m: &mut dyn MainThread,
    h: &shm::Header,
    path: Option<&std::path::Path>,
    say: &dyn Fn(&str),
) -> bool {
    let asked = h.state_asked.load(Ordering::Acquire);
    if asked == h.state_done.load(Ordering::Relaxed) {
        return false;
    }
    let cmd = h.state_cmd.load(Ordering::Relaxed);
    let result = match (cmd, path) {
        (shm::STATE_SAVE, Some(path)) => m.save_state().and_then(|data| {
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, data)
                .and_then(|_| std::fs::rename(&tmp, path))
                .map_err(|e| e.to_string())
        }),
        (shm::STATE_LOAD, Some(path)) => std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|data| m.load_state(&data)),
        (shm::STATE_PRESET, Some(path)) => std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|reference| m.load_preset(&reference)),
        _ => Err("no state file".into()),
    };
    if let Err(e) = &result {
        say(&format!("note\tsound: {}", clean(e)));
    }
    h.state_ok.store(result.is_ok() as u32, Ordering::Relaxed);
    h.state_done.store(asked, Ordering::Release);
    (cmd == shm::STATE_LOAD || cmd == shm::STATE_PRESET) && result.is_ok()
}

/// How often the plugin's parameter values are read back for openDJ.
const READ_PARAMS: Duration = Duration::from_millis(50);

/// Keeps the plugin's parameters and openDJ's knobs in step, on the main
/// thread: tells the plugin's main side what openDJ set, and hands back
/// what the plugin has now (see `shm::Header::values`).
pub struct ParamSync {
    /// The shared values openDJ last set.
    set: Vec<f32>,
    now: Vec<f64>,
    next: std::time::Instant,
}

impl ParamSync {
    pub fn new(set: Vec<f32>) -> Self {
        Self {
            now: vec![0.0; set.len()],
            set,
            next: std::time::Instant::now(),
        }
    }

    /// Reads back the values of the parameters openDJ follows (see
    /// `shm::Header::watch_ids`).
    fn watch(&mut self, m: &mut dyn MainThread, h: &shm::Header) {
        let n = (h.watch_len.load(Ordering::Acquire) as usize).min(shm::MAX_WATCH);
        if n == 0 {
            return;
        }
        let ids: Vec<u32> = h.watch_ids[..n]
            .iter()
            .map(|a| a.load(Ordering::Relaxed))
            .collect();
        let mut out = vec![-1.0; n];
        if m.values_of(&ids, &mut out) {
            for (a, v) in h.watch_values.iter().zip(&out) {
                shm::store_f32(a, *v as f32);
            }
            h.watch_seq.fetch_add(1, Ordering::Release);
        }
    }

    /// A sound was loaded: it set the plugin's values, so knob moves not
    /// passed on yet are dropped rather than undoing it.
    pub fn loaded(&mut self, h: &shm::Header) {
        for (i, set) in self.set.iter_mut().enumerate() {
            *set = shm::load_f32(&h.params[i]);
        }
        self.next = std::time::Instant::now();
    }

    pub fn step(&mut self, m: &mut dyn MainThread, h: &shm::Header) {
        if std::time::Instant::now() < self.next {
            return;
        }
        self.next = std::time::Instant::now() + READ_PARAMS;
        self.watch(m, h);
        if self.set.is_empty() {
            return;
        }
        for (i, set) in self.set.iter_mut().enumerate() {
            let v = shm::load_f32(&h.params[i]);
            if v != *set {
                *set = v;
                m.param_set(i, v as f64);
            }
        }
        if m.param_values(&mut self.now) {
            for (i, v) in self.now.iter().enumerate() {
                shm::store_f32(&h.values[i], *v as f32);
            }
            h.values_seq.fetch_add(1, Ordering::Release);
        }
    }
}

/// The main thread of an effect that needs none (the test effects). Its
/// state is whatever was last loaded, so saving and loading can be tested;
/// a 4-byte state is also its first parameter's value (an `f32`), so a
/// sound changing the plugin's knobs can be tested too.
pub struct NoMain {
    pub state: Vec<u8>,
    pub value: Option<f64>,
}

impl MainThread for NoMain {
    fn idle(&mut self) {}

    fn save_state(&mut self) -> Result<Vec<u8>, String> {
        Ok(self.state.clone())
    }

    fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        self.state = data.to_vec();
        if let (Some(v), Ok(bytes)) = (&mut self.value, <[u8; 4]>::try_from(data)) {
            *v = f32::from_le_bytes(bytes) as f64;
        }
        Ok(())
    }

    fn param_values(&mut self, out: &mut [f64]) -> bool {
        match (self.value, out.first_mut()) {
            (Some(v), Some(o)) => {
                *o = v;
                true
            }
            _ => false,
        }
    }

    fn param_set(&mut self, index: usize, value: f64) {
        if let (0, Some(v)) = (index, &mut self.value) {
            *v = value;
        }
    }
}

/// Runs a block each time a byte comes from `wake`, until it closes.
pub fn run_audio(shm: &Shm, mut fx: Box<dyn Effect>, wake_from: &mut dyn Read) {
    let h = shm.header();
    let max = shm.max_frames();
    // All buffers up front: nothing allocates per block.
    let mut input = vec![vec![0.0f32; max]; CHANNELS];
    let mut output = vec![vec![0.0f32; max]; CHANNELS];
    let mut params = [0.0f32; MAX_PARAMS];
    let mut events = Vec::with_capacity(MAX_EVENTS);
    let mut wake = [0u8; 64];
    let mut promoted = false;
    loop {
        match wake_from.read(&mut wake) {
            Ok(0) | Err(_) => return, // openDJ closed the pipe or quit
            Ok(_) => {}
        }
        let seq = h.seq_in.load(Ordering::Acquire);
        if seq == h.seq_out.load(Ordering::Relaxed) {
            continue;
        }
        let start = Instant::now();
        let frames = (h.frames.load(Ordering::Relaxed) as usize).min(max);
        if !promoted && frames > 0 {
            // Now that the block length is known: the audio thread runs at
            // real-time priority, as openDJ's own does, so a busy computer
            // (or the plugin's own window drawing) doesn't make it late.
            promoted = true;
            let rate = h.sample_rate.load(Ordering::Relaxed).max(1);
            realtime::promote(Duration::from_secs_f64(frames as f64 / rate as f64));
        }
        for (ch, buf) in input.iter_mut().enumerate() {
            shm.read(false, ch, &mut buf[..frames]);
        }
        for (p, a) in params.iter_mut().zip(&h.params) {
            *p = shm::load_f32(a);
        }
        events.clear();
        let n = (h.events_len.load(Ordering::Relaxed) as usize).min(MAX_EVENTS);
        events.extend(
            h.events[..n]
                .iter()
                .map(|e| Midi::unpack(e.load(Ordering::Relaxed)))
                .filter(|e| (e.frame as usize) < frames.max(1)),
        );
        let transport = Transport {
            bpm: shm::load_f64(&h.bpm),
            beat: shm::load_f64(&h.beat),
            playing: h.playing.load(Ordering::Relaxed) != 0,
        }
        .for_plugins();
        {
            let [l, r] = &mut output[..] else {
                unreachable!()
            };
            fx.process(
                [&input[0][..frames], &input[1][..frames]],
                [&mut l[..frames], &mut r[..frames]],
                &params,
                &transport,
                &events,
            );
        }
        for (ch, buf) in output.iter().enumerate() {
            shm.write(true, ch, &buf[..frames]);
        }
        let sent = fx.midi_out();
        let n = sent.len().min(MAX_EVENTS);
        for (slot, m) in h.out_events.iter().zip(&sent[..n]) {
            slot.store(m.pack(), Ordering::Relaxed);
        }
        h.out_events_len.store(n as u32, Ordering::Relaxed);
        let shown = fx.readout();
        let n = shown.len().min(shm::MAX_READOUT);
        for (slot, v) in h.readout.iter().zip(&shown[..n]) {
            shm::store_f32(slot, *v);
        }
        h.readout_len.store(n as u32, Ordering::Relaxed);
        h.process_ns
            .store(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        h.seq_out.store(seq, Ordering::Release);
    }
}

/// Real-time priority for the helper's audio thread.
pub mod realtime {
    use std::time::Duration;

    /// Asks for the calling thread to run every `period`, for up to half of
    /// it, ahead of ordinary threads. Without permission it stays as it is.
    #[cfg(target_vendor = "apple")]
    #[allow(deprecated)] // libc's Mach items point at the mach2 crate
    pub fn promote(period: Duration) {
        // SAFETY: plain Mach calls about the calling thread.
        unsafe {
            let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
            if libc::mach_timebase_info(&mut tb) != 0 || tb.numer == 0 {
                return;
            }
            let ticks = |d: Duration| {
                (d.as_nanos() as f64 * tb.denom as f64 / tb.numer as f64).min(u32::MAX as f64)
                    as u32
            };
            let period = period.clamp(Duration::from_micros(500), Duration::from_millis(100));
            let mut policy = libc::thread_time_constraint_policy {
                period: ticks(period),
                computation: ticks(period / 2),
                constraint: ticks(period),
                preemptible: 1,
            };
            let r = libc::thread_policy_set(
                libc::mach_thread_self(),
                libc::THREAD_TIME_CONSTRAINT_POLICY as _,
                &mut policy as *mut _ as libc::thread_policy_t,
                libc::THREAD_TIME_CONSTRAINT_POLICY_COUNT,
            );
            if r != 0 {
                eprintln!("plugin audio thread: no real-time priority ({r})");
            }
        }
    }

    /// Linux: real-time scheduling where the system allows it (a user in
    /// the audio group with rtprio set); otherwise as it is.
    #[cfg(all(unix, not(target_vendor = "apple")))]
    pub fn promote(_period: Duration) {
        // SAFETY: plain calls about the calling thread.
        unsafe {
            let param = libc::sched_param { sched_priority: 10 };
            let _ = libc::pthread_setschedparam(libc::pthread_self(), libc::SCHED_FIFO, &param);
        }
    }

    /// Windows: not yet (MMCSS "Pro Audio" is the way there).
    #[cfg(windows)]
    pub fn promote(_period: Duration) {}
}

/// A helper to run inside openDJ (see [`crate::client::IN_PROCESS`]).
pub struct InProcess {
    pub plugin: crate::effects::Plugin,
    pub shm: std::sync::Arc<Shm>,
    /// Where the plugin's state is saved to and loaded from; if it exists
    /// at start, the plugin starts from it.
    pub state: std::path::PathBuf,
    pub picks: Vec<(usize, u32)>,
    pub title: Option<String>,
    /// A byte per block, from the connection.
    pub wake: std::io::PipeReader,
    /// The lines the helper process would print.
    pub lines: std::sync::mpsc::Sender<String>,
    /// Set when this ends.
    pub done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set by openDJ to end it.
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Sets `done` when dropped, however the helper's main thread ends.
struct Done(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for Done {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// The helper's main thread, inside openDJ: loads the plugin, describes
/// it, starts its audio thread, then serves the plugin's main-thread work
/// and openDJ's requests until the connection closes or openDJ stops it.
/// Plugin windows open through [`crate::views`].
pub fn run_in_process(job: InProcess) {
    let _done = Done(job.done.clone());
    let lines = job.lines.clone();
    let say = move |line: &str| {
        let _ = lines.send(line.to_string());
    };
    let h = job.shm.header();
    let sample_rate = h.sample_rate.load(Ordering::Relaxed);
    let loaded =
        match crate::effects::load(&job.plugin, sample_rate, job.shm.max_frames(), &job.picks) {
            Ok(l) => l,
            Err(e) => {
                say(&format!("error {}", clean(&e)));
                return;
            }
        };
    let info = loaded.info;
    describe(&info, h, &say);
    let mut main = loaded.main;
    let mut no_main = NoMain {
        state: Vec::new(),
        value: info.params.first().map(|p| p.value),
    };
    let mut params = ParamSync::new(info.params.iter().map(|p| p.value as f32).collect());
    if let Ok(data) = std::fs::read(&job.state) {
        let m: &mut dyn MainThread = match main.as_mut() {
            Some(m) => m.as_mut(),
            None => &mut no_main,
        };
        if let Err(e) = m.load_state(&data) {
            say(&format!("note\tthe saved sound didn't load: {}", clean(&e)));
        }
    }
    let effect = loaded.effect;
    let audio_shm = job.shm.clone();
    let mut wake = job.wake;
    let audio = match std::thread::Builder::new()
        .name("plugin-audio".into())
        .spawn(move || run_audio(&audio_shm, effect, &mut wake))
    {
        Ok(a) => a,
        Err(e) => {
            say(&format!("error audio thread: {e}"));
            return;
        }
    };
    say("ready");
    let title = job.title.unwrap_or_else(|| info.name.clone());
    let mut view: Option<std::sync::Arc<crate::views::Request>> = None;
    while !audio.is_finished() && !job.stop.load(Ordering::Acquire) {
        let m: &mut dyn MainThread = match main.as_mut() {
            Some(m) => m.as_mut(),
            None => &mut no_main,
        };
        m.idle();
        serve_latency(m, h);
        if serve_state(m, h, Some(&job.state), &say) {
            params.loaded(h);
        }
        params.step(m, h);
        crate::views::follow(&mut view, m, h, &title);
        let wait = m
            .next_idle()
            .map_or(IDLE, |d| d.min(IDLE))
            .max(Duration::from_millis(1));
        std::thread::sleep(wait);
    }
    if let Some(v) = view {
        v.close();
    }
}

/// How often an in-process helper serves the plugin's main thread, at the
/// longest.
const IDLE: Duration = Duration::from_millis(10);
