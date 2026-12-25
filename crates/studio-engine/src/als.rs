//! Reads Ableton Live sets (.als): gzip-compressed XML. Tracks come in with
//! their names, colours, mixer settings and Session clips (MIDI notes, or
//! recordings with their warp markers); devices are listed by name until
//! the studio can load them.
//!
//! Written against Live 12 sets; Live 10 and 11 use the same layout except
//! `MasterTrack` for `MainTrack`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use roxmltree::{Document, Node};

use crate::clip::{
    AudioClip, AudioTo, Clip, DeviceInfo, Io, Kit, MidiFrom, Monitoring, Note, Pad, PluginFormat,
    PluginRef, Scene, Sound, Track, MAX_SCENES, MAX_TRACKS, SCENES,
};

/// What the studio takes from a Live set.
pub struct LiveSet {
    pub tempo: f64,
    pub tracks: Vec<Track>,
    /// Return tracks: name and colour.
    pub returns: Vec<(String, u32)>,
    /// Scenes in the set (the studio holds up to [`MAX_SCENES`]).
    pub scenes: usize,
    /// Their names and colours, as many as the tracks have slots.
    pub scene_list: Vec<Scene>,
    /// What didn't come in, for the status line and `--als-info`.
    pub left_out: Vec<String>,
}

/// Live's 70 clip and track colours, by index.
pub const PALETTE: [u32; 70] = [
    0xFF94A6, 0xFFA529, 0xCC9927, 0xF7F47C, 0xBFFB00, 0x1AFF2F, 0x25FFA8, 0x5CFFE8, 0x8BC5FF,
    0x5480E4, 0x92A7FF, 0xD86CE4, 0xE553A0, 0xFFFFFF, 0xFF3636, 0xF66C03, 0x99724B, 0xFFF034,
    0x87FF67, 0x3DC300, 0x00BFAF, 0x19E9FF, 0x10A4EE, 0x007DC0, 0x886CE4, 0xB677C6, 0xFF39D4,
    0xD0D0D0, 0xE2675A, 0xFFA374, 0xD3AD71, 0xEDFFAE, 0xD2E498, 0xBAD074, 0x9BC48D, 0xD4FDE1,
    0xCDF1F8, 0xB9C1E3, 0xCDBBE4, 0xAE98E5, 0xE5DCE1, 0xA9A9A9, 0xC6928B, 0xB78256, 0x99836A,
    0xBFBA69, 0xA6BE00, 0x7DB04D, 0x88C2BA, 0x9BB3C4, 0x85A5C2, 0x8393CC, 0xA595B5, 0xBF9FBE,
    0xBC7196, 0x7B7B7B, 0xAF3333, 0xA95131, 0x724F41, 0xDBC300, 0x85961F, 0x539F31, 0x0A9C8E,
    0x236384, 0x1A2F96, 0x2F52A2, 0x624BAD, 0xA34BAD, 0xCC2E6E, 0x3C3C3C,
];

pub fn color(index: usize) -> u32 {
    PALETTE.get(index).copied().unwrap_or(0xB69CFF)
}

/// The XML inside an .als file.
pub fn xml(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.starts_with(b"<?xml") {
        return String::from_utf8(bytes).map_err(|e| e.to_string());
    }
    let mut out = String::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .read_to_string(&mut out)
        .map_err(|e| format!("{}: not a Live set ({e})", path.display()))?;
    Ok(out)
}

/// Reads the set at `path`; audio files are found next to it but not
/// decoded (see [`decode_audio`]).
pub fn read(path: &Path) -> Result<LiveSet, String> {
    let text = xml(path)?;
    parse(&text, path.parent().unwrap_or(Path::new(".")))
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(name))
}

/// The node at a `/`-separated path of child names.
fn at<'a, 'i>(n: Node<'a, 'i>, path: &str) -> Option<Node<'a, 'i>> {
    path.split('/').try_fold(n, |n, name| child(n, name))
}

/// The `Value` attribute at `path`.
fn value<'a>(n: Node<'a, '_>, path: &str) -> Option<&'a str> {
    at(n, path)?.attribute("Value")
}

fn number(n: Node, path: &str) -> Option<f64> {
    value(n, path)?.parse().ok()
}

fn attr(n: Node, name: &str) -> Option<f64> {
    n.attribute(name)?.parse().ok()
}

/// A linear gain as a fader position (see `control::fader_gain`).
fn fader(gain: f64) -> f32 {
    if gain <= 0.000_4 {
        return 0.0;
    }
    let db = 20.0 * gain.log10();
    (1.0 - (6.0 - db) / 66.0).clamp(0.0, 1.0) as f32
}

thread_local! {
    /// The set's folder while it's read, for samples kept beside it.
    static FOLDER: std::cell::RefCell<PathBuf> = const { std::cell::RefCell::new(PathBuf::new()) };
}

pub fn parse(text: &str, folder: &Path) -> Result<LiveSet, String> {
    FOLDER.with(|f| *f.borrow_mut() = folder.to_path_buf());
    let doc = Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            nodes_limit: u32::MAX,
            ..Default::default()
        },
    )
    .map_err(|e| format!("not a Live set: {e}"))?;
    let set = doc
        .descendants()
        .find(|n| n.has_tag_name("LiveSet"))
        .ok_or("not a Live set: no LiveSet")?;
    let main = child(set, "MainTrack").or_else(|| child(set, "MasterTrack"));
    let tempo = main
        .and_then(|m| number(m, "DeviceChain/Mixer/Tempo/Manual"))
        .unwrap_or(120.0);
    let scene_list: Vec<Scene> = child(set, "Scenes").map_or_else(
        || vec![Scene::default(); SCENES],
        |s| {
            s.children()
                .filter(Node::is_element)
                .map(|n| Scene {
                    name: value(n, "Name").unwrap_or("").to_string(),
                    color: number(n, "Color")
                        .filter(|c| *c >= 0.0)
                        .map(|c| color(c as usize)),
                })
                .collect()
        },
    );
    let scenes = scene_list.len();
    let mut left_out = Vec::new();
    if scenes > MAX_SCENES {
        left_out.push(format!("scenes {} to {scenes}", MAX_SCENES + 1));
    }
    let mut scene_list = scene_list;
    scene_list.truncate(MAX_SCENES);
    if scene_list.is_empty() {
        scene_list.push(Scene::default());
    }
    let rows = scene_list.len();
    let mut tracks = Vec::new();
    let mut returns = Vec::new();
    let all = child(set, "Tracks").ok_or("not a Live set: no Tracks")?;
    for t in all.children().filter(Node::is_element) {
        let name = value(t, "Name/EffectiveName")
            .unwrap_or("Track")
            .to_string();
        let colour = color(number(t, "Color").unwrap_or(0.0) as usize);
        match t.tag_name().name() {
            "ReturnTrack" => returns.push((name, colour)),
            "GroupTrack" => left_out.push(format!("group track {name} (its tracks come in)")),
            kind @ ("AudioTrack" | "MidiTrack") => {
                if tracks.len() == MAX_TRACKS {
                    left_out.push(format!("track {name} (the studio holds {MAX_TRACKS})"));
                    continue;
                }
                let name = without_number(&name, tracks.len() + 1);
                let track = read_track(
                    t,
                    kind == "AudioTrack",
                    name,
                    colour,
                    (tempo, rows),
                    folder,
                    &mut left_out,
                );
                tracks.push(track);
            }
            _ => {}
        }
    }
    Ok(LiveSet {
        tempo,
        tracks,
        returns,
        scenes,
        scene_list,
        left_out,
    })
}

/// A track name without a leading number that only repeats its position
/// ("1 Mic" or "1-Audio" for the first track), which the window already
/// shows.
fn without_number(name: &str, position: usize) -> String {
    let n = position.to_string();
    match name.strip_prefix(&n) {
        Some(rest) if rest.starts_with([' ', '-']) && !rest[1..].trim().is_empty() => {
            rest[1..].trim().to_string()
        }
        _ => name.to_string(),
    }
}

fn read_track(
    t: Node,
    audio: bool,
    name: String,
    colour: u32,
    (tempo, scenes): (f64, usize),
    folder: &Path,
    left_out: &mut Vec<String>,
) -> Track {
    let chain = child(t, "DeviceChain");
    let devices: Vec<DeviceInfo> = chain
        .and_then(|c| at(c, "DeviceChain/Devices"))
        .map(|d| {
            d.children()
                .filter(Node::is_element)
                .flat_map(devices)
                .collect()
        })
        .unwrap_or_default();
    let sound = if audio {
        Sound::Audio
    } else {
        stand_in(&name, chain.and_then(|c| at(c, "DeviceChain/Devices")))
    };
    let mut track = Track::new(&name, sound, vec![None; scenes]);
    track.color = Some(colour);
    track.devices = devices;
    track.kit = chain
        .and_then(|c| at(c, "DeviceChain/Devices"))
        .and_then(|d| d.children().find(|n| n.has_tag_name("DrumGroupDevice")))
        .map(|d| Arc::new(kit(d, folder)));
    if let Some(c) = chain {
        track.volume = number(c, "Mixer/Volume/Manual").map(fader);
        track.pan = number(c, "Mixer/Pan/Manual").map_or(0.5, |p| ((p + 1.0) / 2.0) as f32);
        track.muted = value(c, "Mixer/Speaker/Manual") == Some("false");
        track.solo = value(c, "Mixer/SoloSink") == Some("true");
        track.io = io(c, audio);
        // An External Instrument plays the track through its own routing.
        let ext = track.devices.iter().find_map(|d| match &d.builtin {
            Some(crate::devices::Settings::External(e)) if d.on => Some(e.clone()),
            _ => None,
        });
        if let Some(e) = ext {
            track.io.midi_to = e.midi_to.or(track.io.midi_to.take());
            track.io.audio_in = e.audio_in.or(track.io.audio_in);
        }
        if let Some(slots) = at(c, "MainSequencer/ClipSlotList") {
            for (s, slot) in slots.children().filter(Node::is_element).enumerate() {
                let Some(clip) = slot
                    .descendants()
                    .find(|n| n.has_tag_name("AudioClip") || n.has_tag_name("MidiClip"))
                else {
                    continue;
                };
                if s >= scenes {
                    continue;
                }
                track.slots[s] = if clip.has_tag_name("MidiClip") {
                    midi_clip(clip)
                } else {
                    audio_clip(clip, tempo, folder)
                };
                if let Some(c) = track.slots[s].as_mut() {
                    c.color = number(clip, "Color")
                        .filter(|i| *i >= 0.0)
                        .map(|i| color(i as usize));
                    c.launch = launch(clip);
                }
            }
        }
        let arranged = at(c, "MainSequencer/Sample/ArrangerAutomation/Events")
            .into_iter()
            .chain(at(
                c,
                "MainSequencer/ClipTimeable/ArrangerAutomation/Events",
            ))
            .map(|e| e.children().filter(Node::is_element).count())
            .sum::<usize>();
        if arranged > 0 {
            left_out.push(format!("{arranged} Arrangement clips on {name}"));
        }
    }
    track
}

/// A device's name and kind.
/// The devices a chain's device node stands for: itself, or, for an
/// audio effect or instrument rack with a single chain, the devices in
/// that chain (a rack used only to group effects). A MIDI Effect Rack
/// stays a rack, with its macros.
fn devices(d: Node) -> Vec<DeviceInfo> {
    let rack = matches!(
        d.tag_name().name(),
        "AudioEffectGroupDevice" | "InstrumentGroupDevice"
    );
    if rack {
        let branches: Vec<Node> = child(d, "Branches")
            .map(|b| b.children().filter(Node::is_element).collect())
            .unwrap_or_default();
        if let [branch] = branches[..] {
            let inner = [
                "MidiToAudioDeviceChain",
                "AudioToAudioDeviceChain",
                "MidiToMidiDeviceChain",
            ]
            .iter()
            .find_map(|c| at(branch, &format!("DeviceChain/{c}/Devices")));
            if let Some(inner) = inner {
                let on = on(d);
                return inner
                    .children()
                    .filter(Node::is_element)
                    .flat_map(devices)
                    .map(|mut x| {
                        x.on &= on;
                        x
                    })
                    .collect();
            }
        }
    }
    vec![device(d)]
}

fn on(d: Node) -> bool {
    value(d, "On/Manual") != Some("false")
}

/// A four-character code from Live's number for it.
fn four_cc(n: i64) -> String {
    (n as u32)
        .to_be_bytes()
        .iter()
        .map(|&b| b as char)
        .collect()
}

/// Hex digits (with any whitespace) as bytes.
fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    digits
        .chunks(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect()
}

fn hex_text(n: Option<Node>) -> Option<Vec<u8>> {
    unhex(n?.text()?).filter(|b| !b.is_empty())
}

/// An Audio Unit or VST3 device's plug-in: which one, and its saved sound.
fn plugin_ref(d: Node) -> Option<PluginRef> {
    let desc = at(d, "PluginDesc")?;
    let info = desc.children().find(Node::is_element)?;
    let name = value(info, "PlugName")
        .or_else(|| value(info, "Name"))
        .unwrap_or("Plugin")
        .to_string();
    let vendor = value(info, "Manufacturer").unwrap_or("").to_string();
    let find = |tag: &str| info.descendants().find(|n| n.has_tag_name(tag));
    match info.tag_name().name() {
        "AuPluginInfo" => {
            let code = |p: &str| value(info, p)?.parse::<i64>().ok().map(four_cc);
            let (t, s, m) = (
                code("ComponentType")?,
                code("ComponentSubType")?,
                code("ComponentManufacturer")?,
            );
            Some(PluginRef {
                name,
                vendor,
                instrument: t == "aumu",
                format: PluginFormat::Au(format!("{t}:{s}:{m}")),
                state: hex_text(find("Buffer")).map(Arc::new),
            })
        }
        "Vst3PluginInfo" => {
            let uid = child(info, "Uid")?;
            let id: String = (0..4)
                .map(|i| {
                    let v: i64 = value(uid, &format!("Fields.{i}"))
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    format!("{:08X}", v as u32)
                })
                .collect();
            let component = hex_text(find("ProcessorState"));
            let controller = hex_text(find("ControllerState")).unwrap_or_default();
            Some(PluginRef {
                name,
                vendor,
                // Live's device type for a VST3: 1 an instrument, 2 an effect.
                instrument: value(info, "DeviceType") == Some("1"),
                format: PluginFormat::Vst3(id),
                state: component
                    .map(|c| Arc::new(opendj_plugin_host::presets::pack_states(&c, &controller))),
            })
        }
        _ => None,
    }
}

fn device(d: Node) -> DeviceInfo {
    let tag = d.tag_name().name();
    let on = on(d);
    if tag == "AuPluginDevice" || tag == "PluginDevice" {
        let kind = match at(d, "PluginDesc")
            .and_then(|p| p.children().find(Node::is_element))
            .map(|i| i.tag_name().name())
        {
            Some("AuPluginInfo") => "AU",
            Some("Vst3PluginInfo") => "VST3",
            Some("VstPluginInfo") => "VST",
            _ => "Plugin",
        };
        let plugin = plugin_ref(d);
        let name = plugin.as_ref().map_or_else(
            || {
                at(d, "PluginDesc")
                    .and_then(|p| p.children().find(Node::is_element))
                    .and_then(|i| value(i, "PlugName").or_else(|| value(i, "Name")))
                    .unwrap_or("Plugin")
                    .to_string()
            },
            |p| p.name.clone(),
        );
        return DeviceInfo {
            name,
            kind: kind.into(),
            on,
            plugin,
            builtin: None,
        };
    }
    let builtin = builtin(d);
    let user = value(d, "UserName").filter(|n| !n.is_empty());
    // A Max for Live device goes by its patch's name.
    let patch = (tag == "MxDeviceInstrument").then(|| mx_patch(d)).flatten();
    let live = match tag {
        _ if patch.is_some() => patch.as_deref().unwrap_or_default(),
        "Eq8" => "EQ Eight",
        "ChannelEq" => "Channel EQ",
        "AudioEffectGroupDevice" => "Audio Effect Rack",
        "InstrumentGroupDevice" => "Instrument Rack",
        "MidiEffectGroupDevice" => "MIDI Effect Rack",
        "DrumGroupDevice" => "Drum Rack",
        "Hybrid" => "Hybrid Reverb",
        "Compressor2" => "Compressor",
        "GlueCompressor" => "Glue Compressor",
        "Redux2" => "Redux",
        "Chorus2" => "Chorus-Ensemble",
        "PhaserNew" => "Phaser-Flanger",
        "AutoPan" => "Auto Pan",
        "BeatRepeat" => "Beat Repeat",
        "StereoGain" => "Utility",
        "SpectrumAnalyzer" => "Spectrum",
        "MidiScale" => "Scale",
        "MidiChord" => "Chord",
        "DrumBuss" => "Drum Buss",
        "OriginalSimpler" => "Simpler",
        "InstrumentVector" => "Wavetable",
        "Drift" => "Drift",
        "UltraAnalog" => "Analog",
        "MultiSampler" => "Sampler",
        "InstrumentImpulse" => "Impulse",
        "DrumCell" => "Drum Sampler",
        "MxDeviceInstrument" => "Max for Live instrument",
        "ProxyInstrumentDevice" => "External Instrument",
        "AutoFilter" | "AutoFilter2" => "Auto Filter",
        "MidiArpeggiator" => "Arpeggiator",
        "MidiNoteLength" => "Note Length",
        "MidiPitcher" => "Pitch",
        "MidiRandom" => "Random",
        "MidiVelocity" => "Velocity",
        "MidiNoteEcho" => "Note Echo",
        other => other,
    };
    DeviceInfo {
        name: match user {
            Some(u) if u != live => format!("{u} ({live})"),
            _ => live.to_string(),
        },
        kind: "Live".into(),
        on,
        plugin: None,
        builtin,
    }
}

/// A device on one of openDJ's effects, with a Live device's Dry/Wet.
fn wrapped(
    kind: crate::stock_fx::Wrap,
    flanger: bool,
    dry_wet: Option<f32>,
) -> crate::devices::Settings {
    let mut s = crate::stock_fx::WrapSettings::new(kind);
    if flanger {
        s.set(0, 1.0);
    }
    s.dry_wet = dry_wet.map_or(1.0, |v| v.clamp(0.0, 1.0));
    crate::devices::Settings::Wrapped(s)
}

/// The studio's own device for a Live device it matches, with the set's
/// settings.
fn builtin(d: Node) -> Option<crate::devices::Settings> {
    use crate::devices::*;
    use crate::fx;
    use crate::stock_fx::Wrap;
    let num = |p: &str| number(d, &format!("{p}/Manual")).map(|v| v as f32);
    let flag = |p: &str| value(d, &format!("{p}/Manual")) == Some("true");
    Some(match d.tag_name().name() {
        "ProxyInstrumentDevice" => Settings::External(external(d)),
        "StereoGain" => Settings::Utility(UtilitySettings {
            gain: num("Gain").unwrap_or(1.0),
            width: num("StereoWidth").unwrap_or(1.0),
            mono: flag("Mono"),
            balance: num("Balance").unwrap_or(0.0),
            mute: flag("Mute"),
            invert: [flag("PhaseInvertL"), flag("PhaseInvertR")],
            channels: num("ChannelMode").unwrap_or(1.0) as u8,
        }),
        "Eq8" => Settings::Eq8(Eq8Settings {
            bands: std::array::from_fn(|i| {
                let Some(a) = at(d, &format!("Bands.{i}/ParameterA")) else {
                    return Band::default();
                };
                let n = |p: &str| number(a, &format!("{p}/Manual")).map(|v| v as f32);
                Band {
                    on: value(a, "IsOn/Manual") == Some("true"),
                    shape: Shape::from_live(n("Mode").unwrap_or(3.0) as u8),
                    freq: n("Freq").unwrap_or(1000.0),
                    gain_db: n("Gain").unwrap_or(0.0),
                    q: n("Q").unwrap_or(0.71),
                }
            }),
            gain_db: num("GlobalGain").unwrap_or(0.0),
            scale: num("Scale").unwrap_or(1.0),
        }),
        "Compressor2" => Settings::Compressor(CompressorSettings {
            threshold: num("Threshold").unwrap_or(1.0),
            ratio: num("Ratio").unwrap_or(2.0),
            attack_ms: num("Attack").unwrap_or(10.0),
            release_ms: num("Release").unwrap_or(100.0),
            makeup_db: num("Gain").unwrap_or(0.0),
            knee_db: num("Knee").unwrap_or(6.0),
            dry_wet: num("DryWet").unwrap_or(1.0),
            ..Default::default()
        }),
        // Live's modulation and lo-fi effects open on openDJ's own: their
        // Dry/Wet and mode carry over, the knobs start where openDJ's do.
        "Chorus2" => {
            let mut s = wrapped(Wrap::Chorus, false, num("DryWet"));
            if let (Settings::Wrapped(w), Some(a)) = (&mut s, num("Amount")) {
                w.params[1] = a.clamp(0.0, 1.0);
            }
            s
        }
        "PhaserNew" => {
            // Its modes: Phaser, Flanger, Doubler (a short flanger).
            let flanger = num("Mode").is_some_and(|m| m >= 0.5);
            wrapped(Wrap::PhaserFlanger, flanger, num("DryWet"))
        }
        "Redux2" => {
            let mut s = wrapped(Wrap::Redux, false, num("DryWet"));
            if let Settings::Wrapped(w) = &mut s {
                // openDJ's Bitcrusher: 2 to 16 bits, and keeping 2 % to
                // all of the samples (the square of its second knob).
                let bits = num("BitDepth").unwrap_or(16.0);
                w.params[0] = ((bits - 2.0) / 14.0).clamp(0.0, 1.0);
                let kept = num("SampleRate").unwrap_or(40_000.0) / 40_000.0;
                w.params[1] = ((kept - 0.02) / 0.98).clamp(0.0, 1.0).sqrt();
            }
            s
        }
        "AutoPan" => {
            let lfo = |p: &str| num(&format!("Lfo/{p}"));
            // Its synced rate's steps aren't carried over: synced, it
            // starts at a beat.
            Settings::AutoPan(crate::stock_fx::AutoPanSettings {
                amount: lfo("LfoAmount").unwrap_or(0.5),
                sync: lfo("RateType") == Some(1.0),
                rate_hz: lfo("Frequency").unwrap_or(1.0).clamp(0.01, 40.0),
                beats: 1.0,
                phase: lfo("Phase").unwrap_or(180.0),
                offset: lfo("Offset").unwrap_or(0.0),
                // Sine and triangle carry over; other shapes play as sine.
                shape: lfo("Type").map_or(0, |t| if t == 1.0 { 1 } else { 0 }),
            })
        }
        "BeatRepeat" => {
            let d = crate::stock_fx::BeatRepeatSettings::default();
            let whole =
                |p: &str, or: u8, hi: f32| num(p).map_or(or, |v| v.round().clamp(0.0, hi) as u8);
            Settings::BeatRepeat(crate::stock_fx::BeatRepeatSettings {
                // Live's Grid and Gate have steps of their own: they
                // start at the studio's.
                interval: whole("Interval", d.interval, 7.0),
                offset: whole("Offset", d.offset, 15.0),
                chance: num("Chance").unwrap_or(d.chance),
                mode: whole("MixType", d.mode, 2.0),
                volume: num("WetLevel").map_or(d.volume, |v| v.clamp(0.0, 1.0)),
                decay: num("DampVolume").map_or(d.decay, |v| v.clamp(0.0, 1.0)),
                ..d
            })
        }
        "Operator" => {
            use crate::fm_synth::{from_operator, FmSettings, OperatorOsc};
            let oscs: [OperatorOsc; 4] = std::array::from_fn(|i| {
                let n = |p: &str| num(&format!("Operator.{i}/{p}"));
                let f = |p: &str| flag(&format!("Operator.{i}/{p}"));
                let e = |p: &str, or: f32| n(&format!("Envelope/{p}")).unwrap_or(or);
                OperatorOsc {
                    on: f("IsOn"),
                    volume: n("Volume").unwrap_or(1.0),
                    coarse: n("Tune/Coarse").unwrap_or(1.0),
                    fine: n("Tune/Fine").unwrap_or(0.0),
                    fixed: f("Tune/FixedFrequencyOn")
                        .then(|| n("Tune/FixedFrequency").unwrap_or(100.0)),
                    feedback: n("Feedback").unwrap_or(0.0),
                    vel_scale: n("VelScale").unwrap_or(50.0),
                    env: [
                        e("AttackLevel", 0.0),
                        e("AttackTime", 0.1),
                        e("DecayLevel", 1.0),
                        e("DecayTime", 400.0),
                        e("SustainLevel", 1.0),
                        e("ReleaseTime", 50.0),
                        e("ReleaseLevel", 0.0),
                    ],
                }
            });
            let name = value(d, "UserName")
                .filter(|n| !n.is_empty())
                .unwrap_or("Operator");
            Settings::Fm(FmSettings::own(from_operator(
                &oscs,
                num("Globals/Algorithm").unwrap_or(0.0).max(0.0) as usize,
                num("Globals/Transpose").unwrap_or(0.0) as i32,
                name,
            )))
        }
        "GlueCompressor" => {
            // Ratio, Attack and Release are Live's step numbers.
            let pick = |p: &str, steps: &[f32], or: usize| {
                let i = num(p).map_or(or, |v| v.round().max(0.0) as usize);
                steps[i.min(steps.len() - 1)]
            };
            Settings::Compressor(CompressorSettings {
                threshold: from_db(num("Threshold").unwrap_or(0.0)),
                ratio: pick("Ratio", &GLUE_RATIOS, 1),
                attack_ms: pick("Attack", &GLUE_ATTACKS_MS, 5),
                release_ms: pick("Release", &GLUE_RELEASES_MS, 6),
                makeup_db: num("Makeup").unwrap_or(0.0),
                range_db: num("Range").map_or(GLUE_RANGE, |r| r.abs().min(GLUE_RANGE)),
                dry_wet: num("DryWet").unwrap_or(1.0),
                soft_clip: flag("PeakClipIn"),
                ..CompressorSettings::glue()
            })
        }
        "Delay" => {
            // Live's synced choices, in sixteenths.
            const SIXTEENTHS: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 16.0];
            let n = |p: &str, c: &str| num(&format!("DelayLine_{p}{c}"));
            let beats = |c: &str| {
                let i = n("SyncedSixteenth", c).unwrap_or(2.0).clamp(0.0, 7.0) as usize;
                let offset = n("Offset", c).unwrap_or(0.0) as f64 / 100.0;
                SIXTEENTHS[i] / 4.0 * (1.0 + offset)
            };
            let mut s = fx::DelaySettings {
                echo: false,
                sync: flag("DelayLine_SyncL"),
                beats: [beats("L"), beats("R")],
                seconds: [
                    n("Time", "L").unwrap_or(0.25),
                    n("Time", "R").unwrap_or(0.25),
                ],
                link: flag("DelayLine_Link"),
                feedback: num("Feedback").unwrap_or(0.5),
                invert: false,
                ping_pong: flag("DelayLine_PingPong"),
                filter_on: flag("Filter_On"),
                high_pass: 60.0,
                low_pass: 8000.0,
                input_db: 0.0,
                output: 1.0,
                dry_wet: num("DryWet").unwrap_or(0.5),
            };
            s.set_band(
                num("Filter_Frequency").unwrap_or(1000.0),
                num("Filter_Bandwidth").unwrap_or(8.0),
            );
            Settings::Delay(s)
        }
        "Echo" => {
            let n = |p: &str, c: &str| num(&format!("Delay_{p}{c}"));
            let beats = |c: &str| {
                // Notes, triplets, dotted or sixteenths; a division of d is
                // 2^d of a bar.
                let whole = 4.0 * 2f64.powf(n("SyncedDivision", c).unwrap_or(-3.0) as f64);
                let offset = n("Offset", c).unwrap_or(0.0) as f64 / 100.0;
                let b = match n("SyncMode", c).unwrap_or(0.0) as u8 {
                    1 => whole * 2.0 / 3.0,
                    2 => whole * 1.5,
                    3 => n("SyncedSixteenth", c).unwrap_or(3.0).max(1.0) as f64 / 4.0,
                    _ => whole,
                };
                b * (1.0 + offset)
            };
            Settings::Delay(fx::DelaySettings {
                echo: true,
                sync: flag("Delay_SyncL"),
                beats: [beats("L"), beats("R")],
                seconds: [
                    n("Time", "L").unwrap_or(0.375),
                    n("Time", "R").unwrap_or(0.375),
                ],
                link: flag("Delay_TimeLink"),
                feedback: num("Feedback").unwrap_or(0.5),
                invert: flag("FeedbackInvert"),
                ping_pong: num("ChannelMode") == Some(1.0),
                filter_on: flag("Filter_On"),
                high_pass: num("Filter_HighPassFrequency").unwrap_or(50.0),
                low_pass: num("Filter_LowPassFrequency").unwrap_or(5000.0),
                input_db: num("InputGain").unwrap_or(0.0),
                output: num("OutputGain").unwrap_or(1.0),
                dry_wet: num("DryWet").unwrap_or(0.5),
            })
        }
        "Reverb" => {
            let band = num("BandFreq").unwrap_or(830.0);
            let half = 2f32.powf(num("BandWidth").unwrap_or(5.8) / 2.0);
            let room = num("RoomSize").unwrap_or(100.0).max(0.22);
            Settings::Reverb(fx::ReverbSettings {
                hybrid: false,
                predelay_ms: num("PreDelay").unwrap_or(2.5),
                decay_s: num("DecayTime").unwrap_or(1200.0) / 1000.0,
                size: (room / 0.22).ln() / (500f32 / 0.22).ln(),
                damping: if flag("ShelfHighOn") {
                    1.0 - num("ShelfHiGain").unwrap_or(0.75)
                } else {
                    0.1
                },
                low_cut_on: flag("BandLowOn"),
                low_cut: band / half,
                high_cut_on: flag("BandHighOn"),
                high_cut: band * half,
                width: num("StereoSeparation").unwrap_or(100.0) / 100.0,
                // Live keeps Reverb's Dry/Wet under this name.
                dry_wet: num("MixDirect").unwrap_or(0.5),
                ir: None,
                blend: 1.0,
                routing: 2,
            })
        }
        "Hybrid" => {
            let eq = flag("Eq_On");
            Settings::Reverb(fx::ReverbSettings {
                hybrid: true,
                predelay_ms: num("PreDelay_Time").unwrap_or(0.01) * 1000.0,
                decay_s: num("Algorithm_Decay").unwrap_or(3.5),
                size: num("Algorithm_Size").unwrap_or(0.5),
                damping: num("Algorithm_Damping").unwrap_or(0.5),
                // Its EQ's outer bands, where they're cuts (type 0).
                low_cut_on: eq && num("Eq_LowBandType") == Some(0.0),
                low_cut: num("Eq_LowBandFrequency").unwrap_or(80.0),
                high_cut_on: eq && num("Eq_HighBandType") == Some(0.0),
                high_cut: num("Eq_HighBandFrequency").unwrap_or(8000.0),
                width: num("StereoWidth").unwrap_or(1.0),
                dry_wet: num("DryWet").unwrap_or(0.5),
                // The room it convolves with; decoded by `load_irs`.
                ir: at(
                    d,
                    "ImpulseResponseHandler/SampleSlot/Value/SampleRef/FileRef",
                )
                .map(|f| {
                    let path = sample_path(f, Path::new(""));
                    fx::Ir {
                        name: ir_name(&path),
                        path,
                        frames: Arc::new(Vec::new()),
                    }
                }),
                blend: num("ConvoAlgoBlend").unwrap_or(0.5),
                routing: num("Routing").unwrap_or(1.0).clamp(0.0, 3.0) as u8,
            })
        }
        "Gate" => Settings::Gate(fx::GateSettings {
            threshold: num("Threshold").unwrap_or(0.03),
            attack_ms: num("Attack").unwrap_or(0.1),
            hold_ms: num("Hold").unwrap_or(10.0),
            release_ms: num("Release").unwrap_or(15.0),
            return_db: num("Return").unwrap_or(3.0),
            floor_db: num("Gain").unwrap_or(-40.0),
            flip: num("FlipMode").unwrap_or(0.0) != 0.0,
        }),
        "Overdrive" => Settings::Overdrive(fx::OverdriveSettings {
            mid_freq: num("MidFreq").unwrap_or(1600.0),
            bandwidth: num("BandWidth").unwrap_or(3.0),
            drive: num("Drive").unwrap_or(50.0) / 100.0,
            tone: num("Tone").unwrap_or(50.0) / 100.0,
            dry_wet: num("DryWet").unwrap_or(100.0) / 100.0,
        }),
        "Roar" => {
            let stage = |i: usize| {
                let n = |p: &str| num(&format!("Stage{i}_{p}"));
                let shaped = flag(&format!("Stage{i}_Shaper_On"));
                let lowpass = flag(&format!("Stage{i}_Filter_On")) && n("Filter_Type") == Some(0.0);
                fx::RoarStage {
                    on: flag(&format!("Stage{i}_On")),
                    shape: n("Shaper_Type").unwrap_or(0.0) as u8,
                    amount: if shaped {
                        n("Shaper_Amount").unwrap_or(0.0)
                    } else {
                        0.0
                    },
                    bias: if shaped {
                        n("Shaper_Bias").unwrap_or(0.0)
                    } else {
                        0.0
                    },
                    lowpass: n("Filter_Frequency")
                        .filter(|_| lowpass)
                        .unwrap_or(20_000.0),
                }
            };
            // Roar keeps its gains as plain factors.
            Settings::Roar(fx::RoarSettings {
                input_db: db(num("Input_InputGain").unwrap_or(1.0)),
                routing: value(d, "Input_RoutingMode")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1),
                low_mid: num("Input_LowMidCrossover").unwrap_or(200.0),
                mid_high: num("Input_MidHighCrossover").unwrap_or(2000.0),
                stages: [stage(1), stage(2), stage(3)],
                compression: num("Output_CompressionAmount").unwrap_or(0.0),
                output_db: db(num("Output_OutputGain").unwrap_or(1.0)),
                dry_wet: num("Output_DryWet").unwrap_or(1.0),
                // Names as Live's other Roar settings; a set without them
                // keeps the defaults.
                feedback: num("Feedback_FeedbackAmount")
                    .unwrap_or(0.4)
                    .clamp(0.0, 0.95),
                feedback_ms: num("Feedback_FeedbackTime").unwrap_or(250.0),
            })
        }
        // The parameter names below follow Live's own names for these
        // knobs; one a set doesn't have keeps the device's default.
        "Limiter" => Settings::Limiter(crate::limiter::LimiterSettings {
            gain_db: num("Gain").unwrap_or(0.0),
            ceiling_db: num("Ceiling").unwrap_or(-0.3),
            release_ms: num("Release").unwrap_or(300.0),
            auto_release: value(d, "AutoRelease/Manual") != Some("false"),
            lookahead: num("Lookahead").unwrap_or(0.0).clamp(0.0, 2.0) as u8,
            split: num("LinkChannels").is_some_and(|v| v == 0.0)
                || value(d, "LinkChannels/Manual") == Some("false"),
        }),
        "Saturator" => Settings::Saturator(crate::saturator::SaturatorSettings {
            drive_db: num("PreDrive").unwrap_or(0.0),
            curve: num("Type").unwrap_or(0.0).clamp(0.0, 5.0) as u8,
            output_db: num("PostDrive").unwrap_or(0.0).min(0.0),
            dry_wet: fraction(num("DryWet").unwrap_or(1.0)),
            dc: value(d, "PreDcFilter/Manual") != Some("false"),
            soft_clip: flag("PostClip"),
        }),
        "OriginalSimpler" => Settings::Simpler(simpler(d)?),
        "MultiSampler" => Settings::Sampler(sampler(d)),
        "InstrumentImpulse" => Settings::Rack(impulse(d)),
        "DrumCell" => Settings::DrumSampler(drum_cell(d)),
        "MxDeviceInstrument" => Settings::DrumSynth(ds(d)?),
        "InstrumentVector" => Settings::Wavetable(wavetable(d)),
        "Drift" => Settings::Drift(drift(d)),
        "UltraAnalog" => Settings::Analog(analog(d)),
        // A rack with one chain came in as its devices (see `devices`).
        "AudioEffectGroupDevice" => Settings::Rack(rack(d, crate::rack::Kind::Audio)),
        "InstrumentGroupDevice" => Settings::Rack(rack(d, crate::rack::Kind::Instrument)),
        "MidiEffectGroupDevice" => Settings::Rack(rack(d, crate::rack::Kind::Midi)),
        // Its pads come in with the kit, once their samples are decoded
        // (`load_kits`).
        "DrumGroupDevice" => Settings::Rack(rack(d, crate::rack::Kind::Drum)),
        "AutoFilter" | "AutoFilter2" => {
            let mut a = crate::autofilter::AutoFilterSettings::default();
            if let Some(v) = num("Cutoff").or_else(|| num("Filter_Frequency")) {
                // Older sets keep the cutoff as a MIDI note number.
                a.freq = if v <= 135.0 {
                    440.0 * ((v - 69.0) / 12.0).exp2()
                } else {
                    v
                }
                .clamp(20.0, 20_000.0);
            }
            if let Some(v) = num("FilterType").or_else(|| num("Filter_Type")) {
                a.kind = v.clamp(0.0, 4.0) as u8;
            }
            if let Some(v) = num("Resonance").or_else(|| num("Filter_Resonance")) {
                a.resonance = fraction(v).clamp(0.0, 1.25);
            }
            if let Some(v) = num("LfoAmount").or_else(|| num("Lfo_Amount")) {
                a.lfo_amount = fraction(v);
            }
            if let Some(v) = num("EnvelopeAmount").or_else(|| num("Envelope_Amount")) {
                a.env_amount = (v / if v.abs() > 1.0 { 100.0 } else { 1.0 }).clamp(-1.0, 1.0);
            }
            if let Some(v) = num("DryWet").or_else(|| num("Mix")) {
                a.dry_wet = fraction(v);
            }
            Settings::AutoFilter(a)
        }
        // MIDI effects: the type always, and the settings Live names
        // plainly; the rest start fresh.
        "MidiArpeggiator" | "MidiChord" | "MidiScale" | "MidiNoteLength" | "MidiVelocity"
        | "MidiRandom" | "MidiPitcher" | "MidiNoteEcho" => {
            use crate::midifx::MidiSettings;
            let name = match d.tag_name().name() {
                "MidiArpeggiator" => "Arpeggiator",
                "MidiChord" => "Chord",
                "MidiScale" => "Scale",
                "MidiNoteLength" => "Note Length",
                "MidiVelocity" => "Velocity",
                "MidiRandom" => "Random",
                "MidiPitcher" => "Pitch",
                _ => "Note Echo",
            };
            let (_, mut m) = MidiSettings::catalog()
                .into_iter()
                .find(|(n, _)| *n == name)?;
            match &mut m {
                MidiSettings::Pitch { shift } => {
                    *shift = num("Pitch").unwrap_or(0.0).round().clamp(-48.0, 48.0) as i8;
                }
                MidiSettings::Chord { shifts } => {
                    for (i, s) in shifts.iter_mut().enumerate() {
                        if let Some(v) = num(&format!("Shift{}", i + 1)) {
                            *s = v.round().clamp(-36.0, 36.0) as i8;
                        }
                    }
                }
                MidiSettings::Scale { root, .. } => {
                    *root = num("Base").unwrap_or(0.0).round().clamp(0.0, 11.0) as u8;
                }
                MidiSettings::Random { chance, .. } => {
                    if let Some(v) = num("Chance") {
                        *chance = fraction(v);
                    }
                }
                _ => {}
            }
            Settings::Midi(m)
        }
        _ => return None,
    })
}

/// Live's Wavetable on the built-in one: each oscillator's table is the
/// AKWF table nearest its category and name (Live's own tables don't come
/// with openDJ), with its position, pitch and level; then the sub, the
/// first filter, the amp envelope and unison. Anything a set lacks keeps
/// the device's default.
/// Live's Drift, by the names Live 12 saves (checked on a real set).
/// Times are seconds and gains linear there. The waves are in Live's
/// order: Sine, Triangle, Shark Tooth, Saturated, Saw, Pulse, Rectangle
/// for oscillator 1, and Sine, Triangle, Saturated, Saw, Rectangle for 2.
/// Not carried over: filter type II, which oscillators go through the
/// filter, the LFO's own modulation, synced and ratio rates (their Hz
/// rate is used), the cycling envelope's tilt and hold, legato and the
/// bend range.
fn drift(d: Node) -> crate::drift::DriftSettings {
    use crate::drift::{DriftSettings, LFO_WAVES, SOURCES, TARGETS, VOICE_COUNTS};
    let num = |p: &str| number(d, &format!("{p}/Manual")).map(|v| v as f32);
    let flag = |p: &str| value(d, &format!("{p}/Manual")).map(|v| v == "true");
    // A choice saved as a plain value.
    let pick = |p: &str, len: usize| {
        number(d, p).map(|v| (v.round().max(0.0) as usize).min(len - 1) as u8)
    };
    let db = |v: f32| {
        if v <= 0.0 {
            -70.0
        } else {
            (20.0 * v.log10()).clamp(-70.0, 6.0)
        }
    };
    let ms = |v: f32| (v * 1000.0).clamp(0.1, 60_000.0);
    let wave = |p: &str, order: &[u8]| {
        number(d, &format!("{p}/Manual"))
            .and_then(|v| order.get(v.round().max(0.0) as usize).copied())
    };
    let mut s = DriftSettings::default();
    macro_rules! set {
        ($f:expr, $v:expr) => {
            if let Some(v) = $v {
                $f = v;
            }
        };
    }
    // Live's order onto ours (Saw, Shark Tooth, Triangle, Rectangle,
    // Pulse, Sine, Saturated).
    set!(
        s.osc1_wave,
        wave("Oscillator1_Type", &[5, 2, 1, 6, 0, 4, 3])
    );
    set!(s.osc2_wave, wave("Oscillator2_Type", &[5, 2, 6, 0, 3]));
    set!(
        s.osc1_octave,
        num("Oscillator1_Transpose").map(|v| v.round().clamp(-2.0, 3.0) as i8)
    );
    set!(
        s.osc2_octave,
        num("Oscillator2_Transpose").map(|v| v.round().clamp(-3.0, 2.0) as i8)
    );
    set!(
        s.osc1_shape,
        num("Oscillator1_Shape").map(|v| v.clamp(0.0, 1.0))
    );
    set!(
        s.shape_src,
        pick("Oscillator1_ShapeModSource", SOURCES.len())
    );
    set!(
        s.shape_amt,
        num("Oscillator1_ShapeMod").map(|v| v.clamp(-1.0, 1.0))
    );
    // Semitones in Live.
    set!(
        s.osc2_detune,
        num("Oscillator2_Detune").map(|v| (v * 100.0).clamp(-700.0, 700.0))
    );
    set!(s.osc1_on, flag("Mixer_OscillatorOn1"));
    set!(s.osc2_on, flag("Mixer_OscillatorOn2"));
    set!(s.noise_on, flag("Mixer_NoiseOn"));
    set!(s.osc1_gain_db, num("Mixer_OscillatorGain1").map(db));
    set!(s.osc2_gain_db, num("Mixer_OscillatorGain2").map(db));
    set!(s.noise_gain_db, num("Mixer_NoiseLevel").map(db));
    // Two pitch modulations in Live, one here: the stronger.
    let pitch = (1..=2)
        .filter_map(|n| {
            Some((
                pick(&format!("PitchModulation_Source{n}"), SOURCES.len())?,
                num(&format!("PitchModulation_Amount{n}"))?,
            ))
        })
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    if let Some((src, amt)) = pitch {
        s.pitch_src = src;
        s.pitch_amt = amt.clamp(-1.0, 1.0);
    }
    set!(
        s.lp_hz,
        num("Filter_Frequency").map(|v| v.clamp(20.0, 20_000.0))
    );
    set!(s.lp_res, num("Filter_Resonance").map(|v| v.clamp(0.0, 1.1)));
    set!(
        s.hp_hz,
        num("Filter_HiPassFrequency").map(|v| v.clamp(10.0, 20_000.0))
    );
    set!(
        s.key_track,
        num("Filter_Tracking").map(|v| v.clamp(0.0, 1.0))
    );
    for i in 0..2 {
        let n = i + 1;
        set!(
            s.filter_src[i],
            pick(&format!("Filter_ModSource{n}"), SOURCES.len())
        );
        set!(
            s.filter_amt[i],
            num(&format!("Filter_ModAmount{n}")).map(|v| v.clamp(-1.0, 1.0))
        );
    }
    for (e, env) in [(1, &mut s.env1), (2, &mut s.env2)] {
        for (k, part) in ["Attack", "Decay", "Sustain", "Release"].iter().enumerate() {
            if let Some(v) = num(&format!("Envelope{e}_{part}")) {
                env[k] = if k == 2 { v.clamp(0.0, 1.0) } else { ms(v) };
            }
        }
    }
    set!(
        s.env2_cycling,
        num("Global_Envelope2Mode").map(|v| v >= 0.5)
    );
    set!(
        s.cycle_hz,
        num("CyclingEnvelope_Rate").map(|v| v.clamp(0.17, 1_700.0))
    );
    set!(
        s.lfo_wave,
        num("Lfo_Shape").map(|v| (v.round().max(0.0) as usize).min(LFO_WAVES.len() - 1) as u8)
    );
    // Hz, or a time once around.
    let lfo_hz = match num("Lfo_Mode") {
        Some(m) if m.round() == 2.0 => num("Lfo_Time").map(|t| 1.0 / t.max(0.001)),
        _ => num("Lfo_Rate"),
    };
    set!(s.lfo_hz, lfo_hz.map(|v| v.clamp(0.17, 1_700.0)));
    set!(s.lfo_amount, num("Lfo_Amount").map(|v| v.clamp(0.0, 1.0)));
    set!(s.lfo_retrigger, flag("Lfo_Retrigger"));
    for i in 0..3 {
        let n = i + 1;
        set!(
            s.mod_src[i],
            pick(&format!("ModulationMatrix_Source{n}"), SOURCES.len())
        );
        set!(
            s.mod_dst[i],
            pick(&format!("ModulationMatrix_Target{n}"), TARGETS.len())
        );
        set!(
            s.mod_amt[i],
            num(&format!("ModulationMatrix_Amount{n}")).map(|v| v.clamp(-1.0, 1.0))
        );
    }
    set!(s.mode, pick("Global_VoiceMode", 4));
    set!(s.voices, pick("Global_VoiceCount", VOICE_COUNTS.len()));
    // Each mode keeps its own depth; the one in use is the spread.
    let depth = ["Poly", "Mono", "Stereo", "Unison"][s.mode as usize % 4];
    set!(
        s.spread,
        num(&format!("Global_{depth}VoiceDepth")).map(|v| v.clamp(0.0, 1.0))
    );
    set!(s.drift, num("Global_DriftDepth").map(|v| v.clamp(0.0, 1.0)));
    set!(
        s.glide_ms,
        num("Global_Glide").map(|v| (v * 1000.0).clamp(0.0, 2_000.0))
    );
    set!(
        s.vel_volume,
        num("Global_VolVelMod").map(|v| v.clamp(0.0, 1.0))
    );
    set!(s.volume_db, num("Global_Volume").map(db));
    set!(
        s.transpose,
        num("Global_Transpose").map(|v| v.round().clamp(-48.0, 48.0))
    );
    s
}

/// Live's Analog (saved as `UltraAnalog`). Names are from its parameter
/// list; Live keeps most values as 0..1 positions, and the curves from
/// those onto times, cutoffs and levels here are guesses until checked on
/// a real set. Chain 1's "To F2" counts only while filter 2 and amp 2 are
/// on. Not carried over: envelope loop modes, free run and legato, the
/// filters' Q modulation, synced LFO rates, LFO delay and fade-in, the
/// keyboard's stretch, error and priority, and the bend range.
fn analog(d: Node) -> crate::analog::AnalogSettings {
    use crate::analog::{AnalogSettings, FILTERS, LFO_WAVES, VOICE_COUNTS, WAVES};
    let num = |p: &str| number(d, &format!("{p}/Manual")).map(|v| v as f32);
    let flag = |p: &str| value(d, &format!("{p}/Manual")).map(|v| v == "true");
    // A choice, automatable (under Manual) or plain.
    let pick = |p: &str, len: usize| {
        num(p)
            .or_else(|| number(d, p).map(|v| v as f32))
            .map(|v| (v.round().max(0.0) as usize).min(len - 1) as u8)
    };
    // A 0..1 position as dB, `at` being where 0 dB sits.
    let level = |v: f32, at: f32| {
        if v <= 0.001 {
            -70.0
        } else {
            (40.0 * (v / at).log10()).clamp(-70.0, 6.0)
        }
    };
    // A 0..1 position on a log scale from `lo` to `hi`.
    let curve = |v: f32, lo: f32, hi: f32| lo * (hi / lo).powf(v.clamp(0.0, 1.0));
    let unit = |v: f32| v.clamp(0.0, 1.0);
    let both = |v: f32| v.clamp(-1.0, 1.0);
    let mut s = AnalogSettings::default();
    macro_rules! set {
        ($f:expr, $v:expr) => {
            if let Some(v) = $v {
                $f = v;
            }
        };
    }
    for (i, c) in s.chains.iter_mut().enumerate() {
        let n = |p: &str| num(&format!("SignalChain{}/{p}", i + 1));
        let f = |p: &str| flag(&format!("SignalChain{}/{p}", i + 1));
        let k = |p: &str, len| pick(&format!("SignalChain{}/{p}", i + 1), len);
        set!(c.osc_on, f("OscillatorToggle"));
        set!(c.wave, k("OscillatorWaveShape", WAVES.len()));
        set!(
            c.octave,
            n("OscillatorOct").map(|v| v.round().clamp(-3.0, 3.0) as i8)
        );
        set!(
            c.semi,
            n("OscillatorSemi").map(|v| v.round().clamp(-12.0, 12.0) as i8)
        );
        set!(
            c.detune,
            n("OscillatorDetune").map(|v| ((v - 0.5) * 200.0).clamp(-100.0, 100.0))
        );
        set!(c.pulse_width, n("OscillatorPulseWidth").map(unit));
        set!(c.sub, n("OscillatorSubAmount").map(unit));
        set!(c.osc_db, n("OscillatorLevel").map(|v| level(v, 0.8062)));
        set!(c.balance, n("OscillatorBalance").map(unit));
        set!(
            c.pitch_env,
            n("OscillatorEnvAmount").map(|v| both(v) * 12.0)
        );
        set!(
            c.pitch_env_ms,
            n("OscillatorEnvTime").map(|v| curve(v, 1.0, 5_000.0))
        );
        set!(c.lfo_pitch, n("OscillatorLFOModPitch").map(both));
        set!(c.lfo_pw, n("OscillatorLFOModPW").map(both));
        set!(c.filter_on, f("FilterToggle"));
        set!(c.filter, k("FilterType", FILTERS.len()));
        set!(
            c.cutoff,
            n("FilterCutoffFrequency").map(|v| curve(v, 30.0, 18_000.0))
        );
        set!(c.resonance, n("FilterQFactor").map(unit));
        set!(
            c.drive,
            n("FilterDrive").map(|v| if v >= 0.5 { 0.5 } else { 0.0 })
        );
        set!(c.env_cutoff, n("FilterEnvCutoffMod").map(both));
        set!(c.key_cutoff, n("FilterKbdCutoffMod").map(both));
        set!(c.lfo_cutoff, n("FilterLFOCutoffMod").map(both));
        set!(c.amp_on, f("AmplifierToggle"));
        set!(c.amp_db, n("AmplifierLevel").map(|v| level(v, 0.474_312)));
        set!(c.pan, n("AmplifierPan").map(|v| both((v - 0.5) * 2.0)));
        set!(c.lfo_amp, n("AmplifierLFOAmpMod").map(both));
        set!(c.lfo_pan, n("AmplifierLFOPanMod").map(both));
        // Envelope 0 shapes the filter, 1 the amp.
        for (e, env) in [&mut c.filter_env, &mut c.amp_env].into_iter().enumerate() {
            let t = |p: &str| n(&format!("Envelope.{e}/{p}"));
            set!(env[0], t("AttackTime").map(|v| curve(v, 0.5, 20_000.0)));
            set!(env[1], t("DecayTime").map(|v| curve(v, 1.0, 60_000.0)));
            set!(env[2], t("SustainLevel").map(unit));
            set!(env[3], t("ReleaseTime").map(|v| curve(v, 1.0, 60_000.0)));
        }
        set!(c.lfo_on, f("LFOToggle"));
        set!(c.lfo_wave, k("LFOWaveShape", LFO_WAVES.len()));
        set!(c.lfo_hz, n("LFOSpeed").map(|v| curve(v, 0.01, 30.0)));
    }
    let f2_live = s.chains[1].filter_on && s.chains[1].amp_on;
    set!(
        s.f1_to_f2,
        num("SignalChain1/FilterToFilter2").map(|v| v >= 0.5 && f2_live)
    );
    set!(s.f2_follows, flag("SignalChain2/FilterSlave"));
    set!(s.noise_on, flag("NoiseToggle"));
    set!(s.noise_db, num("NoiseLevel").map(|v| level(v, 0.8062)));
    set!(s.noise_color, num("NoiseColor").map(unit));
    set!(s.noise_balance, num("NoiseBalance").map(unit));
    // An index into the same counts as ours (its default 3, six voices).
    set!(s.voices, pick("Polyphony", VOICE_COUNTS.len()));
    if flag("PortamentoToggle") == Some(true) {
        set!(
            s.glide_ms,
            num("PortamentoTime").map(|v| curve(v, 1.0, 2_000.0))
        );
    } else {
        s.glide_ms = 0.0;
    }
    set!(s.unison, flag("KeyboardUnisonToggle"));
    set!(
        s.unison_cents,
        num("KeyboardDetune").map(|v| unit(v) * 50.0)
    );
    set!(s.vibrato, flag("VibratoToggle"));
    set!(
        s.vibrato_cents,
        num("VibratoAmount").map(|v| unit(v) * 100.0)
    );
    set!(
        s.vibrato_hz,
        num("VibratoSpeed").map(|v| curve(v, 0.5, 15.0))
    );
    set!(
        s.octave,
        num("Octave").map(|v| v.round().clamp(-3.0, 3.0) as i8)
    );
    set!(
        s.transpose,
        num("Transpose").map(|v| v.round().clamp(-12.0, 12.0))
    );
    // Live's default volume plays at our default level.
    set!(
        s.volume_db,
        num("Volume").map(|v| (level(v, 0.704_789) - 6.0).clamp(-36.0, 6.0))
    );
    s
}

fn wavetable(d: Node) -> crate::wavetable::WavetableSettings {
    use crate::wavetable::{table_for, WavetableSettings};
    let num = |p: &str| number(d, &format!("{p}/Manual")).map(|v| v as f32);
    let flag = |p: &str| value(d, &format!("{p}/Manual")).map(|v| v == "true");
    let mut w = WavetableSettings::default();
    for (k, o) in w.osc.iter_mut().enumerate() {
        let n = k + 1;
        let osc = format!("Voice_Oscillator{n}");
        if let Some(on) = flag(&format!("{osc}_On")) {
            o.on = on;
        }
        // The wavetable's name and category: Live keeps them in the
        // oscillator's sprite fields (a name, a browser URI, or a user
        // sample's file).
        let words: Vec<&str> = d
            .descendants()
            .filter(|e| {
                let t = e.tag_name().name();
                t.contains("Sprite") && t.ends_with(&n.to_string())
            })
            .flat_map(|e| e.descendants())
            .filter_map(|e| e.attribute("Value"))
            .collect();
        o.table = table_for(&words.join(" "), o.table as usize) as u16;
        if let Some(v) = num(&format!("{osc}_Wavetables_WavePosition")) {
            o.position = fraction(v);
        }
        if let Some(v) = num(&format!("{osc}_Pitch_Transpose")) {
            o.transpose = v.round().clamp(-48.0, 48.0);
        }
        if let Some(v) = num(&format!("{osc}_Pitch_Detune")) {
            // Semitones in some sets, cents in others.
            o.detune = if v.abs() <= 1.0 { v * 100.0 } else { v }.clamp(-50.0, 50.0);
        }
        if let Some(v) = num(&format!("{osc}_Gain")) {
            o.gain = v.clamp(0.0, 1.0);
        }
    }
    if let Some(on) = flag("Voice_SubOscillator_On") {
        w.sub_on = on;
    }
    if let Some(v) = num("Voice_SubOscillator_Gain") {
        w.sub_gain = v.clamp(0.0, 1.0);
    }
    if let Some(v) = num("Voice_SubOscillator_Octave") {
        w.sub_octave = (v.round().abs() >= 2.0) as u8;
    }
    if let Some(on) = flag("Voice_Filter1_On") {
        w.filter = on;
    }
    if let Some(v) = num("Voice_Filter1_Type") {
        // Live: low, high, band, notch, morph; the last two play low-pass.
        w.filter_type = match v.round() as i32 {
            1 => 1,
            2 => 2,
            _ => 0,
        };
    }
    if let Some(v) = num("Voice_Filter1_Frequency") {
        w.cutoff = v.clamp(30.0, 20_000.0);
    }
    if let Some(v) = num("Voice_Filter1_Resonance") {
        w.resonance = fraction(v);
    }
    let env = "Voice_Modulators_AmpEnvelope";
    if let Some(v) = num(&format!("{env}_Times_Attack")) {
        w.attack_ms = v.clamp(0.1, 20_000.0);
    }
    if let Some(v) = num(&format!("{env}_Times_Decay")) {
        w.decay_ms = v.clamp(1.0, 60_000.0);
    }
    if let Some(v) = num(&format!("{env}_Sustain")) {
        w.sustain = fraction(v);
    }
    if let Some(v) = num(&format!("{env}_Times_Release")) {
        w.release_ms = v.clamp(1.0, 60_000.0);
    }
    // Unison: none (mode 0) is one voice.
    if num("Voice_Unison_Mode").is_some_and(|m| m >= 1.0) {
        w.unison = num("Voice_Unison_VoiceCount")
            .unwrap_or(4.0)
            .round()
            .clamp(2.0, crate::wavetable::MAX_UNISON as f32) as u8;
        if let Some(v) = num("Voice_Unison_Amount") {
            w.unison_amount = fraction(v);
        }
    }
    if let Some(v) = num("Volume") {
        // A gain in some sets, dB in others.
        w.volume_db = if (0.0..=1.5).contains(&v) {
            20.0 * v.max(1e-4).log10()
        } else {
            v
        }
        .clamp(-36.0, 12.0);
    }
    w
}

/// A fraction that a set keeps as 0..1 or as a percentage.
fn fraction(v: f32) -> f32 {
    if v > 1.0 { v / 100.0 } else { v }.clamp(0.0, 1.0)
}

/// The built-in sound that stands in for a MIDI track's instrument.
fn stand_in(track: &str, devices: Option<Node>) -> Sound {
    let mut names = track.to_lowercase();
    for d in devices
        .iter()
        .flat_map(|d| d.children().filter(Node::is_element))
    {
        if d.has_tag_name("DrumGroupDevice") {
            return Sound::Drums("Analog");
        }
        names.push(' ');
        names.push_str(&device(d).name.to_lowercase());
    }
    if ["drum", "kit", "808", "909", "606", "beat"]
        .iter()
        .any(|w| names.contains(w))
    {
        Sound::Drums("Analog")
    } else if names.contains("bass") {
        Sound::Bass
    } else if [
        "pad",
        "pigments",
        "stage",
        "piano",
        "keys",
        "chord",
        "strings",
        "wavetable",
    ]
    .iter()
    .any(|w| names.contains(w))
    {
        Sound::Pad
    } else {
        Sound::Lead
    }
}

/// A Drum Rack's pads: each one's note, and the first Simpler in it with
/// its sample and settings.
fn kit(rack: Node, folder: &Path) -> Kit {
    let pads = at(rack, "Branches")
        .into_iter()
        .flat_map(|b| b.children().filter(|n| n.has_tag_name("DrumBranch")))
        .filter_map(|b| pad(b, folder))
        .collect();
    Kit { pads }
}

fn pad(branch: Node, folder: &Path) -> Option<Pad> {
    // Live keeps the note as 128 minus it.
    let note = 128
        - value(branch, "BranchInfo/ReceivingNote")?
            .parse::<i32>()
            .ok()?;
    let note = u8::try_from(note).ok().filter(|n| *n < 128)?;
    let simpler = branch
        .descendants()
        .find(|n| n.has_tag_name("OriginalSimpler"))?;
    let part = simpler
        .descendants()
        .find(|n| n.has_tag_name("MultiSamplePart"))?;
    let sample = at(part, "SampleRef")?;
    let file_rate = number(sample, "DefaultSampleRate").filter(|r| *r > 0.0);
    let seconds = |name: &str| Some(number(part, name)? / file_rate?);
    // The pad's fader and those of any rack inside it.
    let mixers: Vec<Node> = branch
        .descendants()
        .filter(|n| n.has_tag_name("MixerDevice"))
        .collect();
    let db = number(simpler, "VolumeAndPan/Volume/Manual").unwrap_or(0.0);
    let gain = mixers
        .iter()
        .filter_map(|m| number(*m, "Volume/Manual"))
        .fold(10f64.powf(db / 20.0), |g, v| g * v);
    let pan = mixers
        .iter()
        .filter_map(|m| number(*m, "Panorama/Manual"))
        .fold(
            number(simpler, "VolumeAndPan/Panorama/Manual").unwrap_or(0.0),
            |p, v| p + v,
        );
    let heard = mixers
        .iter()
        .all(|m| value(*m, "Speaker/Manual") != Some("false"));
    Some(Pad {
        note,
        name: value(branch, "Name/EffectiveName")
            .unwrap_or("Pad")
            .to_string(),
        path: sample_path(at(sample, "FileRef")?, folder),
        gain: gain as f32,
        pan: pan.clamp(-1.0, 1.0) as f32,
        transpose: (number(simpler, "Pitch/TransposeKey/Manual").unwrap_or(0.0)
            + number(simpler, "Pitch/TransposeFine/Manual").unwrap_or(0.0) / 100.0)
            as f32,
        velocity: number(simpler, "VolumeAndPan/VolumeVelScale/Manual")
            .unwrap_or(0.35)
            .clamp(0.0, 1.0) as f32,
        choke: number(branch, "BranchInfo/ChokeGroup").unwrap_or(0.0) as u8,
        start: seconds("SampleStart").unwrap_or(0.0),
        end: seconds("SampleEnd").filter(|e| *e > 0.0),
        on: on(simpler) && heard,
        sample: None,
    })
}

/// A rack's chains (each with its devices, mixer and zones) and macros.
/// A Drum Rack's pads are left for `load_kits`. Live's names for the
/// zones are read from its sets, not yet confirmed against every version.
fn rack(d: Node, kind: crate::rack::Kind) -> crate::rack::RackSettings {
    use crate::rack::{Branch, Kind, RackSettings, MACROS};
    let mut r = RackSettings::new(kind);
    for (i, m) in r.macros.iter_mut().enumerate().take(MACROS) {
        if let Some(v) = number(d, &format!("MacroControls.{i}/Manual")) {
            m.value = (v / 127.0).clamp(0.0, 1.0) as f32;
        }
        if let Some(n) = value(d, &format!("MacroDisplayNames.{i}")).filter(|n| !n.is_empty()) {
            m.name = n.to_string();
        }
    }
    if kind == Kind::Drum {
        return r;
    }
    let branches = child(d, "Branches")
        .map(|b| b.children().filter(Node::is_element).collect::<Vec<_>>())
        .unwrap_or_default();
    for b in branches.into_iter().take(crate::rack::MAX_BRANCHES) {
        let chain = [
            "MidiToAudioDeviceChain",
            "AudioToAudioDeviceChain",
            "MidiToMidiDeviceChain",
        ]
        .iter()
        .find_map(|c| at(b, &format!("DeviceChain/{c}/Devices")));
        let branch = r.branches.len();
        let mut list: Vec<DeviceInfo> = Vec::new();
        for n in chain
            .into_iter()
            .flat_map(|c| c.children().filter(Node::is_element))
        {
            let found = devices(n);
            // Live keeps a macro's mappings on the settings it turns; a
            // device read as one of ours learns which of its settings.
            if let [info] = &found[..] {
                for (m, target) in macro_targets(n, info, branch, list.len()) {
                    if let Some(mac) = r.macros.get_mut(m) {
                        mac.targets.push(target);
                    }
                }
            }
            list.extend(found);
        }
        let devices = list;
        let mixer = child(b, "MixerDevice");
        let mix = |p: &str| mixer.and_then(|m| number(m, &format!("{p}/Manual")));
        let zone = |p: &str, lo: u8, hi: u8| {
            let n = |e: &str| {
                number(b, &format!("ZoneSettings/{p}/{e}")).map(|v| v.clamp(0.0, 127.0) as u8)
            };
            (n("Min").unwrap_or(lo), n("Max").unwrap_or(hi))
        };
        r.branches.push(Branch {
            name: value(b, "Name/EffectiveName")
                .or_else(|| value(b, "Name"))
                .filter(|n| !n.is_empty())
                .unwrap_or("Chain")
                .to_string(),
            devices,
            volume_db: mix("Volume").map_or(0.0, |v| (20.0 * v.max(1e-6).log10()) as f32),
            pan: mix("Panorama").unwrap_or(0.0).clamp(-1.0, 1.0) as f32,
            on: mixer.is_none_or(|m| value(m, "Speaker/Manual") != Some("false")),
            keys: zone("KeyRange", 0, 127),
            velocities: zone("VelocityRange", 1, 127),
            ..Default::default()
        });
    }
    r
}

/// The settings of the device at `d` (read as `info`) that a macro of the
/// rack around it turns, with the macro's number. Live marks such a
/// setting with a `KeyMidi` on channel 16 whose controller is the macro,
/// and keeps the macro's range on it (`MidiControllerRange`, in the
/// setting's own units). Which of our settings it is shows by reading the
/// device again with that setting moved; the range's ends are read the
/// same way, so they land in our units.
fn macro_targets(
    d: Node,
    info: &DeviceInfo,
    branch: usize,
    device: usize,
) -> Vec<(usize, crate::rack::Target)> {
    let Some(settings) = info.builtin.as_ref() else {
        return Vec::new();
    };
    let before: Vec<f32> = settings.params().iter().map(|p| p.value).collect();
    let mut out = Vec::new();
    for key in d.descendants().filter(|n| n.has_tag_name("KeyMidi")) {
        if number(key, "Channel") != Some(16.0) {
            continue;
        }
        let Some(m) = number(key, "NoteOrController").filter(|m| (0.0..8.0).contains(m)) else {
            continue;
        };
        let Some(setting) = key.parent() else {
            continue;
        };
        // One that belongs to a rack further in is that rack's.
        if setting
            .ancestors()
            .take_while(|a| *a != d)
            .any(|a| a.has_tag_name("Branches"))
        {
            continue;
        }
        let range = |e: &str| number(setting, &format!("MidiControllerRange/{e}"));
        let (Some(lo), Some(hi)) = (range("Min"), range("Max")) else {
            continue;
        };
        let (Ok(branch), Ok(device)) = (u8::try_from(branch), u8::try_from(device)) else {
            continue;
        };
        // The device's own on switch.
        if setting.has_tag_name("On") && setting.parent() == Some(d) {
            out.push((
                m as usize,
                crate::rack::Target {
                    branch,
                    device,
                    param: crate::rack::ON as u16,
                    low: (lo > 0.5) as u8 as f32,
                    high: (hi > 0.5) as u8 as f32,
                },
            ));
            continue;
        }
        let Some(manual) = child(setting, "Manual") else {
            continue;
        };
        let current = attr(manual, "Value").unwrap_or(lo);
        let moved = |v: f64| reread(d, manual, v);
        // Which setting: the first that moves with it.
        let probe = if (current - hi).abs() > 1e-9 { hi } else { lo };
        let Some(after) = moved(probe) else { continue };
        let Some(param) =
            (0..before.len().min(after.len())).find(|&i| (before[i] - after[i]).abs() > 1e-6)
        else {
            continue;
        };
        let at = |v: f64| moved(v).and_then(|x| x.get(param).copied());
        let (Some(low), Some(high)) = (at(lo), at(hi)) else {
            continue;
        };
        out.push((
            m as usize,
            crate::rack::Target {
                branch,
                device,
                param: param as u16,
                low,
                high,
            },
        ));
    }
    out
}

/// The settings of the device at `d` read again with the `Manual` at
/// `manual` set to `v`.
fn reread(d: Node, manual: Node, v: f64) -> Option<Vec<f32>> {
    let text = d.document().input_text();
    let (dr, mr) = (d.range(), manual.range());
    let piece = &text[dr.clone()];
    let at = mr.start.checked_sub(dr.start)?;
    let end = mr.end.checked_sub(dr.start)?;
    let edited = format!("{}<Manual Value=\"{v}\" />{}", &piece[..at], &piece[end..]);
    let doc = Document::parse_with_options(
        &edited,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            nodes_limit: u32::MAX,
            ..Default::default()
        },
    )
    .ok()?;
    let info = device(doc.root_element());
    Some(info.builtin?.params().iter().map(|p| p.value).collect())
}

/// A Simpler's sample and settings; decoded later by `load_simplers`.
/// Live's parameter names here are read from its sets, not yet confirmed
/// against every version; a missing one keeps the default.
/// A Max for Live device's patch name ("DS Kick" for `DS Kick.amxd`).
fn mx_patch(d: Node) -> Option<String> {
    let slot = child(d, "PatchSlot")?;
    slot.descendants()
        .filter_map(|n| n.attribute("Value"))
        .find(|v| v.to_ascii_lowercase().ends_with(".amxd"))
        .and_then(|v| {
            Path::new(&v.replace('\\', "/"))
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
        })
}

/// A Max for Live parameter's name and where it sits in its range (0..1).
fn mx_params(d: Node) -> Vec<(String, f32)> {
    let Some(list) = at(d, "ParameterList/ParameterList") else {
        return Vec::new();
    };
    list.children()
        .filter(Node::is_element)
        .filter_map(|p| {
            let name = value(p, "Name")?.to_string();
            let v = number(p, "Timeable/Manual")?;
            let (lo, hi) = (number(p, "MinValue")?, number(p, "MaxValue")?);
            let share = if hi > lo { (v - lo) / (hi - lo) } else { 0.0 };
            Some((name, share.clamp(0.0, 1.0) as f32))
        })
        .collect()
}

/// One of Live's DS drum synths (a Max for Live device named "DS Kick",
/// "DS Snare" …) on our drum synth, its knobs matched by name. Other Max
/// for Live instruments have no match.
fn ds(d: Node) -> Option<crate::drum_synth::DrumSynthSettings> {
    let name = mx_patch(d)?;
    let rest = name.strip_prefix("DS ")?.to_ascii_lowercase();
    let kind = [
        ("kick", 0),
        ("snare", 1),
        ("clap", 2),
        ("hh", 3),
        ("hat", 3),
        ("cymbal", 4),
        ("tom", 5),
        ("fm", 6),
        ("clang", 7),
        ("sub", 8),
    ]
    .iter()
    .find(|(w, _)| rest.starts_with(w))?
    .1;
    Some(crate::drum_synth::DrumSynthSettings::from_ds(
        kind,
        &mx_params(d),
    ))
}

/// Live's Impulse: eight sample slots on the white keys C3 to C4, opened
/// as a Drum Rack with a one-shot Simpler on each pad (its tune, start,
/// decay, low-pass, saturation, pan and level). Impulse's stretch,
/// filter types other than low-pass and its random and velocity
/// amounts aren't carried over.
fn impulse(d: Node) -> crate::rack::RackSettings {
    use crate::devices::Settings;
    use crate::rack::{Branch, Kind, RackSettings};
    use crate::simpler::SimplerSettings;
    const KEYS: [u8; 8] = [60, 62, 64, 65, 67, 69, 71, 72];
    let num = |p: &str| number(d, &format!("{p}/Manual")).map(|v| v as f32);
    let flag = |p: &str| value(d, &format!("{p}/Manual")) == Some("true");
    // Each slot's sample: under an element named for its slot (".3"),
    // else in the order they come.
    let mut files: [Option<PathBuf>; 8] = Default::default();
    let refs: Vec<Node> = d
        .descendants()
        .filter(|n| n.has_tag_name("SampleRef"))
        .collect();
    for (k, r) in refs.iter().enumerate() {
        let slot = r
            .ancestors()
            .take_while(|a| *a != d)
            .find_map(|a| {
                let t = a.tag_name().name();
                let (_, n) = t.rsplit_once('.')?;
                n.parse::<usize>().ok()
            })
            .unwrap_or(k);
        if let (Some(file), Some(place)) = (child(*r, "FileRef"), files.get_mut(slot)) {
            *place = Some(FOLDER.with(|f| sample_path(file, &f.borrow())));
        }
    }
    let global_db = num("GlobalVolume").unwrap_or(0.0);
    let global_pitch = num("GlobalPitch").unwrap_or(0.0);
    let mut rack = RackSettings::new(Kind::Drum);
    for (i, file) in files.into_iter().enumerate() {
        let Some(path) = file else { continue };
        let n = |p: &str| num(&format!("{p}.{i}"));
        let tune = n("StartTune").unwrap_or(0.0) + global_pitch;
        let decay = n("DecayDecay").unwrap_or(2_000.0).clamp(5.0, 60_000.0);
        let gate = flag(&format!("DecayDecayType.{i}"));
        let simpler = SimplerSettings {
            path: Some(path.clone()),
            // Trigger plays out its decay; Gate decays from the note-off.
            mode: if gate { 0 } else { 1 },
            root: 60,
            start: (n("StartStart").unwrap_or(0.0) / 100.0).clamp(0.0, 1.0),
            attack_ms: 0.1,
            decay_ms: if gate { 60_000.0 } else { decay },
            sustain: if gate { 1.0 } else { 0.0 },
            release_ms: if gate { decay } else { 50.0 },
            transpose: tune.round().clamp(-48.0, 48.0),
            detune: ((tune - tune.round()) * 100.0).clamp(-50.0, 50.0),
            volume_db: (n("VolumeVolume").unwrap_or(0.0) + global_db).clamp(-36.0, 12.0),
            velocity: 0.35,
            filter: flag(&format!("FilterOn.{i}")),
            cutoff: n("FilterFreq").unwrap_or(18_500.0).clamp(30.0, 20_000.0),
            resonance: ((n("FilterQ").unwrap_or(0.7) - 0.3) / 9.7).clamp(0.0, 1.0),
            ..Default::default()
        };
        let mut devices = vec![DeviceInfo {
            name: "Simpler".into(),
            kind: "Built-in".into(),
            on: true,
            plugin: None,
            builtin: Some(Settings::Simpler(simpler)),
        }];
        if flag(&format!("DecaySatOn.{i}")) {
            devices.push(DeviceInfo {
                name: "Saturator".into(),
                kind: "Built-in".into(),
                on: true,
                plugin: None,
                builtin: Some(Settings::Saturator(crate::saturator::SaturatorSettings {
                    drive_db: n("DecayDrive").unwrap_or(0.0).clamp(0.0, 36.0),
                    ..Default::default()
                })),
            });
        }
        rack.branches.push(Branch {
            name: path.file_stem().map_or_else(
                || format!("Slot {}", i + 1),
                |s| s.to_string_lossy().to_string(),
            ),
            devices,
            pan: n("VolumePan").unwrap_or(0.0).clamp(-1.0, 1.0),
            on: !flag(&format!("VolumeMute.{i}")),
            note: KEYS[i],
            play: 60,
            ..Default::default()
        });
    }
    rack
}

/// Live's Drum Sampler (saved as `DrumCell`). Its parameter names aren't
/// published: each is found by a few likely names (Live's Max for Live
/// names for it), and read through its own range where the unit is
/// unclear. A guess until checked on a real set.
fn drum_cell(d: Node) -> crate::drum_sampler::DrumSamplerSettings {
    // A parameter's range (MIDI mapping's min and max), when it has one.
    type Range = Option<(f32, f32)>;
    use crate::drum_sampler::{DrumSamplerSettings, EFFECTS};
    let norm = |t: &str| -> String {
        t.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    // Every parameter: its name, value and range.
    let params: Vec<(String, f32, Range)> = d
        .descendants()
        .filter_map(|e| {
            let v = number(e, "Manual").or_else(|| match value(e, "Manual")? {
                "true" => Some(1.0),
                "false" => Some(0.0),
                _ => None,
            })? as f32;
            let range = at(e, "MidiControllerRange")
                .and_then(|r| Some((number(r, "Min")? as f32, number(r, "Max")? as f32)));
            Some((norm(e.tag_name().name()), v, range))
        })
        .collect();
    // A whole name first, then one that ends with it; a name starting
    // with `=` only whole.
    let get = |names: &[&str]| -> Option<(f32, Range)> {
        let whole = names.iter().find_map(|n| {
            let n = norm(n);
            params.iter().find(|p| p.0 == n)
        });
        whole
            .or_else(|| {
                names.iter().filter(|n| !n.starts_with('=')).find_map(|n| {
                    let n = norm(n);
                    params.iter().find(|p| p.0.ends_with(&n))
                })
            })
            .map(|p| (p.1, p.2))
    };
    let share = |p: (f32, Range)| match p.1 {
        Some((lo, hi)) if hi > lo => ((p.0 - lo) / (hi - lo)).clamp(0.0, 1.0),
        _ => p.0.clamp(0.0, 1.0),
    };
    // Times: seconds if the range stops under a minute, else ms.
    let ms = |p: (f32, Range)| match p.1 {
        Some((_, hi)) if hi <= 60.0 => p.0 * 1000.0,
        _ => p.0,
    };
    // Gains: plain levels if the range stops under 4, else dB.
    let db = |p: (f32, Range)| match p.1 {
        Some((_, hi)) if hi <= 4.0 => 20.0 * p.0.max(1e-6).log10(),
        _ => p.0,
    };
    let mut s = DrumSamplerSettings::default();
    if let Some(file) = at(d, "UserSample/Value/SampleRef/FileRef") {
        s.path = Some(FOLDER.with(|f| sample_path(file, &f.borrow())));
    }
    if let Some(p) = get(&["Voice_SampleStart", "SampleStart", "=start"]) {
        s.start = share(p);
    }
    if let Some(p) = get(&["Voice_SampleLength", "SampleLength", "=length"]) {
        s.length = share(p);
    }
    if let Some((v, _)) = get(&["Voice_Transpose", "=transpose"]) {
        s.transpose = v.round().clamp(-48.0, 48.0);
    }
    if let Some((v, _)) = get(&["Voice_Detune", "=detune"]) {
        s.detune = if v.abs() <= 1.0 { v * 100.0 } else { v }.clamp(-50.0, 50.0);
    }
    if let Some(p) = get(&["Voice_Gain", "=gain", "=volume"]) {
        s.gain_db = db(p).clamp(-36.0, 12.0);
    }
    if let Some(p) = get(&[
        "Voice_Envelope_Attack",
        "EnvelopeAttack",
        "AmpAttack",
        "=attack",
    ]) {
        s.attack_ms = ms(p).clamp(0.1, 2_000.0);
    }
    if let Some(p) = get(&["Voice_Envelope_Hold", "EnvelopeHold", "AmpHold", "=hold"]) {
        s.hold_ms = ms(p).clamp(0.0, 2_000.0);
    }
    if let Some(p) = get(&[
        "Voice_Envelope_Decay",
        "EnvelopeDecay",
        "AmpDecay",
        "=decay",
    ]) {
        s.decay_ms = ms(p).clamp(5.0, 20_000.0);
    }
    if let Some((v, _)) = get(&["Voice_Envelope_Mode", "envtype", "envelopemode"]) {
        s.envelope = (v >= 0.5) as u8;
    }
    if let Some((v, _)) = get(&["Voice_Filter_On", "filteron", "=filter"]) {
        s.filter = v >= 0.5;
    }
    if let Some((v, _)) = get(&["Voice_Filter_Type", "filtertype"]) {
        s.filter_type = (v.round().max(0.0) as u8).min(2);
    }
    if let Some((v, _)) = get(&["Voice_Filter_Frequency", "cutoff", "filterfrequency"]) {
        s.cutoff = v.clamp(30.0, 20_000.0);
    }
    if let Some(p) = get(&["Voice_Filter_Resonance", "resonance", "=res"]) {
        s.resonance = share(p);
    }
    if let Some((v, _)) = get(&["Voice_PlaybackEffect_Type", "fxtype", "effecttype"]) {
        // Live's list leads with Stretch, which has no match here: Off.
        let live = v.round().max(0.0) as usize;
        s.effect = match live {
            0 => 0,
            n => (n.min(EFFECTS.len() - 1)) as u8,
        };
    }
    // The effect's two knobs, by the effect's own names.
    let knobs: [&[&str]; 2] = match s.effect {
        1 => [&["looplength"], &["loopoffset"]],
        2 => [&["=pitchenv", "pitchenvamount"], &["pitchenvdecay"]],
        3 => [&["=punch", "punchamount"], &["punchrelease"]],
        4 => [&["eightbitrate"], &["eightbitdecay"]],
        5 => [&["=fm", "fmamount"], &["fmfreq"]],
        6 => [&["=rm", "ringmod"], &["rmfreq"]],
        7 => [&["=subosc", "subamount"], &["suboscfreq"]],
        8 => [&["=noise", "noiseamount"], &["noisecolor"]],
        _ => [&[], &[]],
    };
    if let Some(p) = get(knobs[0]) {
        s.fx_a = share(p);
    }
    if let Some(p) = get(knobs[1]) {
        s.fx_b = share(p);
    }
    s
}

/// Live's Sampler: Simpler's settings (they share their names), and a
/// zone for each of its sample parts. Parts that share keys and
/// velocities but split the selector were Live's way to take turns, so
/// they play in turn here; so do zones of a Sampler that has Round Robin
/// on.
fn sampler(d: Node) -> crate::simpler::SimplerSettings {
    use crate::simpler::Zone;
    let mut s = simpler(d).unwrap_or_default();
    s.path = None;
    s.sample = None;
    let range = |part: Node, p: &str, or: [u8; 2]| -> [u8; 2] {
        let n = |k: &str| number(part, &format!("{p}/{k}")).map(|v| v.clamp(0.0, 127.0) as u8);
        match (n("Min"), n("Max")) {
            (Some(a), Some(b)) => [a.min(b), a.max(b)],
            _ => or,
        }
    };
    let mut selectors = Vec::new();
    for part in d
        .descendants()
        .filter(|n| n.has_tag_name("MultiSamplePart"))
    {
        let mut z = Zone::default();
        if let Some(file) = at(part, "SampleRef/FileRef") {
            z.path = Some(FOLDER.with(|f| sample_path(file, &f.borrow())));
        }
        if let Some(k) = number(part, "RootKey") {
            z.root = k.clamp(0.0, 127.0) as u8;
        }
        z.keys = range(part, "KeyRange", [0, 127]);
        z.velocities = range(part, "VelocityRange", [1, 127]);
        z.velocities[0] = z.velocities[0].max(1);
        selectors.push(range(part, "SelectorRange", [0, 127]));
        let len = number(part, "SampleRef/DefaultDuration").filter(|l| *l > 0.0);
        if let (Some(a), Some(b), Some(len)) =
            (number(part, "SampleStart"), number(part, "SampleEnd"), len)
        {
            z.start = (a / len).clamp(0.0, 1.0) as f32;
            z.end = (b / len).clamp(0.0, 1.0) as f32;
        }
        if let Some(lp) = at(part, "SustainLoop") {
            z.looping = number(lp, "Mode").unwrap_or(0.0) > 0.0;
            if let (Some(a), Some(len)) = (number(lp, "Start"), len) {
                z.loop_start = (a / len).clamp(0.0, 1.0) as f32;
            }
        }
        if let Some(v) = number(part, "Volume").filter(|v| *v > 0.0) {
            z.volume_db = (20.0 * v.log10()).clamp(-70.0, 24.0) as f32;
        }
        z.pan = number(part, "Panorama").unwrap_or(0.0).clamp(-1.0, 1.0) as f32;
        z.detune = number(part, "Detune").unwrap_or(0.0).clamp(-100.0, 100.0) as f32;
        s.zones.push(z);
    }
    // Round Robin on, by whatever name the set saves it.
    let on = d
        .descendants()
        .find(|n| n.tag_name().name().contains("RoundRobin"));
    let random = d.descendants().any(|n| {
        n.tag_name().name().contains("RoundRobin") && n.tag_name().name().contains("Random")
    });
    let flag = on.and_then(|n| {
        let v = n
            .attribute("Value")
            .or_else(|| at(n, "Manual").and_then(|m| m.attribute("Value")))?;
        Some(v == "true" || v.parse::<f32>().is_ok_and(|x| x > 0.0))
    });
    let split = (0..s.zones.len()).any(|i| {
        (0..i).any(|j| {
            let (a, b) = (&s.zones[i], &s.zones[j]);
            let meet = |x: [u8; 2], y: [u8; 2]| x[0] <= y[1] && y[0] <= x[1];
            meet(a.keys, b.keys)
                && meet(a.velocities, b.velocities)
                && !meet(selectors[i], selectors[j])
        })
    });
    if flag == Some(true) || split {
        s.round_robin = if random { 2 } else { 1 };
    }
    s
}

fn simpler(d: Node) -> Option<crate::simpler::SimplerSettings> {
    let mut s = crate::simpler::SimplerSettings::default();
    let num = |p: &str| number(d, &format!("{p}/Manual")).map(|v| v as f32);
    let part = d.descendants().find(|n| n.has_tag_name("MultiSamplePart"));
    if let Some(part) = part {
        if let Some(file) = at(part, "SampleRef/FileRef") {
            s.path = Some(FOLDER.with(|f| sample_path(file, &f.borrow())));
        }
        if let Some(k) = number(part, "RootKey") {
            s.root = k.clamp(0.0, 127.0) as u8;
        }
        // Start and end in frames of the file: shares of its length.
        if let (Some(a), Some(b), Some(len)) = (
            number(part, "SampleStart"),
            number(part, "SampleEnd"),
            number(part, "SampleRef/DefaultDuration").filter(|l| *l > 0.0),
        ) {
            s.start = (a / len).clamp(0.0, 1.0) as f32;
            s.end = (b / len).clamp(0.0, 1.0) as f32;
        }
        if let Some(lp) = at(part, "SustainLoop") {
            s.looping = number(lp, "Mode").unwrap_or(0.0) > 0.0;
            if let (Some(a), Some(len)) = (
                number(lp, "Start"),
                number(part, "SampleRef/DefaultDuration").filter(|l| *l > 0.0),
            ) {
                s.loop_start = (a / len).clamp(0.0, 1.0) as f32;
            }
        }
    }
    s.mode = match number(d, "Globals/PlaybackMode").or_else(|| number(d, "Player/PlaybackMode")) {
        Some(m) if m >= 1.0 => 1,
        _ => 0,
    };
    let env = "VolumeAndPan/Envelope";
    if let Some(v) = num(&format!("{env}/AttackTime")) {
        s.attack_ms = v;
    }
    if let Some(v) = num(&format!("{env}/DecayTime")) {
        s.decay_ms = v;
    }
    if let Some(v) = num(&format!("{env}/SustainLevel")) {
        s.sustain = v;
    }
    if let Some(v) = num(&format!("{env}/ReleaseTime")) {
        s.release_ms = v;
    }
    s.transpose = num("Pitch/TransposeKey").unwrap_or(0.0);
    s.detune = num("Pitch/TransposeFine").unwrap_or(0.0);
    s.volume_db = num("VolumeAndPan/Volume").unwrap_or(s.volume_db);
    s.velocity = num("VolumeAndPan/VolumeVelScale").unwrap_or(s.velocity);
    s.filter = value(d, "Filter/IsOn/Manual") == Some("true");
    let filter = "Filter/Slot/Value/SimplerFilter";
    if let Some(v) = num(&format!("{filter}/Freq")) {
        s.cutoff = v;
    }
    if let Some(v) = num(&format!("{filter}/Res")) {
        s.resonance = v.clamp(0.0, 1.0);
    }
    if let Some(v) = number(d, "Globals/NumVoices") {
        // Live's choices are 1, 2, 4 … 32 voices.
        s.voices = v.clamp(1.0, 32.0) as u8;
    }
    // Through `set`, so every value is in range.
    for (i, p) in s.params().iter().enumerate() {
        let v = p.value;
        s.set(i, v);
    }
    Some(s)
}

/// Decodes every Simpler's sample at `rate`, and reads every Amp's capture
/// and Cab's impulse response; returns the files not found.
pub fn load_simplers(tracks: &mut [Track], rate: f64) -> Vec<String> {
    let mut missing = Vec::new();
    for t in tracks.iter_mut() {
        simplers(&mut t.devices, rate, &mut missing);
    }
    missing
}

fn simplers(devices: &mut [DeviceInfo], rate: f64, missing: &mut Vec<String>) {
    for d in devices.iter_mut() {
        match d.builtin.as_mut() {
            Some(crate::devices::Settings::Simpler(s)) if s.sample.is_none() => {
                let Some(path) = s.path.clone() else {
                    continue;
                };
                match opendj_engine::sampler::Sample::load(&path, rate) {
                    Ok(x) => s.sample = Some(Arc::new(x)),
                    Err(_) => missing.push(path.display().to_string()),
                }
            }
            Some(crate::devices::Settings::DrumSampler(s)) if s.sample.is_none() => {
                let Some(path) = s.path.clone() else {
                    continue;
                };
                match opendj_engine::sampler::Sample::load(&path, rate) {
                    Ok(x) => s.sample = Some(Arc::new(x)),
                    Err(_) => missing.push(path.display().to_string()),
                }
            }
            // A Sampler's zones, each file once.
            Some(crate::devices::Settings::Sampler(s)) => {
                let mut loaded: Vec<(std::path::PathBuf, Arc<opendj_engine::sampler::Sample>)> =
                    Vec::new();
                for z in s.zones.iter_mut().filter(|z| z.sample.is_none()) {
                    let Some(path) = z.path.clone() else {
                        continue;
                    };
                    if let Some((_, x)) = loaded.iter().find(|(p, _)| *p == path) {
                        z.sample = Some(x.clone());
                        continue;
                    }
                    match opendj_engine::sampler::Sample::load(&path, rate) {
                        Ok(x) => {
                            let x = Arc::new(x);
                            z.sample = Some(x.clone());
                            loaded.push((path, x));
                        }
                        Err(_) => {
                            let name = path.display().to_string();
                            if !missing.contains(&name) {
                                missing.push(name);
                            }
                        }
                    }
                }
            }
            // Amps' captures and Cabs' impulse responses, the same way.
            Some(crate::devices::Settings::Amp(a)) => {
                if a.load().is_err() {
                    missing.extend(a.path.as_ref().map(|p| p.display().to_string()));
                }
            }
            Some(crate::devices::Settings::Cab(c)) => {
                if c.load().is_err() {
                    missing.extend(c.path.as_ref().map(|p| p.display().to_string()));
                }
            }
            Some(crate::devices::Settings::Rack(r)) => {
                for b in r.branches.iter_mut() {
                    simplers(&mut b.devices, rate, missing);
                }
            }
            _ => {}
        }
    }
}

/// Where a sample is on this computer: beside the set, where the set says,
/// or in an installed Live's Core Library (whatever its edition).
fn sample_path(file: Node, folder: &Path) -> PathBuf {
    let relative = value(file, "RelativePath").unwrap_or("");
    let absolute = PathBuf::from(value(file, "Path").unwrap_or(""));
    let mut candidates = vec![folder.join(relative), absolute.clone()];
    // Live's own files: its Core Library, or what's built into the app
    // (Hybrid Reverb's rooms), in whichever Live is installed.
    let inside = if value(file, "LivePackName") == Some("Core Library") {
        Some("Core Library")
    } else if value(file, "RelativePathType") == Some("7") {
        Some("Builtin")
    } else {
        None
    };
    if let Some(inside) = inside {
        if let Ok(apps) = std::fs::read_dir("/Applications") {
            for app in apps.flatten() {
                let n = app.file_name().to_string_lossy().to_string();
                if n.starts_with("Ableton Live") && n.ends_with(".app") {
                    candidates.push(
                        app.path()
                            .join("Contents/App-Resources")
                            .join(inside)
                            .join(relative),
                    );
                }
            }
        }
    }
    candidates
        .into_iter()
        .find(|p| !relative.is_empty() && p.is_file())
        .unwrap_or(absolute)
}

/// A room's name as Live lists it: "Hybrid_Early_Reflections_Wood Room"
/// is "Wood Room".
fn ir_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    stem.rsplit('_').next().unwrap_or(&stem).to_string()
}

/// Decodes every Hybrid Reverb's room at `rate`; returns those not found.
pub fn load_irs(tracks: &mut [Track], rate: f64) -> Vec<String> {
    let mut missing = Vec::new();
    for t in tracks.iter_mut() {
        for d in t.devices.iter_mut() {
            let Some(crate::devices::Settings::Reverb(r)) = d.builtin.as_mut() else {
                continue;
            };
            let Some(ir) = r.ir.as_mut() else {
                continue;
            };
            match opendj_engine::sampler::Sample::load(&ir.path, rate) {
                Ok(s) => {
                    let n = s
                        .len()
                        .min((crate::conv::MAX_IR_SECONDS as f64 * rate) as usize);
                    let mut frames: Vec<[f32; 2]> = (0..n).map(|i| s.frame(i)).collect();
                    // Rooms come at their own loudness; even them out so a
                    // blend sounds as in Live.
                    let energy: f32 = frames.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum();
                    if energy > 0.0 {
                        let g = 0.7 / (energy / 2.0).sqrt();
                        for f in frames.iter_mut() {
                            *f = [f[0] * g, f[1] * g];
                        }
                    }
                    ir.frames = Arc::new(frames);
                }
                Err(_) => missing.push(ir.name.clone()),
            }
        }
    }
    missing
}

/// Decodes every Drum Rack's samples at `rate`; returns those not found.
pub fn load_kits(tracks: &mut [Track], rate: f64) -> Vec<String> {
    let mut missing = Vec::new();
    for t in tracks.iter_mut() {
        let Some(kit) = t.kit.as_mut() else {
            continue;
        };
        let kit = Arc::make_mut(kit);
        std::thread::scope(|scope| {
            let handles: Vec<_> = kit
                .pads
                .iter()
                .map(|p| {
                    let path = p.path.clone();
                    scope.spawn(move || {
                        opendj_engine::sampler::Sample::load(&path, rate).map(Arc::new)
                    })
                })
                .collect();
            for (pad, h) in kit.pads.iter_mut().zip(handles) {
                match h.join() {
                    Ok(Ok(sample)) => pad.sample = Some(sample),
                    _ => missing.push(pad.path.display().to_string()),
                }
            }
        });
        // The track's Drum Rack plays the pads, sharing their samples.
        let drum = t.devices.iter_mut().find_map(|d| match d.builtin.as_mut() {
            Some(crate::devices::Settings::Rack(r)) if r.kind == crate::rack::Kind::Drum => Some(r),
            _ => None,
        });
        if let Some(r) = drum {
            let macros = std::mem::take(&mut r.macros);
            *r = crate::rack::drum_rack(kit);
            r.macros = macros;
        }
    }
    missing.sort();
    missing.dedup();
    missing
}

/// A track's I/O section from its device chain's routings.
fn io(c: Node, audio: bool) -> Io {
    let target = |name: &str| value(c, &format!("{name}/Target")).unwrap_or("");
    let midi_in = target("MidiInputRouting");
    let (from, channel) = midi_from(midi_in);
    Io {
        audio_in: if audio {
            audio_in(target("AudioInputRouting"))
        } else {
            None
        },
        monitor: match value(c, "MainSequencer/MonitoringEnum") {
            Some("0") => Monitoring::In,
            Some("2") => Monitoring::Off,
            _ => Monitoring::Auto,
        },
        armed: value(c, "MainSequencer/Recorder/IsArmed") == Some("true"),
        audio_to: audio_to(target("AudioOutputRouting")),
        midi_from: if audio { MidiFrom::None } else { from },
        midi_channel: if audio { None } else { channel },
        midi_to: midi_to(target("MidiOutputRouting")),
    }
}

/// An External Instrument's routing and latency. Its routings are kept as
/// targets like a track's ("MidiOut/External.Dev:…/0", "AudioIn/External/
/// M0"), whatever the element holding them is called, and its latency is
/// the first setting named for it, in ms.
fn external(d: Node) -> crate::devices::ExternalSettings {
    let targets = || {
        d.descendants()
            .filter_map(|n| n.attribute("Value"))
            .filter(|v| v.starts_with("MidiOut/") || v.starts_with("AudioIn/"))
    };
    let latency = d
        .descendants()
        .find(|n| n.tag_name().name().contains("Latency"))
        .and_then(|n| {
            child(n, "Manual")
                .and_then(|m| m.attribute("Value"))
                .or(n.attribute("Value"))
        })
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(0.0);
    crate::devices::ExternalSettings {
        midi_to: targets().find_map(midi_to),
        audio_in: targets().find_map(audio_in),
        latency_ms: latency.clamp(0.0, crate::devices::MAX_LATENCY_MS),
        gain_db: number(d, "Gain/Manual")
            .filter(|g| *g > 0.0)
            .map_or(0.0, |g| 20.0 * (g as f32).log10()),
    }
}

/// "AudioIn/External/M0" is input 1, "S2" the pair 5/6.
fn audio_in(target: &str) -> Option<(u16, bool)> {
    let rest = target.strip_prefix("AudioIn/External/")?;
    let n: u16 = rest.get(1..)?.parse().ok()?;
    match rest.chars().next()? {
        'M' => Some((n, false)),
        'S' => Some((2 * n, true)),
        _ => None,
    }
}

/// "AudioOut/External/S1" is the pair 3/4; "AudioOut/None" sends only.
fn audio_to(target: &str) -> AudioTo {
    if let Some(rest) = target.strip_prefix("AudioOut/External/") {
        let n: u16 = rest.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0);
        return match rest.chars().next() {
            Some('S') => AudioTo::Ext(2 * n),
            _ => AudioTo::Ext(n),
        };
    }
    if target == "AudioOut/None" {
        AudioTo::SendsOnly
    } else {
        AudioTo::Main
    }
}

/// The channel at the end of a MIDI target ("…/-1" is every channel).
fn midi_channel(target: &str) -> Option<u8> {
    let n: i32 = target.rsplit('/').next()?.parse().ok()?;
    u8::try_from(n).ok().filter(|&n| n < 16)
}

/// The device name in a MIDI target, without Live's id:
/// "External.Dev:Arturia KeyLab Essential 61 (MIDI In){…}" as "Arturia
/// KeyLab Essential 61".
fn midi_device(target: &str) -> Option<String> {
    let (_, dev) = target.split_once(".Dev:")?;
    let name = dev.split(['{', '(']).next().unwrap_or("").trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// "MidiIn/External.All/-1", "MidiIn/External.Dev:…/3" or "MidiIn/None".
fn midi_from(target: &str) -> (MidiFrom, Option<u8>) {
    let channel = midi_channel(target);
    if let Some(dev) = midi_device(target) {
        (MidiFrom::Port(dev), channel)
    } else if target.contains("External.All") || target.is_empty() {
        (MidiFrom::All, channel)
    } else {
        (MidiFrom::None, None)
    }
}

/// "MidiOut/External.Dev:…/0" as the port and channel; "MidiOut/None".
fn midi_to(target: &str) -> Option<(String, u8)> {
    Some((midi_device(target)?, midi_channel(target).unwrap_or(0)))
}

/// The loop a clip plays: start and length in clip beats.
fn clip_loop(c: Node) -> (f64, f64) {
    let start = number(c, "Loop/LoopStart").unwrap_or(0.0);
    let end = number(c, "Loop/LoopEnd").unwrap_or(4.0);
    let on = value(c, "Loop/LoopOn") != Some("false");
    if on {
        (start, (end - start).max(0.0))
    } else {
        let a = number(c, "CurrentStart").unwrap_or(start);
        let b = number(c, "CurrentEnd").unwrap_or(end);
        (a, (b - a).max(0.0))
    }
}

/// A Session clip's launch settings: mode, quantization, legato and
/// follow action (Live 11 and later numbering).
fn launch(c: Node) -> crate::clip::Launch {
    use crate::clip::{Follow, FollowAction, Launch, LaunchMode, LAUNCH_GRIDS};
    let mode = match number(c, "LaunchMode").unwrap_or(0.0) as usize {
        1 => LaunchMode::Gate,
        2 => LaunchMode::Toggle,
        3 => LaunchMode::Repeat,
        _ => LaunchMode::Trigger,
    };
    // 0 is Global; 1 None, 2 8 Bars, ... in Live's order.
    let quantize = match number(c, "LaunchQuantisation").unwrap_or(0.0) as usize {
        0 => None,
        q => LAUNCH_GRIDS.get(q - 1).map(|g| g.0),
    };
    let action = |path: &str, jump: &str| match number(c, path).unwrap_or(0.0) as usize {
        1 => FollowAction::Stop,
        2 => FollowAction::Again,
        3 => FollowAction::Previous,
        4 => FollowAction::Next,
        5 => FollowAction::First,
        6 => FollowAction::Last,
        7 => FollowAction::Any,
        8 => FollowAction::Other,
        9 => FollowAction::Jump((number(c, jump).unwrap_or(1.0) as usize).max(1) - 1),
        _ => FollowAction::None,
    };
    let follow = (value(c, "FollowAction/FollowActionEnabled") == Some("true")).then(|| {
        let linked = value(c, "FollowAction/IsLinked") != Some("false");
        let a = number(c, "FollowAction/FollowChanceA").unwrap_or(100.0);
        let b = number(c, "FollowAction/FollowChanceB").unwrap_or(0.0);
        Follow {
            after: if linked {
                0.0
            } else {
                number(c, "FollowAction/FollowTime").unwrap_or(4.0).max(0.0)
            },
            times: number(c, "FollowAction/LoopIterations")
                .unwrap_or(1.0)
                .max(1.0) as u32,
            a: action("FollowAction/FollowActionA", "FollowAction/JumpIndexA"),
            b: action("FollowAction/FollowActionB", "FollowAction/JumpIndexB"),
            chance_a: if a + b > 0.0 {
                (a / (a + b)) as f32
            } else {
                1.0
            },
        }
    });
    Launch {
        mode,
        quantize,
        legato: value(c, "Legato") == Some("true"),
        follow,
    }
}

fn midi_clip(c: Node) -> Option<Clip> {
    let name = value(c, "Name").unwrap_or("").to_string();
    let (start, beats) = clip_loop(c);
    let mut notes = Vec::new();
    for key in c.descendants().filter(|n| n.has_tag_name("KeyTrack")) {
        let pitch = number(key, "MidiKey").unwrap_or(60.0).clamp(0.0, 127.0) as u8;
        for e in key
            .descendants()
            .filter(|n| n.has_tag_name("MidiNoteEvent"))
        {
            notes.push(Note {
                start: attr(e, "Time").unwrap_or(0.0),
                length: attr(e, "Duration").unwrap_or(0.25),
                pitch,
                velocity: (attr(e, "Velocity").unwrap_or(100.0) / 127.0).clamp(0.0, 1.0) as f32,
                chance: attr(e, "Probability").unwrap_or(1.0).clamp(0.0, 1.0) as f32,
                muted: e.attribute("IsEnabled") == Some("false"),
            });
        }
    }
    Some(Clip::with_loop(
        if name.is_empty() { "MIDI" } else { &name },
        start,
        beats,
        notes,
    ))
}

fn audio_clip(c: Node, tempo: f64, folder: &Path) -> Option<Clip> {
    let name = value(c, "Name").unwrap_or("Audio").to_string();
    let warped = value(c, "IsWarped") != Some("false");
    let looped = value(c, "Loop/LoopOn") != Some("false");
    let (start, length) = clip_loop(c);
    let file = at(c, "SampleRef/FileRef");
    let relative = file.and_then(|f| value(f, "RelativePath")).unwrap_or("");
    let absolute = file.and_then(|f| value(f, "Path")).unwrap_or("");
    let path = [folder.join(relative), PathBuf::from(absolute)]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| folder.join(relative));
    let mut warp: Vec<(f64, f64)> = if warped {
        c.descendants()
            .filter(|n| n.has_tag_name("WarpMarker"))
            .filter_map(|m| Some((attr(m, "BeatTime")?, attr(m, "SecTime")?)))
            .collect()
    } else {
        Vec::new()
    };
    warp.sort_by(|a, b| a.0.total_cmp(&b.0));
    warp.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9);
    // Unwarped clips keep their loop in seconds: as beats at the set's
    // tempo, read back at the file's own speed.
    let (start, beats) = if warped {
        (start, length)
    } else {
        let per = tempo / 60.0;
        (start * per, length * per)
    };
    let mut clip = Clip::new(&name, beats, Vec::new());
    clip.audio = Some(AudioClip {
        path,
        data: None,
        stream: None,
        warp,
        start,
        gain: number(c, "SampleVolume").unwrap_or(1.0) as f32,
        vinyl: false,
        // Transpose and Detune (cents).
        pitch: (number(c, "PitchCoarse").unwrap_or(0.0)
            + number(c, "PitchFine").unwrap_or(0.0) / 100.0) as f32,
        // The start marker, kept from the loop's start.
        begin: looped
            .then(|| number(c, "Loop/StartRelative"))
            .flatten()
            .filter(|r| warped && r.abs() > 1e-9)
            .map(|r| start + r),
        once: !looped,
    });
    Some(clip)
}

/// Decodes every audio clip's file, a few at a time; returns the files
/// that couldn't be read.
pub fn decode_audio(tracks: &mut [Track]) -> Vec<String> {
    // Arrangement clips say where they come in, so a long one can play
    // from disk starting there.
    let mut jobs: Vec<(&mut AudioClip, Option<f64>)> = tracks
        .iter_mut()
        .flat_map(|t| {
            let session = t
                .slots
                .iter_mut()
                .flatten()
                .filter_map(|c| c.audio.as_mut().map(|a| (a, None)));
            let arranged = t.arrangement.iter_mut().filter_map(|p| {
                let beat = if p.looped {
                    p.offset
                } else {
                    p.offset - p.clip.audio.as_ref().map_or(0.0, |a| a.start)
                };
                let a = p.clip.audio.as_mut()?;
                let entry = a.seconds(a.start + beat, 120.0).0;
                Some((a, Some(entry)))
            });
            session.chain(arranged)
        })
        .collect();
    let mut missing = decode_jobs(&mut jobs);
    drop(jobs);
    // Take lanes mostly hold the same files as the comp: share what's
    // read, and read the rest.
    let mut read: std::collections::HashMap<PathBuf, AudioClip> = std::collections::HashMap::new();
    for t in tracks.iter() {
        let clips = t
            .slots
            .iter()
            .flatten()
            .chain(t.arrangement.iter().map(|p| &p.clip));
        for a in clips.filter_map(|c| c.audio.as_ref()) {
            if a.data.is_some() || a.stream.is_some() {
                read.entry(a.path.clone()).or_insert_with(|| a.clone());
            }
        }
    }
    let mut jobs: Vec<(&mut AudioClip, Option<f64>)> = Vec::new();
    for t in tracks.iter_mut() {
        for p in t.takes.iter_mut().flat_map(|k| k.clips.iter_mut()) {
            let beat = if p.looped {
                p.offset
            } else {
                p.offset - p.clip.audio.as_ref().map_or(0.0, |a| a.start)
            };
            let Some(a) = p.clip.audio.as_mut() else {
                continue;
            };
            if let Some(r) = read.get(&a.path) {
                a.data = r.data.clone();
                a.stream = r.stream.clone();
            } else {
                let entry = a.seconds(a.start + beat, 120.0).0;
                jobs.push((a, Some(entry)));
            }
        }
    }
    missing.extend(decode_jobs(&mut jobs));
    missing.sort();
    missing.dedup();
    missing
}

/// Reads each clip's file, a few at a time: from disk as it plays when
/// it's long and has an entry point, else whole. The files that couldn't
/// be read.
fn decode_jobs(jobs: &mut [(&mut AudioClip, Option<f64>)]) -> Vec<String> {
    if jobs.is_empty() {
        return Vec::new();
    }
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(6));
    let chunk = jobs.len().div_ceil(threads).max(1);
    let mut missing = Vec::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .chunks_mut(chunk)
            .map(|group| {
                scope.spawn(move || {
                    let mut failed = Vec::new();
                    for (clip, entry) in group.iter_mut() {
                        if let Some(entry) = *entry {
                            if let Some(s) = stream(&clip.path, entry) {
                                clip.stream = Some(s);
                                continue;
                            }
                        }
                        match opendj_engine::decode::decode(&clip.path) {
                            Ok(a) => clip.data = Some(std::sync::Arc::new(a)),
                            Err(_) => failed.push(clip.path.display().to_string()),
                        }
                    }
                    failed
                })
            })
            .collect();
        for h in handles {
            missing.extend(h.join().unwrap_or_default());
        }
    });
    missing
}

/// `path` played from disk from `entry` seconds, when it is long enough
/// to be worth it (and its length is known).
fn stream(path: &Path, entry: f64) -> Option<std::sync::Arc<crate::stream::Stream>> {
    let decoder = opendj_engine::decode::Decoder::open(path).ok()?;
    let (rate, frames) = decoder.frames()?;
    if (frames as f64) < crate::stream::STREAM_OVER_SECONDS * rate as f64 {
        return None;
    }
    crate::stream::Stream::from_decoder(path, decoder, entry).ok()
}

/// A summary of a set for `--als-info`.
pub fn summary(set: &LiveSet) -> String {
    let mut out = format!(
        "{:.2} BPM, {} tracks, {} returns, {} scenes\n",
        set.tempo,
        set.tracks.len(),
        set.returns.len(),
        set.scenes
    );
    for (i, t) in set.tracks.iter().enumerate() {
        let kind = if t.sound == Sound::Audio {
            "audio"
        } else {
            "MIDI"
        };
        out += &format!(
            "{:>2} {} ({kind}, #{:06X}, {}{}): plays on {:?}\n",
            i + 1,
            t.name,
            t.color.unwrap_or(0),
            {
                let i = t.io.input_text(t.sound == Sound::Audio);
                if i.is_empty() {
                    "no input".into()
                } else {
                    i
                }
            },
            t.volume.map_or(String::new(), |v| format!(
                ", fader {}",
                crate::control::fader_text(v)
            )),
            t.sound,
        );
        if !t.devices.is_empty() {
            let d: Vec<String> = t
                .devices
                .iter()
                .map(|d| {
                    let saved = d.plugin.as_ref().is_some_and(|p| p.state.is_some());
                    let built = d
                        .builtin
                        .as_ref()
                        .map(|b| format!(", built in: {}", b.summary()))
                        .unwrap_or_default();
                    format!(
                        "{} [{}{}{}]{}",
                        d.name,
                        d.kind,
                        if saved { ", saved sound" } else { "" },
                        built,
                        if d.on { "" } else { " (off)" }
                    )
                })
                .collect();
            out += &format!("     devices: {}\n", d.join(", "));
        }
        if let Some(kit) = &t.kit {
            let found = kit.pads.iter().filter(|p| p.path.is_file()).count();
            out += &format!(
                "     drum rack: {} pads, {found} samples found on this computer\n",
                kit.pads.len()
            );
        }
        for (s, c) in t.slots.iter().enumerate() {
            let Some(c) = c else { continue };
            match &c.audio {
                Some(a) => {
                    out += &format!(
                        "     scene {}: {} ({:.1} beats, {} warp markers, {}{})\n",
                        s + 1,
                        c.name,
                        c.beats,
                        a.warp.len(),
                        a.path
                            .file_name()
                            .map_or(String::new(), |f| f.to_string_lossy().into()),
                        if a.path.is_file() {
                            ""
                        } else {
                            ", file not found"
                        }
                    )
                }
                None => {
                    out += &format!(
                        "     scene {}: {} ({:.1} beats, {} notes)\n",
                        s + 1,
                        c.name,
                        c.beats,
                        c.notes.len()
                    )
                }
            }
        }
    }
    for (name, _) in &set.returns {
        out += &format!("return {name}\n");
    }
    for l in &set.left_out {
        out += &format!("left out: {l}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_lose_a_repeated_position() {
        use super::without_number;
        assert_eq!(without_number("1 Mic", 1), "Mic");
        assert_eq!(without_number("3-Audio", 3), "Audio");
        assert_eq!(without_number("12 Bass", 12), "Bass");
        assert_eq!(without_number("1 Mic", 2), "1 Mic");
        assert_eq!(without_number("808", 8), "808");
        assert_eq!(without_number("10 Pad", 1), "10 Pad");
    }

    #[test]
    fn wavetable_plays_on_the_built_in_one() {
        use super::{device, Document};
        let xml = r#"<InstrumentVector Id="3">
          <On><Manual Value="true" /></On>
          <SpriteName1 Value="Retro" /><SpriteName2 Value="Vowels" />
          <Voice_Oscillator1_On><Manual Value="true" /></Voice_Oscillator1_On>
          <Voice_Oscillator1_Wavetables_WavePosition><Manual Value="0.4" /></Voice_Oscillator1_Wavetables_WavePosition>
          <Voice_Oscillator1_Pitch_Transpose><Manual Value="-12" /></Voice_Oscillator1_Pitch_Transpose>
          <Voice_Oscillator2_On><Manual Value="true" /></Voice_Oscillator2_On>
          <Voice_Filter1_Type><Manual Value="1" /></Voice_Filter1_Type>
          <Voice_Filter1_Frequency><Manual Value="900" /></Voice_Filter1_Frequency>
          <Voice_Modulators_AmpEnvelope_Times_Attack><Manual Value="25" /></Voice_Modulators_AmpEnvelope_Times_Attack>
          <Voice_Modulators_AmpEnvelope_Sustain><Manual Value="0.5" /></Voice_Modulators_AmpEnvelope_Sustain>
          <Voice_Unison_Mode><Manual Value="1" /></Voice_Unison_Mode>
          <Voice_Unison_VoiceCount><Manual Value="3" /></Voice_Unison_VoiceCount>
        </InstrumentVector>"#;
        let doc = Document::parse(xml).unwrap();
        let d = device(doc.root_element());
        assert_eq!(d.name, "Wavetable");
        let Some(crate::devices::Settings::Wavetable(w)) = d.builtin else {
            panic!("no Wavetable: {d:?}");
        };
        let table = |i: usize| crate::wavetable::TABLES[w.osc[i].table as usize].1;
        assert_eq!((table(0), table(1)), ("Chip", "Voice"));
        assert!(w.osc[1].on);
        assert_eq!((w.osc[0].position, w.osc[0].transpose), (0.4, -12.0));
        assert_eq!((w.filter_type, w.cutoff), (1, 900.0));
        assert_eq!((w.attack_ms, w.sustain), (25.0, 0.5));
        assert_eq!(w.unison, 3);
        // An empty one still plays, on a saw.
        let doc = Document::parse(r#"<InstrumentVector Id="1" />"#).unwrap();
        let d = device(doc.root_element());
        assert!(matches!(
            d.builtin,
            Some(crate::devices::Settings::Wavetable(_))
        ));
    }

    #[test]
    fn impulse_opens_as_a_drum_rack() {
        let slot = |i: usize, file: &str| {
            format!(
                r#"<SampleSlot.{i}><Value><SampleRef><FileRef><Path Value="/x/{file}.wav" /></FileRef></SampleRef></Value></SampleSlot.{i}>
                <StartTune.{i}><Manual Value="2.5" /></StartTune.{i}>
                <DecayDecay.{i}><Manual Value="300" /></DecayDecay.{i}>
                <VolumeVolume.{i}><Manual Value="-6" /></VolumeVolume.{i}>
                <VolumePan.{i}><Manual Value="0.5" /></VolumePan.{i}>
                <DecaySatOn.{i}><Manual Value="true" /></DecaySatOn.{i}>
                <DecayDrive.{i}><Manual Value="12" /></DecayDrive.{i}>"#
            )
        };
        let xml = format!(
            r#"<InstrumentImpulse Id="1"><GlobalVolume><Manual Value="-2" /></GlobalVolume>{}{}</InstrumentImpulse>"#,
            slot(0, "kick"),
            slot(3, "hat")
        );
        let doc = Document::parse(&xml).unwrap();
        let d = device(doc.root_element());
        assert_eq!(d.name, "Impulse");
        let Some(crate::devices::Settings::Rack(r)) = d.builtin else {
            panic!("not a rack");
        };
        assert_eq!(r.kind, crate::rack::Kind::Drum);
        let notes: Vec<u8> = r.branches.iter().map(|b| b.note).collect();
        // Slots 1 and 4: C3 and F3.
        assert_eq!(notes, [60, 65]);
        let b = &r.branches[1];
        assert_eq!((b.name.as_str(), b.pan, b.devices.len()), ("hat", 0.5, 2));
        let Some(crate::devices::Settings::Simpler(x)) = &b.devices[0].builtin else {
            panic!("no Simpler");
        };
        assert_eq!(
            (x.mode, x.decay_ms, x.sustain, x.volume_db),
            (1, 300.0, 0.0, -8.0)
        );
        assert_eq!((x.transpose, x.detune), (3.0, -50.0));
    }

    #[test]
    fn ds_devices_open_on_the_drum_synth() {
        let xml = r#"<MxDeviceInstrument Id="2">
            <PatchSlot><Value><MxPatchRef><FileRef><Path Value="/Lib/DS Snare.amxd" /></FileRef></MxPatchRef></Value></PatchSlot>
            <ParameterList><ParameterList>
              <MxDFloatParameter><Name Value="Decay" /><MinValue Value="0" /><MaxValue Value="100" />
                <Timeable><Manual Value="0" /></Timeable></MxDFloatParameter>
              <MxDFloatParameter><Name Value="Tone" /><MinValue Value="0" /><MaxValue Value="10" />
                <Timeable><Manual Value="7.5" /></Timeable></MxDFloatParameter>
            </ParameterList></ParameterList></MxDeviceInstrument>"#;
        let doc = Document::parse(xml).unwrap();
        let d = device(doc.root_element());
        assert_eq!(d.name, "DS Snare");
        let Some(crate::devices::Settings::DrumSynth(s)) = d.builtin else {
            panic!("not a drum synth");
        };
        assert_eq!((s.kind, s.decay_ms, s.tone), (1, 10.0, 0.75));
        // Other Max for Live instruments stay as they were.
        let xml = r#"<MxDeviceInstrument Id="3"><PatchSlot><Value><MxPatchRef><FileRef><Path Value="/Lib/Granulator III.amxd" /></FileRef></MxPatchRef></Value></PatchSlot></MxDeviceInstrument>"#;
        let doc = Document::parse(xml).unwrap();
        let d = device(doc.root_element());
        assert_eq!(d.name, "Granulator III");
        assert!(d.builtin.is_none());
    }

    #[test]
    fn drum_sampler_opens_with_its_sample() {
        let xml = r#"<DrumCell Id="4">
            <UserSample><Value><SampleRef><FileRef><Path Value="/x/snare.wav" /></FileRef></SampleRef></Value></UserSample>
            <Voice_Transpose><Manual Value="-5" /><MidiControllerRange><Min Value="-48" /><Max Value="48" /></MidiControllerRange></Voice_Transpose>
            <Voice_Envelope_Decay><Manual Value="0.25" /><MidiControllerRange><Min Value="0" /><Max Value="20" /></MidiControllerRange></Voice_Envelope_Decay>
            <Voice_PlaybackEffect_Type><Manual Value="3" /></Voice_PlaybackEffect_Type>
            </DrumCell>"#;
        let doc = Document::parse(xml).unwrap();
        let d = device(doc.root_element());
        assert_eq!(d.name, "Drum Sampler");
        let Some(crate::devices::Settings::DrumSampler(s)) = d.builtin else {
            panic!("not a Drum Sampler");
        };
        assert!(s.path.as_ref().unwrap().ends_with("snare.wav"));
        assert_eq!((s.transpose, s.decay_ms, s.effect), (-5.0, 250.0, 3));
    }

    #[test]
    fn sampler_opens_with_its_zones() {
        let part = |root: u8, keys: [u8; 2], vel: [u8; 2], sel: [u8; 2], file: &str| {
            format!(
                r#"<MultiSamplePart Id="0">
                <KeyRange><Min Value="{}" /><Max Value="{}" /></KeyRange>
                <VelocityRange><Min Value="{}" /><Max Value="{}" /></VelocityRange>
                <SelectorRange><Min Value="{}" /><Max Value="{}" /></SelectorRange>
                <RootKey Value="{root}" /><Detune Value="12" /><Volume Value="0.5" />
                <Panorama Value="-0.5" />
                <SampleStart Value="0" /><SampleEnd Value="24000" />
                <SampleRef><FileRef><Path Value="/x/{file}.wav" /></FileRef>
                <DefaultDuration Value="48000" /></SampleRef>
                </MultiSamplePart>"#,
                keys[0], keys[1], vel[0], vel[1], sel[0], sel[1]
            )
        };
        let sampler = |parts: &[String]| {
            let xml = format!(
                r#"<MultiSampler Id="4"><Player><MultiSampleMap><SampleParts>{}</SampleParts></MultiSampleMap></Player></MultiSampler>"#,
                parts.join("")
            );
            let doc = Document::parse(&xml).unwrap();
            let Some(crate::devices::Settings::Sampler(s)) = device(doc.root_element()).builtin
            else {
                panic!("not a Sampler");
            };
            s
        };
        // Two keyboard zones, two velocity layers on the top one.
        let s = sampler(&[
            part(48, [0, 59], [1, 127], [0, 127], "low"),
            part(72, [60, 127], [1, 80], [0, 127], "soft"),
            part(72, [60, 127], [81, 127], [0, 127], "hard"),
        ]);
        assert_eq!(s.zones.len(), 3);
        assert_eq!(s.round_robin, 0);
        let z = &s.zones[2];
        assert_eq!((z.root, z.keys, z.velocities), (72, [60, 127], [81, 127]));
        assert_eq!((z.end, z.detune, z.pan), (0.5, 12.0, -0.5));
        assert!((z.volume_db + 6.02).abs() < 0.01);
        assert!(z.path.as_ref().unwrap().ends_with("hard.wav"));
        // The same keys split across the selector: they take turns.
        let s = sampler(&[
            part(60, [0, 127], [1, 127], [0, 63], "rr1"),
            part(60, [0, 127], [1, 127], [64, 127], "rr2"),
        ]);
        assert_eq!(s.round_robin, 1);
    }

    #[test]
    fn drift_opens_with_its_settings() {
        // Live 12's names and units (from a real set), the values as its
        // panel showed them.
        let p = |n: &str, v: &str| format!("<{n}><Manual Value=\"{v}\" /></{n}>");
        let xml = format!(
            r#"<Drift Id="0">{}<Filter_ModSource1 Value="1" /><Filter_ModSource2 Value="6" />
            <Oscillator1_ShapeModSource Value="7" /><ModulationMatrix_Source1 Value="5" />
            <ModulationMatrix_Target1 Value="9" /><Global_VoiceMode Value="0" />
            <Global_VoiceCount Value="4" /></Drift>"#,
            [
                p("Oscillator1_Type", "4"),
                p("Oscillator1_Shape", "0.4140625"),
                p("Oscillator1_Transpose", "1"),
                p("Oscillator1_ShapeMod", "0.05"),
                p("Oscillator2_Type", "1"),
                p("Mixer_OscillatorGain1", "0.5000000596"),
                p("Mixer_OscillatorGain2", "0.3981051743"),
                p("Mixer_NoiseLevel", "0"),
                p("Filter_Frequency", "1170.45984"),
                p("Filter_Resonance", "0.606"),
                p("Filter_ModAmount1", "0.8"),
                p("Envelope1_Attack", "0.001"),
                p("Envelope1_Decay", "3.92130589"),
                p("Envelope1_Release", "13.8732624"),
                p("Envelope1_Sustain", "0.7"),
                p("Lfo_Rate", "20.4478645"),
                p("Lfo_Amount", "0.77"),
                p("ModulationMatrix_Amount1", "0.8"),
                p("Global_PolyVoiceDepth", "0"),
                p("Global_StereoVoiceDepth", "0.1"),
                p("Global_DriftDepth", "0.072"),
                p("Global_Glide", "0"),
                p("Global_Volume", "0.5"),
            ]
            .join("")
        );
        let doc = Document::parse(&xml).unwrap();
        let Some(crate::devices::Settings::Drift(s)) = device(doc.root_element()).builtin else {
            panic!("not Drift");
        };
        // Saw (Live's 4), an octave up; Triangle on oscillator 2.
        assert_eq!((s.osc1_wave, s.osc1_octave, s.osc2_wave), (0, 1, 2));
        assert_eq!(
            (s.shape_src, s.filter_src, s.mod_src[0], s.mod_dst[0]),
            (7, [1, 6], 5, 9)
        );
        assert!((s.osc1_gain_db + 6.0).abs() < 0.05 && (s.osc2_gain_db + 8.0).abs() < 0.05);
        assert_eq!(s.noise_gain_db, -70.0);
        assert!((s.env1[0] - 1.0).abs() < 1e-3 && (s.env1[1] - 3921.3).abs() < 0.1);
        assert_eq!((s.voices, s.mode, s.spread), (4, 0, 0.0));
        assert!((s.volume_db + 6.02).abs() < 0.01);
        assert_eq!(
            (s.lp_hz.round(), s.lfo_hz.round(), s.drift),
            (1170.0, 20.0, 0.072)
        );
    }

    #[test]
    fn analog_opens_with_its_settings() {
        // Live's parameter names for Analog; values are 0..1 positions.
        let p = |n: &str, v: &str| format!("<{n}><Manual Value=\"{v}\" /></{n}>");
        let chain1 = [
            p("OscillatorWaveShape", "2"),
            p("OscillatorSemi", "7"),
            p("OscillatorLevel", "0.8062"),
            p("FilterType", "5"),
            p("FilterCutoffFrequency", "1"),
            p("FilterToFilter2", "1"),
            p("AmplifierLevel", "0.474312"),
            p("AmplifierPan", "0.75"),
            format!(
                "<Envelope.1>{}{}</Envelope.1>",
                p("AttackTime", "0"),
                p("SustainLevel", "0.25")
            ),
        ]
        .join("");
        let chain2 = [p("OscillatorToggle", "true"), p("FilterSlave", "true")].join("");
        let global = [
            p("NoiseToggle", "true"),
            p("Polyphony", "0"),
            p("PortamentoToggle", "true"),
            p("PortamentoTime", "0"),
            p("Volume", "0.704789"),
        ]
        .join("");
        let xml = format!(
            "<UltraAnalog Id=\"0\"><SignalChain1>{chain1}</SignalChain1>\
             <SignalChain2>{chain2}</SignalChain2>{global}</UltraAnalog>"
        );
        let doc = Document::parse(&xml).unwrap();
        let Some(crate::devices::Settings::Analog(s)) = device(doc.root_element()).builtin else {
            panic!("not Analog");
        };
        let c = &s.chains[0];
        // Rectangle a fifth up into a 12 dB high-pass, wide open.
        assert_eq!((c.wave, c.semi, c.filter), (2, 7, 5));
        assert!((c.cutoff - 18_000.0).abs() < 1.0);
        assert!(c.osc_db.abs() < 0.01 && c.amp_db.abs() < 0.01);
        assert!((c.pan - 0.5).abs() < 1e-6);
        assert_eq!((c.amp_env[0], c.amp_env[2]), (0.5, 0.25));
        // Filter 2 and amp 2 are off, so "To F2" doesn't count.
        assert!(s.chains[1].osc_on && s.f2_follows && !s.f1_to_f2);
        assert!(s.noise_on);
        assert_eq!((s.voices, s.glide_ms), (0, 1.0));
        assert!((s.volume_db + 6.0).abs() < 0.01);
    }

    use super::*;

    #[test]
    fn external_instrument() {
        let xml = r#"<Ableton><LiveSet><Tracks><MidiTrack Id="1">
          <Name><EffectiveName Value="Moog" /></Name>
          <DeviceChain>
            <MidiOutputRouting><Target Value="MidiOut/None" /></MidiOutputRouting>
            <AudioInputRouting><Target Value="AudioIn/None" /></AudioInputRouting>
            <DeviceChain><Devices>
              <ProxyInstrumentDevice Id="0">
                <On><Manual Value="true" /></On>
                <MidiOutputTarget><Target Value="MidiOut/External.Dev:Moog Messenger{1}/2" /></MidiOutputTarget>
                <AudioInputTarget><Target Value="AudioIn/External/S1" /></AudioInputTarget>
                <HardwareLatency><Manual Value="12.5" /></HardwareLatency>
              </ProxyInstrumentDevice>
            </Devices></DeviceChain>
          </DeviceChain>
        </MidiTrack></Tracks></LiveSet></Ableton>"#;
        let set = parse(xml, Path::new("/sets")).unwrap();
        let t = &set.tracks[0];
        let Some(crate::devices::Settings::External(e)) = &t.devices[0].builtin else {
            panic!("no External Instrument: {:?}", t.devices);
        };
        assert_eq!(t.devices[0].name, "External Instrument");
        assert_eq!(e.latency_ms, 12.5);
        assert_eq!(e.audio_in, Some((2, true)));
        assert_eq!(t.io.midi_to, e.midi_to);
        assert!(t.io.midi_to.is_some());
        assert_eq!(t.io.audio_in, Some((2, true)));
    }

    #[test]
    fn simpler() {
        let xml = r#"<Ableton><LiveSet><Tracks><MidiTrack Id="1">
          <Name><EffectiveName Value="Keys" /></Name>
          <DeviceChain><DeviceChain><Devices>
            <OriginalSimpler Id="0">
              <On><Manual Value="true" /></On>
              <Player><MultiSampleMap><SampleParts><MultiSamplePart Id="0">
                <RootKey Value="57" />
                <SampleStart Value="4800" /><SampleEnd Value="43200" />
                <SustainLoop><Start Value="24000" /><End Value="43200" /><Mode Value="1" /></SustainLoop>
                <SampleRef><FileRef><RelativePath Value="Samples/keys.wav" /><Path Value="/nowhere/keys.wav" /></FileRef><DefaultDuration Value="48000" /><DefaultSampleRate Value="48000" /></SampleRef>
              </MultiSamplePart></SampleParts></MultiSampleMap></Player>
              <Globals><PlaybackMode Value="1" /><NumVoices Value="4" /></Globals>
              <VolumeAndPan>
                <Volume><Manual Value="-6" /></Volume>
                <Envelope><AttackTime><Manual Value="12" /></AttackTime><ReleaseTime><Manual Value="300" /></ReleaseTime><SustainLevel><Manual Value="0.5" /></SustainLevel></Envelope>
              </VolumeAndPan>
              <Pitch><TransposeKey><Manual Value="-12" /></TransposeKey></Pitch>
            </OriginalSimpler>
          </Devices></DeviceChain></DeviceChain>
        </MidiTrack></Tracks></LiveSet></Ableton>"#;
        let set = parse(xml, Path::new("/sets")).unwrap();
        let d = &set.tracks[0].devices[0];
        let Some(crate::devices::Settings::Simpler(s)) = &d.builtin else {
            panic!("no Simpler: {d:?}");
        };
        assert_eq!(d.name, "Simpler");
        assert_eq!(s.path.as_deref(), Some(Path::new("/nowhere/keys.wav")));
        assert_eq!((s.root, s.mode, s.voices), (57, 1, 4));
        assert_eq!((s.start, s.end), (0.1, 0.9));
        assert!(s.looping);
        assert_eq!(s.loop_start, 0.5);
        assert_eq!((s.attack_ms, s.release_ms, s.sustain), (12.0, 300.0, 0.5));
        assert_eq!((s.volume_db, s.transpose), (-6.0, -12.0));
        assert!(crate::control::is_instrument(d));
    }

    #[test]
    fn operator_glue_and_beat_repeat_open_on_the_studios_own() {
        let xml = r#"<Ableton><LiveSet><Tracks><MidiTrack Id="1">
          <Name><EffectiveName Value="Keys" /></Name>
          <DeviceChain><DeviceChain><Devices>
            <Operator Id="0">
              <On><Manual Value="true" /></On>
              <UserName Value="Bell" />
              <Globals><Algorithm><Manual Value="0" /></Algorithm><Transpose><Manual Value="12" /></Transpose></Globals>
              <Operator.0><IsOn><Manual Value="true" /></IsOn><Volume><Manual Value="1" /></Volume></Operator.0>
              <Operator.1><IsOn><Manual Value="true" /></IsOn><Volume><Manual Value="0.5" /></Volume>
                <Tune><Coarse><Manual Value="3" /></Coarse><Fine><Manual Value="500" /></Fine></Tune>
                <Feedback><Manual Value="50" /></Feedback></Operator.1>
            </Operator>
            <GlueCompressor Id="1">
              <On><Manual Value="true" /></On>
              <Threshold><Manual Value="-20" /></Threshold>
              <Ratio><Manual Value="2" /></Ratio>
              <Release><Manual Value="6" /></Release>
              <PeakClipIn><Manual Value="true" /></PeakClipIn>
            </GlueCompressor>
            <BeatRepeat Id="2">
              <On><Manual Value="true" /></On>
              <Interval><Manual Value="3" /></Interval>
              <Chance><Manual Value="0.5" /></Chance>
            </BeatRepeat>
          </Devices></DeviceChain></DeviceChain>
        </MidiTrack></Tracks></LiveSet></Ableton>"#;
        use crate::devices::Settings;
        let set = parse(xml, Path::new("/sets")).unwrap();
        let [fm, glue, repeat] = &set.tracks[0].devices[..] else {
            panic!("{:?}", set.tracks[0].devices);
        };
        assert_eq!(fm.name, "Bell (Operator)");
        let Some(Settings::Fm(f)) = &fm.builtin else {
            panic!("no FM: {fm:?}");
        };
        let v = f.voice();
        assert_eq!(opendj_plugin_host::fm::voice_name(&v), "Bell");
        // Two operators sound (one heard, one modulating), feedback on.
        assert_eq!(v[117], 36);
        assert!(v[111] & 7 > 0);
        let Some(Settings::Compressor(c)) = &glue.builtin else {
            panic!("no Glue: {glue:?}");
        };
        assert!(c.glue && c.soft_clip);
        assert_eq!((c.ratio, c.release_ms), (10.0, 0.0));
        assert!((crate::devices::db(c.threshold) + 20.0).abs() < 1e-3);
        let Some(Settings::BeatRepeat(b)) = &repeat.builtin else {
            panic!("no Beat Repeat: {repeat:?}");
        };
        assert_eq!((b.interval, b.chance), (3, 0.5));
    }

    #[test]
    fn racks_with_several_chains() {
        let xml = r#"<Ableton><LiveSet><Tracks><MidiTrack Id="1">
          <Name><EffectiveName Value="Split" /></Name>
          <DeviceChain><DeviceChain><Devices>
            <InstrumentGroupDevice Id="0">
              <On><Manual Value="true" /></On>
              <MacroControls.0><Manual Value="63.5" /></MacroControls.0>
              <MacroDisplayNames.0 Value="Tone" />
              <Branches>
                <InstrumentBranch Id="0">
                  <Name><EffectiveName Value="Low" /></Name>
                  <DeviceChain><MidiToAudioDeviceChain><Devices>
                    <StereoGain Id="1">
                      <On><KeyMidi><Channel Value="16" /><NoteOrController Value="1" /></KeyMidi><Manual Value="true" /><MidiControllerRange><Min Value="0" /><Max Value="1" /></MidiControllerRange></On>
                      <Gain><KeyMidi><Channel Value="16" /><NoteOrController Value="0" /></KeyMidi><Manual Value="0.5" /><MidiControllerRange><Min Value="0.25" /><Max Value="1" /></MidiControllerRange></Gain>
                      <Width><KeyMidi><Channel Value="3" /><NoteOrController Value="0" /></KeyMidi><Manual Value="1" /><MidiControllerRange><Min Value="0" /><Max Value="2" /></MidiControllerRange></Width>
                    </StereoGain>
                  </Devices></MidiToAudioDeviceChain></DeviceChain>
                  <ZoneSettings><KeyRange><Min Value="0" /><Max Value="59" /></KeyRange></ZoneSettings>
                  <MixerDevice><Volume><Manual Value="0.5" /></Volume><Panorama><Manual Value="-0.5" /></Panorama></MixerDevice>
                </InstrumentBranch>
                <InstrumentBranch Id="1">
                  <Name><EffectiveName Value="High" /></Name>
                  <DeviceChain><MidiToAudioDeviceChain><Devices /></MidiToAudioDeviceChain></DeviceChain>
                  <ZoneSettings><KeyRange><Min Value="60" /><Max Value="127" /></KeyRange><VelocityRange><Min Value="64" /><Max Value="127" /></VelocityRange></ZoneSettings>
                  <MixerDevice><Speaker><Manual Value="false" /></Speaker></MixerDevice>
                </InstrumentBranch>
              </Branches>
            </InstrumentGroupDevice>
          </Devices></DeviceChain></DeviceChain>
        </MidiTrack></Tracks></LiveSet></Ableton>"#;
        let set = parse(xml, Path::new("/sets")).unwrap();
        let d = &set.tracks[0].devices[0];
        let Some(crate::devices::Settings::Rack(r)) = &d.builtin else {
            panic!("no rack: {d:?}");
        };
        assert_eq!(d.name, "Instrument Rack");
        assert_eq!(r.kind, crate::rack::Kind::Instrument);
        assert_eq!(r.macros[0].name, "Tone");
        assert!((r.macros[0].value - 0.5).abs() < 1e-6);
        let [low, high] = &r.branches[..] else {
            panic!("{:?}", r.branches);
        };
        assert_eq!((low.name.as_str(), low.keys), ("Low", (0, 59)));
        assert_eq!(low.devices[0].name, "Utility");
        assert!((low.volume_db + 6.0206).abs() < 1e-3);
        assert_eq!(low.pan, -0.5);
        // Macro 1 turns the Utility's gain over the range Live gave it (a
        // MIDI mapping on another channel is no macro's); macro 2 its on
        // switch.
        let [gain] = &r.macros[0].targets[..] else {
            panic!("{:?}", r.macros[0].targets);
        };
        let utility = low.devices[0].builtin.as_ref().unwrap().params();
        assert_eq!((gain.branch, gain.device), (0, 0));
        assert_eq!(utility[gain.param as usize].name, "Gain");
        assert!(gain.low < utility[gain.param as usize].value && gain.high > gain.low);
        let [on] = &r.macros[1].targets[..] else {
            panic!("{:?}", r.macros[1].targets);
        };
        assert_eq!(
            (on.param as usize, on.low, on.high),
            (crate::rack::ON, 0.0, 1.0)
        );
        assert_eq!(
            (high.keys, high.velocities, high.on),
            ((60, 127), (64, 127), false)
        );
        assert!(crate::control::is_instrument(d));
    }

    #[test]
    fn routings() {
        assert_eq!(audio_in("AudioIn/External/M2"), Some((2, false)));
        assert_eq!(audio_in("AudioIn/External/S1"), Some((2, true)));
        assert_eq!(audio_in("AudioIn/None"), None);
        assert_eq!(audio_to("AudioOut/Main"), AudioTo::Main);
        assert_eq!(audio_to("AudioOut/None"), AudioTo::SendsOnly);
        assert_eq!(midi_from("MidiIn/External.All/3"), (MidiFrom::All, Some(3)));
        assert_eq!(midi_from("MidiIn/None"), (MidiFrom::None, None));
        assert_eq!(
            midi_from("MidiIn/External.Dev:KOMPLETE KONTROL M32{17CC-1860-0-in-0}/-1"),
            (MidiFrom::Port("KOMPLETE KONTROL M32".into()), None)
        );
        assert_eq!(midi_to("MidiOut/None"), None);
        assert_eq!(
            midi_to("MidiOut/External.Dev:MiniFreak{1}/1"),
            Some(("MiniFreak".into(), 1))
        );
    }

    /// A small set in Live 12's layout: an audio track with a warped
    /// recording and a MIDI track with a Drum Rack and a clip.
    const SET: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Ableton MajorVersion="5" MinorVersion="12.0_12402" Creator="Ableton Live 12.4.2">
<LiveSet>
<Tracks>
  <AudioTrack Id="1">
    <Name><EffectiveName Value="1 Mic" /></Name>
    <Color Value="2" />
    <DeviceChain>
      <AudioInputRouting><Target Value="AudioIn/External/M0" /></AudioInputRouting>
      <AudioOutputRouting><Target Value="AudioOut/External/S1" /></AudioOutputRouting>
      <Mixer><Volume><Manual Value="1" /></Volume><Pan><Manual Value="-0.5" /></Pan></Mixer>
      <MainSequencer><ClipSlotList>
        <ClipSlot Id="0"><ClipSlot><Value>
          <AudioClip Id="0" Time="0">
            <Name Value="Take 1" />
            <Loop><LoopStart Value="0" /><LoopEnd Value="16" /><StartRelative Value="4" /><LoopOn Value="true" /></Loop>
            <IsWarped Value="true" />
            <PitchCoarse Value="-3" /><PitchFine Value="25" />
            <SampleVolume Value="0.5" />
            <SampleRef><FileRef><RelativePath Value="Samples/Recorded/take.wav" /><Path Value="/nowhere/take.wav" /></FileRef></SampleRef>
            <WarpMarkers><WarpMarker Id="0" SecTime="0" BeatTime="0" /><WarpMarker Id="1" SecTime="0.5" BeatTime="1" /></WarpMarkers>
          </AudioClip>
        </Value></ClipSlot></ClipSlot>
        <ClipSlot Id="1"><ClipSlot><Value /></ClipSlot></ClipSlot>
      </ClipSlotList><MonitoringEnum Value="0" /><Recorder><IsArmed Value="true" /></Recorder></MainSequencer>
      <DeviceChain><Devices>
        <AudioEffectGroupDevice Id="9"><Branches><AudioEffectBranch Id="0"><DeviceChain><AudioToAudioDeviceChain><Devices>
          <Eq8 Id="2"><UserName Value="" /></Eq8>
        </Devices></AudioToAudioDeviceChain></DeviceChain></AudioEffectBranch></Branches></AudioEffectGroupDevice>
        <AuPluginDevice Id="3"><On><Manual Value="false" /></On><PluginDesc><AuPluginInfo>
          <ComponentType Value="1635083896" /><ComponentSubType Value="926044743" /><ComponentManufacturer Value="1094798689" />
          <Name Value="ValhallaVintageVerb" /><Manufacturer Value="Valhalla DSP, LLC" />
          <Preset><AuPreset Id="1"><Buffer>3C3F786D
            6C3E</Buffer></AuPreset></Preset>
        </AuPluginInfo></PluginDesc></AuPluginDevice>
      </Devices></DeviceChain>
    </DeviceChain>
  </AudioTrack>
  <MidiTrack Id="4">
    <Name><EffectiveName Value="808 Core Kit" /></Name>
    <Color Value="12" />
    <DeviceChain>
      <MidiInputRouting><Target Value="MidiIn/External.Dev:Arturia KeyLab Essential 61 (MIDI In){1C75}/-1" /></MidiInputRouting>
      <Mixer><Volume><Manual Value="0.5" /></Volume><Pan><Manual Value="0" /></Pan></Mixer>
      <MainSequencer><ClipSlotList>
        <ClipSlot Id="0"><ClipSlot><Value>
          <MidiClip Id="1" Time="0">
            <Name Value="" />
            <Color Value="12" />
            <LaunchMode Value="3" /><LaunchQuantisation Value="8" /><Legato Value="true" />
            <FollowAction><FollowTime Value="8" /><IsLinked Value="false" /><LoopIterations Value="1" />
              <FollowActionA Value="9" /><FollowActionB Value="8" /><FollowChanceA Value="75" /><FollowChanceB Value="25" />
              <JumpIndexA Value="2" /><JumpIndexB Value="1" /><FollowActionEnabled Value="true" /></FollowAction>
            <Loop><LoopStart Value="0" /><LoopEnd Value="4" /><LoopOn Value="true" /></Loop>
            <Notes><KeyTracks>
              <KeyTrack Id="0"><Notes>
                <MidiNoteEvent Time="0" Duration="0.25" Velocity="127" IsEnabled="true" Probability="1" />
                <MidiNoteEvent Time="2" Duration="0.25" Velocity="64" IsEnabled="true" Probability="0.5" />
                <MidiNoteEvent Time="3" Duration="0.25" Velocity="64" IsEnabled="false" />
              </Notes><MidiKey Value="36" /></KeyTrack>
            </KeyTracks></Notes>
          </MidiClip>
        </Value></ClipSlot></ClipSlot>
      </ClipSlotList></MainSequencer>
      <DeviceChain><Devices>
        <DrumGroupDevice Id="5"><UserName Value="808 Core Kit" /><Branches>
          <DrumBranch Id="0"><Name><EffectiveName Value="Closed Hi Hat" /></Name>
            <DeviceChain><MidiToAudioDeviceChain><Devices><InstrumentGroupDevice Id="1"><Branches><InstrumentBranch Id="0">
              <DeviceChain><MidiToAudioDeviceChain><Devices><OriginalSimpler Id="2">
                <Player><MultiSampleMap><SampleParts><MultiSamplePart Id="0">
                  <SampleStart Value="0" /><SampleEnd Value="48000" />
                  <SampleRef><FileRef><RelativePath Value="Samples/One Shots/Drums/Hihat/Hihat Closed 808.aif" /><Path Value="/nowhere/Hihat Closed 808.aif" /><LivePackName Value="Core Library" /></FileRef><DefaultSampleRate Value="96000" /></SampleRef>
                </MultiSamplePart></SampleParts></MultiSampleMap></Player>
                <Pitch><TransposeKey><Manual Value="-12" /></TransposeKey><TransposeFine><Manual Value="50" /></TransposeFine></Pitch>
                <VolumeAndPan><Volume><Manual Value="-6" /></Volume><Panorama><Manual Value="0.25" /></Panorama><VolumeVelScale><Manual Value="0.5" /></VolumeVelScale></VolumeAndPan>
              </OriginalSimpler></Devices></MidiToAudioDeviceChain></DeviceChain>
              <MixerDevice><Speaker><Manual Value="true" /></Speaker><Volume><Manual Value="0.5" /></Volume><Panorama><Manual Value="0" /></Panorama></MixerDevice>
            </InstrumentBranch></Branches></InstrumentGroupDevice></Devices></MidiToAudioDeviceChain></DeviceChain>
            <MixerDevice><Speaker><Manual Value="true" /></Speaker><Volume><Manual Value="1" /></Volume><Panorama><Manual Value="0.5" /></Panorama></MixerDevice>
            <BranchInfo><ReceivingNote Value="86" /><ChokeGroup Value="1" /></BranchInfo>
          </DrumBranch>
        </Branches></DrumGroupDevice>
        <PluginDevice Id="6"><PluginDesc><Vst3PluginInfo>
          <Uid><Fields.0 Value="-1412567295" /><Fields.1 Value="1" /><Fields.2 Value="2" /><Fields.3 Value="3" /></Uid>
          <DeviceType Value="2" /><Name Value="TONE3000" />
          <Preset><Vst3Preset Id="2"><ProcessorState>0102</ProcessorState><ControllerState /></Vst3Preset></Preset>
        </Vst3PluginInfo></PluginDesc></PluginDevice>
        <InstrumentVector Id="8" />
      </Devices></DeviceChain>
    </DeviceChain>
  </MidiTrack>
  <ReturnTrack Id="7"><Name><EffectiveName Value="A-Reverb" /></Name><Color Value="25" /></ReturnTrack>
</Tracks>
<MainTrack><DeviceChain><Mixer><Tempo><Manual Value="99.5" /></Tempo></Mixer></DeviceChain></MainTrack>
<Scenes><Scene Id="0"><Name Value="Intro" /><Color Value="-1" /></Scene><Scene Id="1"><Name Value="" /><Color Value="12" /></Scene></Scenes>
</LiveSet>
</Ableton>"#;

    #[test]
    fn reads_scenes_and_launch_settings() {
        use crate::clip::{Follow, FollowAction, Launch, LaunchMode};
        let set = parse(SET, Path::new("/sets")).expect("parses");
        assert_eq!(set.scene_list.len(), 2);
        assert_eq!(
            (set.scene_list[0].name.as_str(), set.scene_list[0].color),
            ("Intro", None)
        );
        assert_eq!(set.scene_list[1].color, Some(color(12)));
        let clip = set.tracks[1].slots[0].as_ref().expect("clip");
        assert_eq!(clip.color, Some(color(12)));
        assert_eq!(
            clip.launch,
            Launch {
                mode: LaunchMode::Repeat,
                quantize: Some(1.0),
                legato: true,
                follow: Some(Follow {
                    after: 8.0,
                    times: 1,
                    a: FollowAction::Jump(1),
                    b: FollowAction::Other,
                    chance_a: 0.75,
                }),
            }
        );
        assert!(set.tracks[0].slots[0].as_ref().unwrap().launch.is_default());
    }

    #[test]
    fn reads_tracks_clips_and_devices() {
        let set = parse(SET, Path::new("/sets")).expect("parses");
        assert_eq!(set.tempo, 99.5);
        assert_eq!(set.scenes, 2);
        assert_eq!(set.returns, vec![("A-Reverb".to_string(), 0xB677C6)]);
        let [mic, kit] = &set.tracks[..] else {
            panic!("two tracks")
        };
        assert_eq!(
            (mic.name.as_str(), mic.sound, mic.color),
            ("Mic", Sound::Audio, Some(0xCC9927))
        );
        assert_eq!(mic.io.input_text(true), "In 1");
        assert_eq!(
            (mic.io.monitor, mic.io.armed, mic.io.audio_to),
            (Monitoring::In, true, AudioTo::Ext(2))
        );
        assert_eq!(mic.pan, 0.25);
        assert!((mic.volume.unwrap() - crate::control::UNITY).abs() < 1e-4);
        let devices: Vec<(&str, &str)> = mic
            .devices
            .iter()
            .map(|d| (d.name.as_str(), d.kind.as_str()))
            .collect();
        // The one-chain rack opens up into its devices.
        assert_eq!(
            devices,
            [("EQ Eight", "Live"), ("ValhallaVintageVerb", "AU")]
        );
        let verb = &mic.devices[1];
        assert!(!verb.on && mic.devices[0].on);
        let p = verb.plugin.as_ref().expect("a plug-in");
        assert_eq!(p.format, PluginFormat::Au("aufx:72RG:AAMa".into()));
        assert_eq!(p.state.as_deref().map(Vec::as_slice), Some(&b"<?xml>"[..]));
        let take = mic.slots[0].as_ref().expect("a recording");
        let audio = take.audio.as_ref().unwrap();
        assert_eq!((take.beats, audio.gain), (16.0, 0.5));
        // Its start marker, a bar into the loop, and its transposition.
        assert_eq!(
            (audio.begin, audio.pitch, audio.once),
            (Some(4.0), -2.75, false)
        );
        assert_eq!(audio.path, Path::new("/sets/Samples/Recorded/take.wav"));
        // Two beats a second, extended past the last marker.
        assert_eq!(audio.seconds(4.0, 99.5), (2.0, 0.5));
        assert!(mic.slots[1].is_none());

        assert_eq!(kit.sound, Sound::Drums("Analog"));
        assert_eq!(
            kit.io.midi_from,
            MidiFrom::Port("Arturia KeyLab Essential 61".into())
        );
        assert_eq!(
            (kit.io.midi_channel, kit.io.monitor),
            (None, Monitoring::Auto)
        );
        assert_eq!(kit.io.audio_in, None);
        assert!(matches!(
            mic.devices[0].builtin,
            Some(crate::devices::Settings::Eq8(_))
        ));
        let rack = kit.kit.as_ref().expect("a Drum Rack");
        let [hat] = &rack.pads[..] else {
            panic!("one pad")
        };
        assert_eq!(
            (hat.note, hat.name.as_str(), hat.choke),
            (42, "Closed Hi Hat", 1)
        );
        assert!((hat.gain - 0.5 * 10f32.powf(-6.0 / 20.0)).abs() < 1e-4);
        assert_eq!((hat.pan, hat.transpose, hat.velocity), (0.75, -11.5, 0.5));
        assert_eq!((hat.start, hat.end), (0.0, Some(0.5)));
        assert!(hat.on);
        assert_eq!(kit.devices[0].name, "808 Core Kit (Drum Rack)");
        assert_eq!(kit.devices[1].kind, "VST3");
        let tone = kit.devices[1].plugin.as_ref().expect("a plug-in");
        assert_eq!(
            tone.format,
            PluginFormat::Vst3("ABCDEF01000000010000000200000003".into())
        );
        assert!(!tone.instrument);
        assert_eq!(
            tone.state.as_deref().map(Vec::as_slice),
            Some(&opendj_plugin_host::presets::pack_states(&[1, 2], &[])[..])
        );
        // Wavetable: the built-in one plays it.
        let wt = &kit.devices[2];
        assert_eq!(wt.name, "Wavetable");
        assert!(wt.plugin.is_none());
        assert!(matches!(
            wt.builtin,
            Some(crate::devices::Settings::Wavetable(_))
        ));
        let clip = kit.slots[0].as_ref().unwrap();
        assert_eq!(
            (clip.name.as_str(), clip.beats, clip.notes.len()),
            ("MIDI", 4.0, 3)
        );
        assert_eq!(clip.notes[1].chance, 0.5);
        assert_eq!(clip.notes[0].velocity, 1.0);
        // A deactivated note is kept, silent.
        assert!(clip.notes[2].muted && !clip.notes[1].muted);
        assert_eq!(clip.playable().notes.len(), 2);
    }

    #[test]
    fn reads_gzipped_files() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("als-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.als");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(SET.as_bytes()).unwrap();
        std::fs::write(&path, gz.finish().unwrap()).unwrap();
        let set = read(&path).expect("reads");
        assert_eq!(set.tracks.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
