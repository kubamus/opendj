//! `--latency-check`: how late a recording really is.
//!
//! With a cable from an output of the sound card to one of its inputs,
//! plays a sweep out a few times and records it back the way a take is
//! recorded (the input stream fills a queue, the output callback reads
//! it), then prints the measured round trip beside the latency the driver
//! reports for each stream. Where the two agree, takes can be placed by
//! the reported figures alone; where they don't, the table shows by how
//! much.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use opendj_engine::latency::{lag, sweep, ReportedLatency};

use crate::audio::{config_at, find_input, find_output, name, no_audio, rate};
use crate::engine::MAX_CHANNELS;

/// Sweeps played.
const TAKES: usize = 5;
/// The sweep's length, in seconds.
const SWEEP: f64 = 0.25;
/// Quiet before the first sweep and after each, in seconds: the furthest
/// back a recording is looked for.
const GAP: f64 = 0.75;

/// What both callbacks share.
#[derive(Default)]
struct Seen {
    out: ReportedLatency,
    input: ReportedLatency,
    /// Frames waiting in the queue when the output callback came to read,
    /// summed, and how many times it came.
    waiting: AtomicU64,
    reads: AtomicU64,
    /// Frames the queue ran short by, and frames dropped as too old.
    short: AtomicU64,
    dropped: AtomicU64,
}

struct Options {
    out_channel: usize,
    in_channel: usize,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        out_channel: 0,
        in_channel: 0,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let slot = match a.as_str() {
            "--out-channel" => &mut o.out_channel,
            "--in-channel" => &mut o.in_channel,
            other => return Err(format!("unknown option {other}")),
        };
        *slot = it
            .next()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&v| (1..=MAX_CHANNELS).contains(&v))
            .ok_or_else(|| format!("{a} needs a channel number from 1"))?
            - 1;
    }
    Ok(o)
}

pub fn run(args: &[String]) -> i32 {
    match measure(args) {
        Ok(report) => {
            print!("{report}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            eprintln!(
                "usage: opendj-studio --latency-check [--out-channel N] [--in-channel N]\n\
                 Connect a cable from that output to that input first."
            );
            1
        }
    }
}

fn measure(args: &[String]) -> Result<String, String> {
    let options = options(args)?;
    if no_audio() {
        return Err("no audio (OPENDJ_NO_AUDIO is set)".into());
    }
    let settings = crate::settings::audio();
    let rate = rate(&settings);
    let out_device = find_output(&settings.output).ok_or("no audio output")?;
    let in_device =
        find_input(settings.input.as_deref().unwrap_or_default()).ok_or("no audio input")?;
    let (out_name, in_name) = (name(&out_device), name(&in_device));
    let out_config = config_at(
        out_device
            .default_output_config()
            .map_err(|e| e.to_string()),
        out_device
            .supported_output_configs()
            .map(|c| c.collect())
            .map_err(|e| e.to_string()),
        rate as u32,
        &out_name,
    )?;
    let in_config = config_at(
        in_device.default_input_config().map_err(|e| e.to_string()),
        in_device
            .supported_input_configs()
            .map(|c| c.collect())
            .map_err(|e| e.to_string()),
        rate as u32,
        &in_name,
    )?;
    if options.out_channel >= out_config.channels() as usize {
        return Err(format!("{out_name} has {} outputs", out_config.channels()));
    }
    if options.in_channel >= in_config.channels() as usize {
        return Err(format!("{in_name} has {} inputs", in_config.channels()));
    }

    let played: Arc<[f32]> = sweep((SWEEP * rate) as usize, rate).into();
    let gap = (GAP * rate) as usize;
    let period = played.len() + gap;
    let total = gap + TAKES * period;
    let seen = Arc::new(Seen::default());
    // The input's queue, as the studio's: a quarter second of room.
    let (queue_in, queue_out) = rtrb::RingBuffer::<f32>::new(rate as usize / 4);
    // What the output callback read, a frame per frame it played.
    let (heard_in, mut heard_out) = rtrb::RingBuffer::<f32>::new(total + rate as usize);

    let input = match in_config.sample_format() {
        SampleFormat::F32 => listen::<f32>(&in_device, &in_config, &options, queue_in, &seen),
        SampleFormat::I16 => listen::<i16>(&in_device, &in_config, &options, queue_in, &seen),
        SampleFormat::I32 => listen::<i32>(&in_device, &in_config, &options, queue_in, &seen),
        SampleFormat::I24 => listen::<cpal::I24>(&in_device, &in_config, &options, queue_in, &seen),
        other => Err(format!("unsupported input format {other:?}")),
    }?;
    let playing = Playing {
        played: played.clone(),
        gap,
        period,
        total,
        channel: options.out_channel,
        queue: queue_out,
        heard: heard_in,
        seen: seen.clone(),
    };
    let buffer = settings.buffer;
    let output = match out_config.sample_format() {
        SampleFormat::F32 => play::<f32>(&out_device, &out_config, buffer, playing),
        SampleFormat::I16 => play::<i16>(&out_device, &out_config, buffer, playing),
        SampleFormat::I32 => play::<i32>(&out_device, &out_config, buffer, playing),
        SampleFormat::I24 => play::<cpal::I24>(&out_device, &out_config, buffer, playing),
        other => Err(format!("unsupported sample format {other:?}")),
    }?;
    input.play().map_err(|e| e.to_string())?;
    output.play().map_err(|e| e.to_string())?;

    let mut heard = Vec::with_capacity(total);
    let limit = Duration::from_secs_f64(total as f64 / rate * 2.0 + 5.0);
    let began = std::time::Instant::now();
    while heard.len() < total {
        if began.elapsed() > limit {
            return Err("the sound card stopped asking for audio".into());
        }
        std::thread::sleep(Duration::from_millis(20));
        if let Ok(chunk) = heard_out.read_chunk(heard_out.slots()) {
            heard.extend(chunk);
        }
    }
    drop(output);
    drop(input);

    // Each sweep, where it came back.
    let lags: Vec<Option<(usize, f32)>> = (0..TAKES)
        .map(|k| {
            let from = gap + k * period;
            lag(&played, &heard[from..(from + period).min(heard.len())], gap)
        })
        .collect();
    Ok(report(&Measured {
        out_name,
        in_name,
        rate,
        buffer,
        lags,
        out: seen.out.steady(),
        out_last: seen.out.last(),
        input: seen.input.steady(),
        input_last: seen.input.last(),
        waiting: seen.waiting.load(Relaxed) as f64 / seen.reads.load(Relaxed).max(1) as f64,
        short: seen.short.load(Relaxed),
        dropped: seen.dropped.load(Relaxed),
    }))
}

struct Measured {
    out_name: String,
    in_name: String,
    rate: f64,
    buffer: u32,
    lags: Vec<Option<(usize, f32)>>,
    out: Option<Duration>,
    out_last: Option<Duration>,
    input: Option<Duration>,
    input_last: Option<Duration>,
    /// Frames in the queue when the output callback read, on average.
    waiting: f64,
    short: u64,
    dropped: u64,
}

/// The table, as Markdown so it pastes into an issue.
fn report(m: &Measured) -> String {
    use std::fmt::Write;
    let ms = |frames: f64| frames / m.rate * 1000.0;
    let reported = |d: Option<Duration>| match d {
        Some(d) => format!(
            "{:.0} frames ({:.1} ms)",
            d.as_secs_f64() * m.rate,
            d.as_secs_f64() * 1000.0
        ),
        None => "not reported".into(),
    };
    let mut s = String::new();
    let _ = writeln!(s, "Output: {}", m.out_name);
    let _ = writeln!(s, "Input: {}", m.in_name);
    let _ = writeln!(
        s,
        "{} ({}), {:.0} Hz, buffer {} frames\n",
        std::env::consts::OS,
        cpal::default_host().id().name(),
        m.rate,
        m.buffer
    );
    let _ = writeln!(s, "| Sweep | Round trip | Alike |");
    let _ = writeln!(s, "| --- | --- | --- |");
    for (k, l) in m.lags.iter().enumerate() {
        let _ = match l {
            Some((frames, alike)) => writeln!(
                s,
                "| {} | {} frames ({:.1} ms) | {:.2} |",
                k + 1,
                frames,
                ms(*frames as f64),
                alike
            ),
            None => writeln!(s, "| {} | not heard | |", k + 1),
        };
    }
    let mut found: Vec<usize> = m.lags.iter().flatten().map(|l| l.0).collect();
    found.sort_unstable();
    let _ = writeln!(s);
    if found.is_empty() {
        let _ = writeln!(
            s,
            "The sweep didn't come back: check the cable and the channel numbers."
        );
    } else {
        let median = found[found.len() / 2];
        let spread = found[found.len() - 1] - found[0];
        let _ = writeln!(
            s,
            "Measured round trip: {median} frames ({:.1} ms), {spread} frames between the shortest and the longest.",
            ms(median as f64)
        );
        if let (Some(o), Some(i)) = (m.out, m.input) {
            let told = (o + i).as_secs_f64() * m.rate;
            let _ = writeln!(
                s,
                "Not in the driver's figures: {:.0} frames ({:.1} ms), the input's queue included.",
                median as f64 - told,
                ms(median as f64 - told)
            );
        }
    }
    let _ = writeln!(
        s,
        "Driver, output: {} usually, {} last.",
        reported(m.out),
        reported(m.out_last)
    );
    let _ = writeln!(
        s,
        "Driver, input: {} usually, {} last.",
        reported(m.input),
        reported(m.input_last)
    );
    let _ = writeln!(
        s,
        "Input queue: {:.0} frames ({:.1} ms) waiting on average; {} frames short, {} dropped.",
        m.waiting,
        ms(m.waiting),
        m.short,
        m.dropped
    );
    s
}

/// The input stream: one channel into the queue.
fn listen<T>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    options: &Options,
    mut queue: rtrb::Producer<f32>,
    seen: &Arc<Seen>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let all = config.channels() as usize;
    let channel = options.in_channel;
    let seen = seen.clone();
    device
        .build_input_stream::<T, _, _>(
            config.config(),
            move |data: &[T], info| {
                let stamp = info.timestamp();
                if let Some(late) = stamp.callback.checked_duration_since(stamp.capture) {
                    seen.input.report(late);
                }
                let frames = (data.len() / all).min(queue.slots());
                if let Ok(chunk) = queue.write_chunk_uninit(frames) {
                    chunk.fill_from_iter(
                        data.chunks(all)
                            .take(frames)
                            .map(|f| f[channel].to_sample::<f32>()),
                    );
                }
            },
            |e| eprintln!("audio input: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

/// What the output callback owns.
struct Playing {
    played: Arc<[f32]>,
    gap: usize,
    period: usize,
    /// Silence from here on.
    total: usize,
    channel: usize,
    queue: rtrb::Consumer<f32>,
    heard: rtrb::Producer<f32>,
    seen: Arc<Seen>,
}

/// The output stream: the sweep out on one channel, and for each frame
/// played one frame read from the input's queue, as the studio reads it:
/// short of input the rest is silence, and with more than four callbacks
/// waiting the oldest go.
fn play<T>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    buffer: u32,
    mut p: Playing,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels() as usize;
    let buffer_size = match config.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            cpal::BufferSize::Fixed(buffer.clamp(*min, *max))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    };
    let mut at = 0usize;
    device
        .build_output_stream::<T, _, _>(
            cpal::StreamConfig {
                buffer_size,
                ..config.config()
            },
            move |data: &mut [T], info| {
                let stamp = info.timestamp();
                if let Some(late) = stamp.playback.checked_duration_since(stamp.callback) {
                    p.seen.out.report(late);
                }
                let frames = data.len() / channels;
                let extra = p.queue.slots().saturating_sub(frames * 4);
                if extra > 0 {
                    if let Ok(c) = p.queue.read_chunk(extra) {
                        c.commit_all();
                    }
                }
                // Counted once the streams have settled, as the sweeps are.
                let counted = at >= p.gap;
                if counted {
                    p.seen.waiting.fetch_add(p.queue.slots() as u64, Relaxed);
                    p.seen.reads.fetch_add(1, Relaxed);
                    p.seen.dropped.fetch_add(extra as u64, Relaxed);
                }
                for (f, frame) in data.chunks_mut(channels).enumerate() {
                    let n = at + f;
                    // Where in the sweep this frame is, if in one.
                    let s = n
                        .checked_sub(p.gap)
                        .filter(|_| n < p.total)
                        .map(|n| n % p.period)
                        .and_then(|i| p.played.get(i))
                        .copied()
                        .unwrap_or(0.0);
                    for (c, d) in frame.iter_mut().enumerate() {
                        *d = T::from_sample(if c == p.channel { s } else { 0.0 });
                    }
                    let got = p.queue.pop().unwrap_or_else(|_| {
                        if counted {
                            p.seen.short.fetch_add(1, Relaxed);
                        }
                        0.0
                    });
                    // Full once every sweep is in: the rest isn't needed.
                    let _ = p.heard.push(got);
                }
                at += frames;
            },
            |e| eprintln!("audio output: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_count_from_one() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = options(&args(&["--out-channel", "3", "--in-channel", "2"])).unwrap();
        assert_eq!((o.out_channel, o.in_channel), (2, 1));
        assert!(options(&args(&["--out-channel", "0"])).is_err());
        assert!(options(&args(&["--loud"])).is_err());
    }

    #[test]
    fn the_report_says_what_the_driver_left_out() {
        let m = Measured {
            out_name: "Out".into(),
            in_name: "In".into(),
            rate: 48_000.0,
            buffer: 256,
            lags: vec![Some((1_000, 0.98)), Some((1_010, 0.97)), None],
            out: Some(Duration::from_millis(5)),
            out_last: Some(Duration::from_millis(5)),
            input: Some(Duration::from_millis(5)),
            input_last: None,
            waiting: 300.0,
            short: 0,
            dropped: 0,
        };
        let text = report(&m);
        assert!(text.contains("Measured round trip: 1010 frames (21.0 ms), 10 frames"));
        assert!(text.contains("Not in the driver's figures: 530 frames (11.0 ms)"));
        assert!(text.contains("| 3 | not heard | |"));
        assert!(text.contains("not reported last"));
    }
}
