//! Writes the Arrangement as an Ableton Live set (.als), in Live 11's
//! format, which Live 11 and Live 12 both open.
//!
//! Live checks its sets strictly, so the writer starts from a set Live
//! 11.3 saved (in `als_write/`, from the MIT-licensed AudioLab project's
//! template, cut into parts with its sample paths taken out; the MIDI
//! track from the MIT-licensed Max device tools' Live 11.3 test set, with
//! the audio track's mixer and clip slots) and fills in:
//!
//! - an audio track per audio track, with its name, colour, volume, pan
//!   and mute, and its Arrangement clips: warped through the clip's warp
//!   markers, looped or not, with their fades and gain;
//! - the volume and pan lanes as automation;
//! - each DJ Mixer as Live devices: Utility (trim and channel fader),
//!   EQ Three (the three bands; a killed band at the bottom) and two Auto
//!   Filters (the low-pass and high-pass halves of the filter knob), with
//!   their lanes;
//! - a MIDI track per note track, its clips as MIDI clips (notes by key,
//!   velocity, chance, deactivated notes, loop);
//! - the tempo and its lane, and the locators.
//!
//! What Live has no counterpart for here (the built-in sounds, DJ FX,
//! plug-ins and the other built-in devices) is left out and listed.

use std::fmt::Write as _;
use std::path::Path;

use crate::arrangement::{value_at, Lane, Placed, Point, Target, Timeline};
use crate::clip::{Sound, Track};
use crate::devices::Settings;
use crate::dj_mixer::{self, DjMixerSettings};

const HEAD: &str = include_str!("als_write/head.xml");
const TRACK: &str = include_str!("als_write/track.xml");
const MIDI_TRACK: &str = include_str!("als_write/midi_track.xml");
const RETURNS: &str = include_str!("als_write/returns.xml");
const TAIL: &str = include_str!("als_write/tail.xml");

/// Where Live's automation starts: a value before the song, as Live
/// writes its first event.
const BEFORE: f64 = -63_072_000.0;
/// Pointee and target ids we hand out start above the template's.
const FIRST_ID: u32 = 30_000;
/// Live's volume range (linear), and the EQ Three's band gains.
const LIVE_GAIN: (f64, f64) = (0.000_316_227_757_1, 1.995_262_38);

/// What a written set left out, for the status line.
pub type LeftOut = Vec<String>;

/// Writes the set to `path`, gzipped as Live saves it.
pub fn write(
    path: &Path,
    tracks: &[Track],
    timeline: &Timeline,
    tempo: f64,
) -> Result<LeftOut, String> {
    use std::io::Write;
    let (xml, left_out) = to_xml(tracks, timeline, tempo);
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    gz.write_all(xml.as_bytes())
        .and_then(|_| gz.finish().map(|_| ()))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(left_out)
}

/// Fresh ids for automation targets, modulation targets and pointees.
struct Ids(u32);

impl Ids {
    fn next(&mut self) -> u32 {
        self.0 += 1;
        self.0
    }
}

/// The set as Live's XML, and what was left out.
pub fn to_xml(tracks: &[Track], timeline: &Timeline, tempo: f64) -> (String, LeftOut) {
    let mut ids = Ids(FIRST_ID);
    let mut left_out = Vec::new();
    let mut body = String::new();
    for (i, t) in tracks.iter().enumerate() {
        body.push_str(&track(i, t, tempo, &mut ids, &mut left_out));
    }
    let tempo_events = timeline
        .tempo
        .iter()
        .enumerate()
        .map(|(k, p)| float_event(k + 2, p.beat, p.value as f64))
        .collect::<String>();
    let locators = timeline
        .locators
        .iter()
        .enumerate()
        .map(|(k, l)| {
            format!(
                "<Locator Id=\"{k}\"><LomId Value=\"0\" /><Time Value=\"{}\" /><Name Value=\"{}\" /><Annotation Value=\"\" /><IsSongStart Value=\"false\" /></Locator>",
                num(l.beat),
                esc(&l.name)
            )
        })
        .collect::<String>();
    let first_tempo = timeline.tempo.first().map_or(tempo, |p| p.value as f64);
    let tail = TAIL
        .replace("@TEMPO@", &num(first_tempo))
        .replace(
            "@TEMPO_EVENTS@",
            &(float_event(1, BEFORE, first_tempo) + &tempo_events),
        )
        .replace("@LOCATORS@", &locators);
    let head = HEAD.replace("@NEXT@", &(ids.next() + 1000).to_string());
    left_out.sort();
    left_out.dedup();
    (format!("{head}{body}{RETURNS}{tail}"), left_out)
}

/// A number as Live writes it.
fn num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// `text` for an XML attribute.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn float_event(id: usize, time: f64, value: f64) -> String {
    format!(
        "<FloatEvent Id=\"{id}\" Time=\"{}\" Value=\"{}\" />",
        num(time),
        num(value)
    )
}

/// An automation envelope on `pointee` with these events.
fn envelope(id: usize, pointee: u32, events: &str) -> String {
    format!(
        "<AutomationEnvelope Id=\"{id}\"><EnvelopeTarget><PointeeId Value=\"{pointee}\" /></EnvelopeTarget><Automation><Events>{events}</Events><AutomationTransformViewState><IsTransformPending Value=\"false\" /><TimeAndValueTransforms /></AutomationTransformViewState></Automation></AutomationEnvelope>"
    )
}

/// Float events for a lane's points, the first value before the song.
fn float_events(points: &[(f64, f64)]) -> String {
    let Some(first) = points.first() else {
        return String::new();
    };
    std::iter::once((BEFORE, first.1))
        .chain(points.iter().copied())
        .enumerate()
        .map(|(k, (t, v))| float_event(k + 1, t, v))
        .collect()
}

/// The nearest of Live's 70 colours to `rgb`.
fn live_color(rgb: Option<u32>) -> usize {
    let Some(rgb) = rgb else { return 13 };
    let part = |c: u32, s: u32| ((c >> s) & 0xff) as i32;
    crate::als::PALETTE
        .iter()
        .enumerate()
        .min_by_key(|(_, &p)| {
            (0..3)
                .map(|k| (part(p, k * 8) - part(rgb, k * 8)).pow(2))
                .sum::<i32>()
        })
        .map_or(13, |(i, _)| i)
}

/// A track's fader position (0..1) as Live's linear volume.
fn live_volume(position: f32) -> f64 {
    (crate::control::fader_gain(position) as f64).clamp(LIVE_GAIN.0, LIVE_GAIN.1)
}

fn track(index: usize, t: &Track, tempo: f64, ids: &mut Ids, left_out: &mut LeftOut) -> String {
    let (vol_at, pan_at, spk_at) = (ids.next(), ids.next(), ids.next());
    let mut envelopes = String::new();
    let mut env_id = 0;
    let mut add_envelope = |pointee: u32, events: String, out: &mut String| {
        if !events.is_empty() {
            out.push_str(&envelope(env_id, pointee, &events));
            env_id += 1;
        }
    };
    for lane in &t.automation {
        match lane.target {
            Target::Volume => add_envelope(
                vol_at,
                float_events(&lane_series(lane, live_volume)),
                &mut envelopes,
            ),
            Target::Pan => add_envelope(
                pan_at,
                float_events(&lane_series(lane, |v| {
                    (v as f64 * 2.0 - 1.0).clamp(-1.0, 1.0)
                })),
                &mut envelopes,
            ),
            _ => {}
        }
    }
    // The devices, and their lanes.
    let mut devices = String::new();
    for (d, info) in t.devices.iter().enumerate() {
        match &info.builtin {
            Some(Settings::DjMixer(m)) => {
                let lanes: Vec<&Lane> = t
                    .automation
                    .iter()
                    .filter(|l| matches!(l.target, Target::Device { device, .. } if device == d))
                    .collect();
                for (xml, pointee, events) in dj_mixer_devices(m, &lanes, ids, info.on) {
                    devices.push_str(&xml);
                    for (p, e) in pointee.into_iter().zip(events) {
                        add_envelope(p, e, &mut envelopes);
                    }
                }
            }
            _ => left_out.push(format!("{}: {}", t.name, info.name)),
        }
    }
    let audio = t.sound == Sound::Audio;
    if !audio && !t.devices.iter().any(crate::control::is_instrument) {
        left_out.push(format!("{}: its {} sound", t.name, sound_name(t.sound)));
    }
    // A scratch played from the track runs backwards, which Live's warp
    // can't: it's left out.
    let scratch = |p: &&Placed| p.clip.audio.as_ref().is_some_and(|a| a.vinyl);
    if t.arrangement.iter().any(|p| scratch(&p)) {
        left_out.push(format!("{}: scratches", t.name));
    }
    let clips = t
        .arrangement
        .iter()
        .filter(|p| p.clip.audio.is_some() == audio && !scratch(p))
        .enumerate()
        .map(|(k, p)| {
            if audio {
                audio_clip(k, p, t.color, tempo)
            } else {
                midi_clip(k, p, t.color)
            }
        })
        .collect::<String>();
    let mut xml = if audio { TRACK } else { MIDI_TRACK }
        .replace("@TRACK@", &(100 + index).to_string())
        .replace("@NAME@", &esc(&t.name))
        .replace("@COLOR@", &live_color(t.color).to_string())
        .replace(
            "@VOLUME@",
            &num(live_volume(
                t.volume.unwrap_or(crate::recording::fader_position(1.0)),
            )),
        )
        .replace("@PAN@", &num((t.pan as f64 * 2.0 - 1.0).clamp(-1.0, 1.0)))
        .replace("@SPEAKER@", if t.muted { "false" } else { "true" })
        .replace("@VOL_AT@", &vol_at.to_string())
        .replace("@PAN_AT@", &pan_at.to_string())
        .replace("@SPK_AT@", &spk_at.to_string())
        .replace("@ENVELOPES@", &envelopes)
        .replace("@DEVICES@", &devices)
        .replace("@CLIPS@", &clips);
    while let Some(i) = xml.find("@ID@") {
        xml.replace_range(i..i + 4, &ids.next().to_string());
    }
    xml
}

/// A lane's points as (beat, Live value).
fn lane_series(lane: &Lane, f: impl Fn(f32) -> f64) -> Vec<(f64, f64)> {
    lane.points.iter().map(|p| (p.beat, f(p.value))).collect()
}

fn audio_clip(id: usize, p: &Placed, color: Option<u32>, tempo: f64) -> String {
    let Some(a) = p.clip.audio.as_ref() else {
        return String::new();
    };
    let (loop_start, loop_end, start_relative) = if p.looped {
        (a.start, a.start + p.clip.beats, p.offset)
    } else {
        (p.offset, p.offset + p.length, 0.0)
    };
    // Its warp markers: Live needs two at least.
    let mut warp: Vec<(f64, f64)> = a.warp.clone();
    if warp.len() < 2 {
        warp = vec![(0.0, 0.0), (1.0, 60.0 / tempo.max(1.0))];
    }
    let markers = warp
        .iter()
        .enumerate()
        .map(|(k, (beat, sec))| {
            format!(
                "<WarpMarker Id=\"{k}\" SecTime=\"{}\" BeatTime=\"{}\" />",
                num(*sec),
                num(*beat)
            )
        })
        .collect::<String>();
    let (frames, rate) = file_frames(&a.path);
    let size = std::fs::metadata(&a.path).map_or(0, |m| m.len());
    let path = esc(&a.path.to_string_lossy().replace('\\', "/"));
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<AudioClip Id="{id}" Time="{start}"><LomId Value="0" /><LomIdView Value="0" /><CurrentStart Value="{start}" /><CurrentEnd Value="{end}" /><Loop><LoopStart Value="{ls}" /><LoopEnd Value="{le}" /><StartRelative Value="{sr}" /><LoopOn Value="{looped}" /><OutMarker Value="{le}" /><HiddenLoopStart Value="{ls}" /><HiddenLoopEnd Value="{le}" /></Loop><Name Value="{name}" /><Annotation Value="" /><Color Value="{color}" /><LaunchMode Value="0" /><LaunchQuantisation Value="0" /><TimeSignature><TimeSignatures><RemoteableTimeSignature Id="0"><Numerator Value="4" /><Denominator Value="4" /><Time Value="0" /></RemoteableTimeSignature></TimeSignatures></TimeSignature><Envelopes><Envelopes /></Envelopes><ScrollerTimePreserver><LeftTime Value="0" /><RightTime Value="0" /></ScrollerTimePreserver><TimeSelection><AnchorTime Value="0" /><OtherTime Value="0" /></TimeSelection><Legato Value="false" /><Ram Value="false" /><GrooveSettings><GrooveId Value="-1" /></GrooveSettings><Disabled Value="false" /><VelocityAmount Value="0" /><FollowAction><FollowTime Value="4" /><IsLinked Value="true" /><LoopIterations Value="1" /><FollowActionA Value="4" /><FollowActionB Value="0" /><FollowChanceA Value="100" /><FollowChanceB Value="0" /><JumpIndexA Value="1" /><JumpIndexB Value="1" /><FollowActionEnabled Value="false" /></FollowAction><Grid><FixedNumerator Value="1" /><FixedDenominator Value="16" /><GridIntervalPixel Value="20" /><Ntoles Value="2" /><SnapToGrid Value="true" /><Fixed Value="false" /></Grid><FreezeStart Value="0" /><FreezeEnd Value="0" /><IsWarped Value="true" /><TakeId Value="1" /><SampleRef><FileRef><RelativePathType Value="0" /><RelativePath Value="" /><Path Value="{path}" /><Type Value="1" /><LivePackName Value="" /><LivePackId Value="" /><OriginalFileSize Value="{size}" /><OriginalCrc Value="0" /></FileRef><LastModDate Value="0" /><SourceContext /><SampleUsageHint Value="0" /><DefaultDuration Value="{frames}" /><DefaultSampleRate Value="{rate}" /></SampleRef><Onsets><UserOnsets /><HasUserOnsets Value="false" /></Onsets><WarpMode Value="4" /><GranularityTones Value="30" /><GranularityTexture Value="65" /><FluctuationTexture Value="25" /><TransientResolution Value="6" /><TransientLoopMode Value="2" /><TransientEnvelope Value="100" /><ComplexProFormants Value="100" /><ComplexProEnvelope Value="128" /><Sync Value="true" /><HiQ Value="true" /><Fade Value="true" /><Fades><FadeInLength Value="{fi}" /><FadeOutLength Value="{fo}" /><ClipFadesAreInitialized Value="true" /><CrossfadeInState Value="0" /><FadeInCurveSkew Value="0" /><FadeInCurveSlope Value="0" /><FadeOutCurveSkew Value="0" /><FadeOutCurveSlope Value="0" /><IsDefaultFadeIn Value="{dfi}" /><IsDefaultFadeOut Value="{dfo}" /></Fades><PitchCoarse Value="{coarse}" /><PitchFine Value="{fine}" /><SampleVolume Value="{gain}" /><WarpMarkers>{markers}</WarpMarkers><SavedWarpMarkersForStretched /><MarkersGenerated Value="false" /><IsSongTempoMaster Value="false" /></AudioClip>"#,
        start = num(p.start),
        end = num(p.end()),
        ls = num(loop_start),
        le = num(loop_end),
        sr = num(start_relative),
        looped = p.looped,
        name = esc(&p.clip.name),
        color = live_color(color),
        fi = num(p.fade_in),
        fo = num(p.fade_out),
        dfi = p.fade_in == 0.0,
        dfo = p.fade_out == 0.0,
        gain = num(a.gain as f64),
        coarse = num(a.pitch.round() as f64),
        fine = num(((a.pitch - a.pitch.round()) * 100.0).round() as f64),
    );
    s
}

/// What a MIDI track's built-in sound is called, for the left-out list.
fn sound_name(sound: Sound) -> &'static str {
    match sound {
        Sound::Drums(kit) => kit,
        Sound::Bass => "Bass",
        Sound::Pad => "Pad",
        Sound::Lead => "Lead",
        Sound::Audio => "audio",
    }
}

/// A note clip as Live's MidiClip: its notes by key, and its loop.
fn midi_clip(id: usize, p: &Placed, color: Option<u32>) -> String {
    let c = &p.clip;
    let (loop_start, loop_end, start_relative) = if p.looped {
        (c.loop_start, c.loop_start + c.beats, p.offset)
    } else {
        (p.offset, p.offset + p.length, 0.0)
    };
    let mut keys: Vec<u8> = c.notes.iter().map(|n| n.pitch.min(127)).collect();
    keys.sort_unstable();
    keys.dedup();
    let mut note_id = 1;
    let mut key_tracks = String::new();
    for (k, key) in keys.iter().enumerate() {
        let _ = write!(key_tracks, r#"<KeyTrack Id="{k}"><Notes>"#);
        for n in c.notes.iter().filter(|n| n.pitch.min(127) == *key) {
            let _ = write!(
                key_tracks,
                r#"<MidiNoteEvent Time="{}" Duration="{}" Velocity="{}" VelocityDeviation="0" OffVelocity="64" Probability="{}" IsEnabled="{}" NoteId="{note_id}" />"#,
                num(n.start),
                num(n.length.max(1.0 / 128.0)),
                num(((n.velocity as f64) * 127.0).round().clamp(1.0, 127.0)),
                num((n.chance as f64).clamp(0.0, 1.0)),
                !n.muted,
            );
            note_id += 1;
        }
        let _ = write!(
            key_tracks,
            r#"</Notes><MidiKey Value="{key}" /></KeyTrack>"#
        );
    }
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<MidiClip Id="{id}" Time="{start}"><LomId Value="0" /><LomIdView Value="0" /><CurrentStart Value="{start}" /><CurrentEnd Value="{end}" /><Loop><LoopStart Value="{ls}" /><LoopEnd Value="{le}" /><StartRelative Value="{sr}" /><LoopOn Value="{looped}" /><OutMarker Value="{le}" /><HiddenLoopStart Value="{ls}" /><HiddenLoopEnd Value="{le}" /></Loop><Name Value="{name}" /><Annotation Value="" /><Color Value="{color}" /><LaunchMode Value="0" /><LaunchQuantisation Value="0" /><TimeSignature><TimeSignatures><RemoteableTimeSignature Id="0"><Numerator Value="4" /><Denominator Value="4" /><Time Value="0" /></RemoteableTimeSignature></TimeSignatures></TimeSignature><Envelopes><Envelopes /></Envelopes><ScrollerTimePreserver><LeftTime Value="0" /><RightTime Value="0" /></ScrollerTimePreserver><TimeSelection><AnchorTime Value="0" /><OtherTime Value="0" /></TimeSelection><Legato Value="false" /><Ram Value="false" /><GrooveSettings><GrooveId Value="-1" /></GrooveSettings><Disabled Value="false" /><VelocityAmount Value="0" /><FollowAction><FollowTime Value="4" /><IsLinked Value="true" /><LoopIterations Value="1" /><FollowActionA Value="4" /><FollowActionB Value="0" /><FollowChanceA Value="100" /><FollowChanceB Value="0" /><JumpIndexA Value="1" /><JumpIndexB Value="1" /><FollowActionEnabled Value="false" /></FollowAction><Grid><FixedNumerator Value="1" /><FixedDenominator Value="16" /><GridIntervalPixel Value="20" /><Ntoles Value="2" /><SnapToGrid Value="true" /><Fixed Value="false" /></Grid><FreezeStart Value="0" /><FreezeEnd Value="0" /><IsWarped Value="true" /><TakeId Value="1" /><Notes><KeyTracks>{key_tracks}</KeyTracks><PerNoteEventStore><EventLists /></PerNoteEventStore><NoteProbabilityGroups /><ProbabilityGroupIdGenerator><NextId Value="1" /></ProbabilityGroupIdGenerator><NoteIdGenerator><NextId Value="{note_id}" /></NoteIdGenerator></Notes><BankSelectCoarse Value="-1" /><BankSelectFine Value="-1" /><ProgramChange Value="-1" /><NoteEditorFoldInZoom Value="-1" /><NoteEditorFoldInScroll Value="0" /><NoteEditorFoldOutZoom Value="2648" /><NoteEditorFoldOutScroll Value="-1180" /><NoteEditorFoldScaleZoom Value="-1" /><NoteEditorFoldScaleScroll Value="0" /><ScaleInformation><RootNote Value="0" /><Name Value="Major" /></ScaleInformation><IsInKey Value="false" /><NoteSpellingPreference Value="0" /><AccidentalSpellingPreference Value="3" /><PreferFlatRootNote Value="false" /><ExpressionGrid><FixedNumerator Value="1" /><FixedDenominator Value="16" /><GridIntervalPixel Value="20" /><Ntoles Value="2" /><SnapToGrid Value="false" /><Fixed Value="false" /></ExpressionGrid></MidiClip>"#,
        start = num(p.start),
        end = num(p.end()),
        ls = num(loop_start),
        le = num(loop_end),
        sr = num(start_relative),
        looped = p.looped,
        name = esc(&c.name),
        color = live_color(color),
    );
    s
}

/// A file's length in frames and its rate, when it can be read.
fn file_frames(path: &Path) -> (u64, u32) {
    opendj_engine::decode::Decoder::open(path)
        .ok()
        .and_then(|d| d.frames())
        .map_or((0, 44_100), |(rate, frames)| (frames, rate))
}

// ------------------------------------------------------------ devices

/// A device parameter as Live writes it.
enum P {
    Float(&'static str, f64, f64, f64),
    Bool(&'static str, bool),
    Int(&'static str, i64),
    /// A group of parameters (Auto Filter's LFO).
    Group(&'static str, Vec<P>),
}

/// A device's XML, with each parameter's automation target id by name.
fn device(
    tag: &str,
    id: usize,
    name: &str,
    on: bool,
    params: &[P],
    data: &str,
    ids: &mut Ids,
) -> (String, Vec<(&'static str, u32)>) {
    let mut targets = Vec::new();
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<{tag} Id="{id}"><LomId Value="0" /><LomIdView Value="0" /><IsExpanded Value="true" /><On><LomId Value="0" /><Manual Value="{on}" /><AutomationTarget Id="{a}"><LockEnvelope Value="0" /></AutomationTarget><MidiCCOnOffThresholds><Min Value="64" /><Max Value="127" /></MidiCCOnOffThresholds></On><ModulationSourceCount Value="0" /><ParametersListWrapper LomId="0" /><Pointee Id="{p}" /><LastSelectedTimeableIndex Value="0" /><LastSelectedClipEnvelopeIndex Value="0" /><LastPresetRef><Value /></LastPresetRef><LockedScripts /><IsFolded Value="false" /><ShouldShowPresetName Value="false" /><UserName Value="{name}" /><Annotation Value="" /><SourceContext><Value /></SourceContext><OverwriteProtectionNumber Value="2819" />"#,
        a = ids.next(),
        p = ids.next(),
        name = esc(name),
    );
    fn put(s: &mut String, list: &[P], ids: &mut Ids, targets: &mut Vec<(&'static str, u32)>) {
        for p in list {
            match p {
                P::Float(n, v, min, max) => {
                    let a = ids.next();
                    targets.push((n, a));
                    let _ = write!(
                        s,
                        r#"<{n}><LomId Value="0" /><Manual Value="{}" /><MidiControllerRange><Min Value="{}" /><Max Value="{}" /></MidiControllerRange><AutomationTarget Id="{a}"><LockEnvelope Value="0" /></AutomationTarget><ModulationTarget Id="{}"><LockEnvelope Value="0" /></ModulationTarget></{n}>"#,
                        num(*v),
                        num(*min),
                        num(*max),
                        ids.next()
                    );
                }
                P::Bool(n, v) => {
                    let a = ids.next();
                    targets.push((n, a));
                    let _ = write!(
                        s,
                        r#"<{n}><LomId Value="0" /><Manual Value="{v}" /><AutomationTarget Id="{a}"><LockEnvelope Value="0" /></AutomationTarget><MidiCCOnOffThresholds><Min Value="64" /><Max Value="127" /></MidiCCOnOffThresholds></{n}>"#
                    );
                }
                P::Int(n, v) => {
                    let a = ids.next();
                    targets.push((n, a));
                    let _ = write!(
                        s,
                        r#"<{n}><LomId Value="0" /><Manual Value="{v}" /><AutomationTarget Id="{a}"><LockEnvelope Value="0" /></AutomationTarget></{n}>"#
                    );
                }
                P::Group(n, inner) => {
                    let _ = write!(s, "<{n}>");
                    put(s, inner, ids, targets);
                    let _ = write!(s, "</{n}>");
                }
            }
        }
    }
    put(&mut s, params, ids, &mut targets);
    s.push_str(data);
    let _ = write!(s, "</{tag}>");
    (s, targets)
}

/// The Auto Filter's cutoff (Live's 20..135, a MIDI note) for `hz`.
fn cutoff(hz: f64) -> f64 {
    (69.0 + 12.0 * (hz.max(1.0) / 440.0).log2()).clamp(20.0, 135.0)
}

/// The DJ filter (-1..1) as the low-pass Auto Filter's cutoff: open from
/// the middle up, closing to 60 Hz at the left (openDJ's sweep).
fn lp_cutoff(f: f64) -> f64 {
    if f >= 0.0 {
        135.0
    } else {
        cutoff(60.0 * (20_000.0f64 / 60.0).powf(1.0 + f))
    }
}

/// The DJ filter as the high-pass Auto Filter's cutoff.
fn hp_cutoff(f: f64) -> f64 {
    if f <= 0.0 {
        20.0
    } else {
        cutoff(20.0 * (10_000.0f64 / 20.0).powf(f))
    }
}

/// An EQ band (dB, its bottom killing it) as EQ Three's linear gain.
fn band(db: f64) -> f64 {
    if db <= dj_mixer::EQ_DB.0 as f64 + 0.05 {
        LIVE_GAIN.0
    } else {
        (10f64.powf(db / 20.0)).clamp(LIVE_GAIN.0, LIVE_GAIN.1)
    }
}

/// A DJ Mixer setting through the song: its lane's points, or its value.
fn setting(m: &DjMixerSettings, lanes: &[&Lane], index: usize) -> Vec<Point> {
    lanes
        .iter()
        .find(|l| matches!(l.target, Target::Device { index: i, .. } if i == index))
        .map(|l| l.points.clone())
        .unwrap_or_else(|| {
            let v = m.params().get(index).map_or(0.0, |p| p.value);
            vec![Point::new(0.0, v)]
        })
}

/// Values of `f` over the settings `inputs`, at every beat any of them
/// has a point (one value when none moves).
fn combine(inputs: &[Vec<Point>], f: impl Fn(&[f64]) -> f64) -> Vec<(f64, f64)> {
    let mut beats: Vec<f64> = inputs.iter().flatten().map(|p| p.beat).collect();
    beats.sort_by(f64::total_cmp);
    beats.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let moving = inputs.iter().any(|p| p.len() > 1);
    if !moving {
        beats.truncate(1);
    }
    beats
        .into_iter()
        .map(|b| {
            let v: Vec<f64> = inputs
                .iter()
                .map(|p| value_at(p, b).unwrap_or(0.0) as f64)
                .collect();
            (b, f(&v))
        })
        .collect()
}

/// A device's XML, the automation targets that move and their events.
type LiveDevice = (String, Vec<u32>, Vec<String>);

/// The DJ Mixer as Utility, EQ Three and two Auto Filters.
fn dj_mixer_devices(
    m: &DjMixerSettings,
    lanes: &[&Lane],
    ids: &mut Ids,
    on: bool,
) -> Vec<LiveDevice> {
    use dj_mixer::{FADER, FILTER, GAIN, HIGH, LOW, MID};
    let s = |i| setting(m, lanes, i);
    // Each device: its settings over the song by parameter name.
    let gain = combine(&[s(GAIN), s(FADER)], |v| {
        10f64.powf(v[0] / 20.0) * v[1].clamp(0.0, 1.0)
    });
    let lo = combine(&[s(LOW)], |v| band(v[0]));
    let mid = combine(&[s(MID)], |v| band(v[0]));
    let hi = combine(&[s(HIGH)], |v| band(v[0]));
    let lp = combine(&[s(FILTER)], |v| lp_cutoff(v[0]));
    let hp = combine(&[s(FILTER)], |v| hp_cutoff(v[0]));
    let first = |x: &[(f64, f64)]| x.first().map_or(0.0, |p| p.1);

    let mut out = Vec::new();
    let mut add = |xml: (String, Vec<(&'static str, u32)>), moves: Vec<(&str, &[(f64, f64)])>| {
        let (xml, targets) = xml;
        let (mut pointees, mut events) = (Vec::new(), Vec::new());
        for (name, series) in moves {
            if series.len() > 1 {
                if let Some((_, id)) = targets.iter().find(|(n, _)| *n == name) {
                    pointees.push(*id);
                    events.push(float_events(series));
                }
            }
        }
        out.push((xml, pointees, events));
    };
    add(
        device(
            "StereoGain",
            0,
            "DJ Mixer Gain",
            on,
            &[
                P::Float("Balance", 0.0, -1.0, 1.0),
                P::Bool("BassMono", false),
                P::Float("BassMonoFrequency", 120.0, 50.0, 500.0),
                P::Int("ChannelMode", 1),
                P::Bool("DcFilter", false),
                P::Float("Gain", first(&gain), 0.0, 56.2341),
                P::Float("LegacyGain", 0.0, -35.0, 35.0),
                P::Float("MidSideBalance", 1.0, 0.0, 2.0),
                P::Bool("Mono", false),
                P::Bool("Mute", false),
                P::Bool("PhaseInvertL", false),
                P::Bool("PhaseInvertR", false),
                P::Float("StereoWidth", 1.0, 0.0, 4.0),
            ],
            r#"<BassMonoAudition Value="false" /><LegacyMode Value="false" /><MidSideBalanceOn Value="false" />"#,
            ids,
        ),
        vec![("Gain", &gain)],
    );
    add(
        device(
            "FilterEQ3",
            1,
            "DJ Mixer EQ",
            on,
            &[
                P::Float("FreqHi", 2500.0, 200.0, 18000.0),
                P::Float("FreqLo", 250.0, 50.0, 5000.0),
                P::Float("GainHi", first(&hi), LIVE_GAIN.0, LIVE_GAIN.1),
                P::Float("GainLo", first(&lo), LIVE_GAIN.0, LIVE_GAIN.1),
                P::Float("GainMid", first(&mid), LIVE_GAIN.0, LIVE_GAIN.1),
                P::Bool("HighOn", true),
                P::Bool("LowOn", true),
                P::Bool("MidOn", true),
                P::Int("Slope", 0),
            ],
            r#"<FlatResponse Value="true" />"#,
            ids,
        ),
        vec![("GainHi", &hi), ("GainLo", &lo), ("GainMid", &mid)],
    );
    for (k, (name, kind, series)) in [
        ("DJ Mixer Low-pass", 0, &lp),
        ("DJ Mixer High-pass", 1, &hp),
    ]
    .into_iter()
    .enumerate()
    {
        add(
            device(
                "AutoFilter",
                2 + k,
                name,
                on,
                &[
                    P::Float("Attack", 6.0, 0.1, 30.0),
                    P::Int("CircuitBpNoMo", 0),
                    P::Int("CircuitLpHp", 0),
                    P::Float("Cutoff", first(series), 20.0, 135.0),
                    P::Float("Drive", 0.0, 0.0, 24.0),
                    P::Int("FilterType", kind),
                    P::Int("LegacyFilterType", kind),
                    P::Float("LegacyQ", 0.82, 0.2, 3.0),
                    P::Group(
                        "Lfo",
                        vec![
                            P::Int("BeatQuantize", 0),
                            P::Float("BeatRate", 0.0, 0.0, 21.0),
                            P::Float("Frequency", 10.0, 0.01, 10.0),
                            P::Bool("IsOn", false),
                            P::Float("NoiseWidth", 0.0, 0.0, 1.0),
                            P::Float("Offset", 0.0, 0.0, 360.0),
                            P::Float("Phase", 0.0, 0.0, 360.0),
                            P::Bool("Quantize", false),
                            P::Int("RateType", 0),
                            P::Float("Spin", 0.0, 0.0, 0.5),
                            P::Int("StereoMode", 0),
                            P::Int("Type", 0),
                        ],
                    ),
                    P::Float("LfoAmount", 0.0, 0.0, 30.0),
                    P::Float("ModHub", 0.0, -127.0, 127.0),
                    P::Float("Morph", 0.0, 0.0, 1.0),
                    P::Float("Release", 200.05, 0.1, 400.0),
                    P::Float("Resonance", 0.04, 0.0, 1.25),
                    P::Bool("Slope", true),
                ],
                r#"<CutoffLimit Value="135" /><LegacyMode Value="false" />"#,
                ids,
            ),
            vec![("Cutoff", series)],
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::Locator;
    use crate::clip::{AudioClip, Clip, DeviceInfo, Note};

    fn set() -> (Vec<Track>, Timeline) {
        let mut clip = Clip::new("A & B – One", 64.0, vec![]);
        clip.audio = Some(AudioClip {
            path: "/music/one.flac".into(),
            data: None,
            stream: None,
            warp: vec![(0.0, 10.0), (64.0, 40.0)],
            start: 0.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        let mut placed = Placed::new(16.0, 32.0, clip);
        placed.offset = 8.0;
        placed.fade_in = 1.0;
        let mut t = Track::new("Deck 1", Sound::Audio, vec![]);
        t.arrangement = vec![placed];
        t.devices.push(DeviceInfo {
            name: "DJ Mixer".into(),
            kind: "Built-in".into(),
            on: true,
            plugin: None,
            builtin: Some(Settings::DjMixer(DjMixerSettings::default())),
        });
        t.automation = vec![
            Lane {
                target: Target::Volume,
                points: vec![Point::new(16.0, 0.9), Point::new(32.0, 0.0)],
            },
            Lane {
                target: Target::Device {
                    device: 0,
                    index: dj_mixer::LOW,
                },
                points: vec![Point::new(16.0, 0.0), Point::new(24.0, dj_mixer::EQ_DB.0)],
            },
        ];
        let mut midi = Track::new("Keys", Sound::Lead, vec![]);
        midi.muted = true;
        let notes = vec![
            Note::new(0.0, 0.5, 60, 1.0),
            Note::new(1.0, 0.5, 64, 0.5),
            Note::new(2.0, 0.5, 60, 0.75),
        ];
        let mut riff = Placed::new(8.0, 16.0, Clip::new("Riff", 4.0, notes));
        riff.looped = true;
        midi.arrangement = vec![riff];
        let timeline = Timeline {
            locators: vec![Locator {
                name: "One".into(),
                beat: 16.0,
            }],
            ..Default::default()
        };
        (vec![t, midi], timeline)
    }

    /// The clips and devices written for the test set match the golden
    /// file (`OPENDJ_BLESS=1` rewrites it after a deliberate change).
    #[test]
    fn the_written_tracks_match_the_golden_file() {
        let (tracks, timeline) = set();
        let (xml, _) = to_xml(&tracks, &timeline, 124.0);
        let mut parts = String::new();
        for tag in [
            "AudioClip",
            "MidiClip",
            "StereoGain",
            "FilterEQ3",
            "AutoFilter",
        ] {
            let mut from = 0;
            while let Some(i) = xml[from..].find(&format!("<{tag} ")) {
                let i = from + i;
                let end = format!("</{tag}>");
                let j = i + xml[i..].find(&end).unwrap() + end.len();
                parts.push_str(&xml[i..j]);
                parts.push('\n');
                from = j;
            }
        }
        let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/src/als_write/golden.xml");
        if std::env::var_os("OPENDJ_BLESS").is_some() {
            std::fs::write(golden, &parts).unwrap();
        }
        let want = std::fs::read_to_string(golden)
            .unwrap()
            .replace("\r\n", "\n");
        assert!(
            parts == want,
            "the written XML changed; check it, then bless"
        );
    }

    #[test]
    fn a_set_writes_as_well_formed_live_xml() {
        let (tracks, timeline) = set();
        let (xml, left_out) = to_xml(&tracks, &timeline, 124.0);
        let doc = roxmltree::Document::parse(&xml).expect("well-formed XML");
        let root = doc.root_element();
        assert_eq!(root.attribute("MinorVersion"), Some("11.0_11300"));
        let audio: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("AudioTrack"))
            .collect();
        assert_eq!(audio.len(), 1);
        assert_eq!(left_out, ["Keys: its Lead sound"]);
        // The note clip, looped every 4 beats, its notes by key.
        let riff = doc
            .descendants()
            .find(|n| n.has_tag_name("MidiTrack"))
            .and_then(|t| t.descendants().find(|n| n.has_tag_name("MidiClip")))
            .expect("a MIDI track with its clip");
        assert_eq!(riff.attribute("Time"), Some("8"));
        let keys: Vec<_> = riff
            .descendants()
            .filter(|n| n.has_tag_name("KeyTrack"))
            .collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(
            keys[0]
                .descendants()
                .filter(|n| n.has_tag_name("MidiNoteEvent"))
                .count(),
            2
        );
        // The clip, trimmed 8 beats in, warped through its markers.
        let clip = doc
            .descendants()
            .find(|n| n.has_tag_name("AudioClip"))
            .unwrap();
        assert_eq!(clip.attribute("Time"), Some("16"));
        let value = |n: roxmltree::Node, tag: &str| {
            n.descendants()
                .find(|c| c.has_tag_name(tag))
                .and_then(|c| c.attribute("Value"))
                .map(str::to_string)
        };
        assert_eq!(value(clip, "LoopStart").as_deref(), Some("8"));
        assert_eq!(value(clip, "LoopEnd").as_deref(), Some("40"));
        assert_eq!(value(clip, "Path").as_deref(), Some("/music/one.flac"));
        assert_eq!(
            clip.descendants()
                .filter(|n| n.has_tag_name("WarpMarker"))
                .count(),
            2
        );
        // The DJ Mixer as four devices, its low on EQ Three's lane.
        for tag in ["StereoGain", "FilterEQ3", "AutoFilter"] {
            assert!(doc.descendants().any(|n| n.has_tag_name(tag)), "{tag}");
        }
        let lo_target = doc
            .descendants()
            .find(|n| n.has_tag_name("GainLo"))
            .and_then(|n| n.children().find(|c| c.has_tag_name("AutomationTarget")))
            .and_then(|n| n.attribute("Id"))
            .unwrap()
            .to_string();
        assert!(doc.descendants().any(
            |n| n.has_tag_name("PointeeId") && n.attribute("Value") == Some(lo_target.as_str())
        ));
        // Tempo and locator.
        assert!(xml.contains(r#"<Manual Value="124" />"#));
        assert!(xml.contains(r#"<Name Value="One" />"#));
        // Every id an envelope points at is a target, and no target id
        // is used twice.
        let mut targets: Vec<&str> = doc
            .descendants()
            .filter(|n| {
                n.has_tag_name("AutomationTarget")
                    || n.has_tag_name("ModulationTarget")
                    || n.has_tag_name("Pointee")
                    || n.tag_name().name().ends_with("ModulationTarget")
                    || n.tag_name().name().starts_with("ControllerTargets")
            })
            .filter_map(|n| n.attribute("Id"))
            .collect();
        let n = targets.len();
        targets.sort();
        targets.dedup();
        assert_eq!(targets.len(), n, "target ids are unique");
        for p in doc.descendants().filter(|n| n.has_tag_name("PointeeId")) {
            let id = p.attribute("Value").unwrap();
            assert!(targets.binary_search(&id).is_ok(), "{id} points nowhere");
        }
        assert!(!xml.contains('@'), "no placeholder left");
    }

    #[test]
    fn the_filter_knob_splits_into_two_cutoffs() {
        assert_eq!(lp_cutoff(0.0), 135.0);
        assert_eq!(hp_cutoff(0.0), 20.0);
        assert!((lp_cutoff(-1.0) - cutoff(60.0)).abs() < 1e-9);
        assert!((hp_cutoff(1.0) - cutoff(10_000.0)).abs() < 1e-9);
        assert!((cutoff(440.0) - 69.0).abs() < 1e-9);
        assert_eq!(band(dj_mixer::EQ_DB.0 as f64), LIVE_GAIN.0);
        assert!((band(0.0) - 1.0).abs() < 1e-9);
    }
}
