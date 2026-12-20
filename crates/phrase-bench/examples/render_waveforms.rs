//! Renders a gallery of tracks' waveforms and detected phrases, for looking
//! at what the detector does: an overview with the phrase bar along its
//! foot, the 2-Deck labelled phrase bar, and a scrolling view near the first
//! cut with its phrase flags, drawn by the app's waveform shader.
//!
//! Bars are the detector's own, counted from the first whole bar at or after
//! the track's start (the numbering `phrase-bench` prints, bar 1).
//!
//! Beat This! grids are used when its models are in `OPENDJ_MODELS`, as in
//! `phrase-bench`. Needs a GPU adapter (a software one such as lavapipe is
//! fine).
//!
//!     cargo run --profile fast -p phrase-bench --example render_waveforms -- OUT_DIR DIR [FILE...]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use opendj_engine::phrases::{self, Phrase};
use opendj_engine::track::{Source, Track};
use opendj_engine::{analysis, beatthis, decode};
use opendj_waveform::{
    steady_grid, wgpu, Frame, GpuTrack, GridSection, Mode, Palette, PhraseKind as WPhraseKind,
    Style, WaveformRenderer, WaveformView, GRID_SECTIONS,
};

fn kind(k: phrases::PhraseKind) -> WPhraseKind {
    use phrases::PhraseKind as P;
    match k {
        P::Intro => WPhraseKind::Intro,
        P::Build => WPhraseKind::Build,
        P::Drop => WPhraseKind::Drop,
        P::Breakdown => WPhraseKind::Breakdown,
        P::Outro => WPhraseKind::Outro,
        P::Chorus => WPhraseKind::Chorus,
        P::Verse => WPhraseKind::Verse,
    }
}

fn kind_name(k: phrases::PhraseKind) -> &'static str {
    use phrases::PhraseKind as P;
    match k {
        P::Intro => "INTRO",
        P::Build => "BUILD",
        P::Drop => "DROP",
        P::Breakdown => "BREAK",
        P::Outro => "OUTRO",
        P::Chorus => "CHORUS",
        P::Verse => "VERSE",
    }
}

fn bar_color(k: phrases::PhraseKind) -> &'static str {
    use phrases::PhraseKind as P;
    match k {
        P::Intro | P::Outro => "#245a78",
        P::Build => "#9472d5",
        P::Drop => "#ca4b68",
        P::Breakdown => "#e99b68",
        P::Chorus => "#48c5a1",
        P::Verse => "#c9a94e",
    }
}

fn parse_hex(hex: &str) -> [u32; 3] {
    let h = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap();
    [(h >> 16) & 0xff, (h >> 8) & 0xff, h & 0xff]
}

fn brighten(hex: &str, t: f32) -> String {
    let [r, g, b] = parse_hex(hex);
    let f = |c: u32| (c as f32 + (255.0 - c as f32) * t).round() as u32;
    format!("#{:02x}{:02x}{:02x}", f(r), f(g), f(b))
}

fn rgba(hex: &str, a: f32) -> String {
    let [r, g, b] = parse_hex(hex);
    format!("rgba({r},{g},{b},{a})")
}

/// The beat number of the track's first whole bar at or after its start, as
/// the app's `first_bar_beat`.
fn first_bar_beat(t: &Track) -> f64 {
    let at_start = if t.grid.is_empty() {
        if t.bpm <= 0.0 {
            return 0.0;
        }
        -t.first_beat * t.bpm / 60.0
    } else {
        t.grid.beat_at(0.0)
    };
    (at_start / 4.0 - 1e-6).ceil() * 4.0
}

fn grid_sections(t: &Track, from: f64, to: f64) -> [Option<GridSection>; GRID_SECTIONS] {
    if t.grid.is_empty() {
        steady_grid(t.bpm, t.first_beat)
    } else {
        t.grid
            .sections_in::<GRID_SECTIONS>(from, to)
            .map(|s| s.map(|(seconds, bpm, beat)| GridSection { seconds, bpm, beat }))
    }
}

/// The phrase's length in bars, as the app counts it.
fn phrase_bars(t: &Track, start: f64, end: f64) -> f64 {
    if t.bpm <= 0.0 {
        return 0.0;
    }
    let from = t.beat_at(start).max(first_bar_beat(t));
    ((t.beat_at(end) - from) / 4.0).round().max(0.0)
}

/// The 1-based track bar of a phrase start.
fn phrase_bar(t: &Track, start: f64) -> i64 {
    let bar = ((t.beat_at(start) - first_bar_beat(t)) / 4.0).max(0.0);
    (bar + 1.0).round() as i64
}

fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, view: &WaveformView) -> Vec<u8> {
    let (w, h) = view.size();
    let row = w * 4;
    let stride = row.div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (stride * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        view.texture().as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    let mut out = Vec::with_capacity((row * h) as usize);
    for line in data.chunks_exact(stride as usize) {
        out.extend_from_slice(&line[..row as usize]);
    }
    out
}

fn slug(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn audio_files(path: &Path) -> Vec<PathBuf> {
    if path.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(path)
            .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default();
        files.retain(|p| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                ["wav", "flac", "aiff", "aif", "mp3", "m4a", "ogg"]
                    .contains(&e.to_lowercase().as_str())
            })
        });
        files.sort();
        files
    } else {
        vec![path.to_path_buf()]
    }
}

struct Info {
    name: String,
    bpm: f64,
    first_beat: f64,
    duration: f64,
    phrases: Vec<Phrase>,
    bars: Vec<f64>,
    start_bars: Vec<i64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: render_waveforms OUT_DIR DIR_OR_FILE...");
        std::process::exit(2);
    }
    let out = PathBuf::from(&args[0]);
    std::fs::create_dir_all(&out).unwrap();
    let files: Vec<PathBuf> = args[1..]
        .iter()
        .flat_map(|a| audio_files(Path::new(a)))
        .collect();
    if files.is_empty() {
        eprintln!("no audio files");
        std::process::exit(1);
    }

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("no GPU adapter (install a software one such as lavapipe)");
    eprintln!(
        "adapter: {} ({:?})",
        adapter.get_info().name,
        adapter.get_info().backend
    );
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .expect("device");
    device.on_uncaptured_error(Arc::new(|e| panic!("wgpu error: {e}")));
    let renderer = WaveformRenderer::new(&device, &queue);

    let mut infos = Vec::new();
    for (idx, path) in files.iter().enumerate() {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let audio = match decode::decode(path) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("skipped {}: {e}", path.display());
                continue;
            }
        };
        let hint: Option<f64> = None;
        let dsp = analysis::analyse(&audio, hint);
        let mut beat = dsp.clone();
        let mut a = dsp;
        if beatthis::wanted(&a) {
            match beatthis::refine(&mut beat, &audio, hint) {
                Ok(()) => a = beat,
                Err(e) => eprintln!("no Beat This! beats for {}: {e}", path.display()),
            }
        }
        let mut track = Track {
            id: idx,
            artist: String::new(),
            title: name.clone(),
            album: String::new(),
            genre: String::new(),
            rating: 0,
            bpm: a.bpm,
            key: String::new(),
            duration: audio.duration(),
            first_beat: a.first_beat,
            grid: Default::default(),
            source: Source::File(path.clone()),
            waveform: Arc::new(a.waveform.clone()),
            audio: None,
            cover: None,
            info: Default::default(),
        };
        track.set_grid(a.grid.clone());
        if track.duration <= 0.0 {
            let finest = track.waveform.levels.first().map_or(0, Vec::len);
            if track.waveform.bins_per_second > 0.0 {
                track.duration = finest as f64 / track.waveform.bins_per_second;
            }
        }
        let found = phrases::detect(&track);
        let found_w: Vec<(f64, WPhraseKind)> =
            found.iter().map(|p| (p.start, kind(p.kind))).collect();
        eprintln!(
            "{}: {:.1} BPM, {:.1} s, {} phrases (first bar {})",
            name,
            track.bpm,
            track.duration,
            found.len(),
            found.first().map_or(0, |p| phrase_bar(&track, p.start))
        );

        let gpu_track = Arc::new(GpuTrack::new(
            &device,
            &queue,
            &renderer,
            idx,
            &track.waveform.levels,
            track.waveform.bins_per_second,
        ));
        let file_slug = slug(&name);

        let (ow, oh) = (1400u32, 170u32);
        let mut overview = WaveformView::new(&device, Mode::Overview, ow, oh);
        overview.set_style(Style::Rgb);
        overview.set_palette(Palette::rgb(0));
        overview.set_track(&device, &renderer, Some(&gpu_track));
        let overview_frame = Frame {
            play_seconds: 0.0,
            visible_seconds: 10.0,
            duration: track.duration,
            first_bar_beat: first_bar_beat(&track),
            grid: grid_sections(&track, 0.0, track.duration),
            cue: None,
            loop_range: None,
            loop_marking: None,
            hotcues: [None; 16],
            memory: Vec::new(),
            slip: None,
            gain: 1.0,
            phrases: found_w.clone(),
            tempos: Vec::new(),
            keys: Vec::new(),
        };
        overview.render(&device, &queue, &renderer, Some(&overview_frame), 1.0);
        let data = read_back(&device, &queue, &overview);
        image::RgbaImage::from_raw(ow, oh, data)
            .unwrap()
            .save(out.join(format!("{file_slug}-overview.png")))
            .unwrap();

        let (sw, sh) = (1400u32, 210u32);
        let mut scrolling = WaveformView::new(&device, Mode::Scrolling, sw, sh);
        scrolling.set_style(Style::Rgb);
        scrolling.set_palette(Palette::rgb(0));
        scrolling.set_track(&device, &renderer, Some(&gpu_track));
        let cut = found.get(1).map_or(track.duration * 0.25, |p| p.start);
        let visible = 10.0;
        let play = (cut + 2.0).min((track.duration - visible / 2.0).max(0.0));
        let half = visible.max(10.0) * 1.1;
        let scrolling_frame = Frame {
            play_seconds: play,
            visible_seconds: visible,
            duration: track.duration,
            first_bar_beat: first_bar_beat(&track),
            grid: grid_sections(&track, play - half, play + half),
            cue: None,
            loop_range: None,
            loop_marking: None,
            hotcues: [None; 16],
            memory: Vec::new(),
            slip: None,
            gain: 1.0,
            phrases: found_w.clone(),
            tempos: Vec::new(),
            keys: Vec::new(),
        };
        scrolling.render(&device, &queue, &renderer, Some(&scrolling_frame), 1.0);
        let data = read_back(&device, &queue, &scrolling);
        image::RgbaImage::from_raw(sw, sh, data)
            .unwrap()
            .save(out.join(format!("{file_slug}-scrolling.png")))
            .unwrap();

        let ends: Vec<f64> = found
            .iter()
            .skip(1)
            .map(|p| p.start)
            .chain([track.duration])
            .collect();
        let bars = found
            .iter()
            .zip(&ends)
            .map(|(p, &end)| phrase_bars(&track, p.start, end))
            .collect();
        let start_bars = found.iter().map(|p| phrase_bar(&track, p.start)).collect();
        infos.push((
            Info {
                name,
                bpm: track.bpm,
                first_beat: track.first_beat,
                duration: track.duration,
                phrases: found,
                bars,
                start_bars,
            },
            file_slug,
            scrolling_frame.play_seconds,
        ));
    }

    let mut html = String::from(
        "<!doctype html><meta charset=utf-8><title>openDJ phrases</title>\n\
         <style>\n\
         body { background:#0d0d0e; color:#e8e8ea; font:14px system-ui,sans-serif; margin:24px; max-width:1400px; }\n\
         h1 { font-size:20px; font-weight:600; }\n\
         h2 { font-size:16px; margin-top:36px; border-top:1px solid #2c2c2f; padding-top:16px; }\n\
         .meta { color:#a8a8ad; font-size:12px; margin:4px 0 12px; }\n\
         img { width:100%; display:block; border-radius:4px; background:#0d0d0e; }\n\
         .bar { display:flex; height:14px; margin:6px 0 4px; gap:2px; }\n\
         .block { display:flex; align-items:center; justify-content:center; min-width:0; border-radius:2px; font-size:10px; font-weight:600; white-space:nowrap; overflow:hidden; }\n\
         .block span { padding:0 4px; }\n\
         table { border-collapse:collapse; font-size:13px; margin:8px 0 0; }\n\
         th, td { text-align:left; padding:4px 12px 4px 0; border-bottom:1px solid #1f1f22; }\n\
         th { color:#a8a8ad; font-weight:500; }\n\
         .caption { color:#a8a8ad; font-size:12px; margin:2px 0 10px; }\n\
         </style>\n\
         <h1>openDJ phrase waveforms</h1>\n\
         <div class=caption>Detected with Beat This! grids where their models are present; bars count from the track's first whole bar (the detector's numbering, bar 1). The overview draws the phrase bar along its foot; the strip below it is the 2-Deck labelled phrase bar; scrolling is centred near the first cut, with phrase flags.</div>\n",
    );
    for (info, file_slug, play) in &infos {
        html.push_str(&format!("<h2>{}</h2>\n", info.name));
        html.push_str(&format!(
            "<div class=meta>{:.2} BPM &middot; first beat {:.3} s &middot; {:.1} s &middot; {} bars &middot; {} phrases</div>\n",
            info.bpm,
            info.first_beat,
            info.duration,
            info.bars.iter().sum::<f64>().round() as i64,
            info.phrases.len()
        ));
        html.push_str(&format!(
            "<img src=\"{file_slug}-overview.png\" alt=\"overview\">\n<div class=caption>overview with the phrase bar along its foot</div>\n"
        ));
        html.push_str("<div class=caption>2-Deck phrase bar</div><div class=bar>");
        let total: f64 = info.bars.iter().sum::<f64>().max(1.0);
        for (i, ((p, bars), &bar)) in info
            .phrases
            .iter()
            .zip(&info.bars)
            .zip(&info.start_bars)
            .enumerate()
        {
            let pct = 100.0 * bars / total;
            let color = bar_color(p.kind);
            let (bg, fg) = if i == 0 {
                (brighten(color, 0.35), "#e8e8ea".to_string())
            } else {
                (rgba(color, 0.28), brighten(color, 0.45))
            };
            html.push_str(&format!(
                "<div class=block style=\"width:{pct:.3}%;background:{};color:{};\" title=\"bar {} &middot; {} &middot; {:.1} s &middot; {:.0} bars\"><span>{} &middot; {:.0}</span></div>",
                bg,
                fg,
                bar,
                kind_name(p.kind),
                p.start,
                bars,
                kind_name(p.kind),
                bars
            ));
        }
        html.push_str("</div>\n");
        html.push_str(&format!(
            "<img src=\"{file_slug}-scrolling.png\" alt=\"scrolling\">\n<div class=caption>scrolling at {:.1} s</div>\n",
            play
        ));
        html.push_str(
            "<table><tr><th>#</th><th>bar</th><th>start</th><th>kind</th><th>bars</th><th>energy</th></tr>\n",
        );
        for (i, ((p, bars), &bar)) in info
            .phrases
            .iter()
            .zip(&info.bars)
            .zip(&info.start_bars)
            .enumerate()
        {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{:.1} s</td><td>{}</td><td>{:.0}</td><td>{}</td></tr>\n",
                i + 1,
                bar,
                p.start,
                kind_name(p.kind),
                bars,
                p.energy
            ));
        }
        html.push_str("</table>\n");
    }
    std::fs::write(out.join("index.html"), html).unwrap();
    eprintln!("wrote {}", out.join("index.html").display());
}
