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
    PluginRef, Sound, Track, MAX_TRACKS, SCENES,
};

/// What the studio takes from a Live set.
pub struct LiveSet {
    pub tempo: f64,
    pub tracks: Vec<Track>,
    /// Return tracks: name and colour.
    pub returns: Vec<(String, u32)>,
    /// Scenes in the set (the studio shows the first eight).
    pub scenes: usize,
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
    let scenes =
        child(set, "Scenes").map_or(SCENES, |s| s.children().filter(Node::is_element).count());
    let mut left_out = Vec::new();
    if scenes > SCENES {
        left_out.push(format!("scenes {} to {scenes}", SCENES + 1));
    }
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
                    tempo,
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
    tempo: f64,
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
    let mut track = Track::new(&name, sound, vec![None; SCENES]);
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
                if s >= SCENES {
                    continue;
                }
                track.slots[s] = if clip.has_tag_name("MidiClip") {
                    midi_clip(clip)
                } else {
                    audio_clip(clip, tempo, folder)
                };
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
    let live = match tag {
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
        "StereoGain" => "Utility",
        "SpectrumAnalyzer" => "Spectrum",
        "MidiScale" => "Scale",
        "MidiChord" => "Chord",
        "DrumBuss" => "Drum Buss",
        "OriginalSimpler" => "Simpler",
        "InstrumentVector" => "Wavetable",
        "MultiSampler" => "Sampler",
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

/// The studio's own device for a Live device it matches, with the set's
/// settings.
fn builtin(d: Node) -> Option<crate::devices::Settings> {
    use crate::devices::*;
    use crate::fx;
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
        }),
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
        "InstrumentVector" => Settings::Wavetable(wavetable(d)),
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
            <Loop><LoopStart Value="0" /><LoopEnd Value="16" /><LoopOn Value="true" /></Loop>
            <IsWarped Value="true" />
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
<Scenes><Scene Id="0" /><Scene Id="1" /></Scenes>
</LiveSet>
</Ableton>"#;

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
