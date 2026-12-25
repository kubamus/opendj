//! The helper process. Two modes:
//!
//! - `opendj-plugin-host --shm <path> (--test <id> | --clap <file> --id <id> |
//!   --vst3 <bundle> --id <cid> | --au <id> | --pd <patch>)`
//!   maps the block openDJ shares, loads one effect, describes it on stdout
//!   (`name`, `latency`, `param` lines, then `ready`) and runs a block each
//!   time openDJ writes a byte to stdin. It exits when stdin closes, so a
//!   helper never outlives openDJ. `--title <text>` names the window the
//!   plugin's editor opens in, when openDJ asks for it. `--state <file>`
//!   names the file the plugin's state is saved to and loaded from when
//!   openDJ asks (see `shm::Header::state_cmd`); if it exists at start, the
//!   plugin starts from it.
//! - `opendj-plugin-host --scan <file>` lists the plugins in a CLAP file or
//!   VST3 bundle, and `--scan-au` lists the installed Audio Units (macOS)
//!   (`plugin` lines, then `done`) and exits.
//! - `opendj-plugin-host --presets (--clap <file> --id <id> | --au <id>)`
//!   lists the plugin's own presets (`preset` lines, name then reference, then `done`)
//!   and exits.
//!
//! The plugin's main-thread half stays on this process's main thread; the
//! audio runs on a second thread.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use opendj_plugin_host::effects::{self, MainThread, Plugin};
use opendj_plugin_host::serve::{self, clean};
use opendj_plugin_host::shm::Shm;
use opendj_plugin_host::window::EditorWindow;

/// macOS: makes this helper a background (accessory) app before any plugin
/// code runs. The helper sits inside openDJ.app, so once a plugin touches
/// AppKit on load (many instruments do) macOS would otherwise show it as a
/// second "openDJ" in the Dock and the ⌘-Tab switcher. Quitting that one
/// would kill the plugin.
#[cfg(target_os = "macos")]
fn stay_in_background() {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // NSApplicationActivationPolicyAccessory: windows, but no Dock icon or
    // menu bar, and not in the app switcher.
    const ACCESSORY: isize = 1;
    // SAFETY: the shared NSApplication, on the main thread (main's first
    // line). AppKit is linked through winit.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if !app.is_null() {
            let _: bool = msg_send![app, setActivationPolicy: ACCESSORY];
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn stay_in_background() {}

fn main() {
    stay_in_background();
    let mut shm_path = None;
    let mut test = None;
    let mut builtin = None;
    let mut clap = None;
    let mut vst3 = None;
    let mut au = None;
    let mut pd = None;
    let mut scan_au = false;
    let mut list_presets = false;
    let mut id = None;
    let mut scan = None;
    let mut title = None;
    let mut state = None;
    let mut picks = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--shm") => shm_path = args.next().map(PathBuf::from),
            Some("--test") => test = args.next().and_then(|s| s.into_string().ok()),
            Some("--builtin") => builtin = args.next().and_then(|s| s.into_string().ok()),
            Some("--clap") => clap = args.next().map(PathBuf::from),
            Some("--vst3") => vst3 = args.next().map(PathBuf::from),
            Some("--au") => au = args.next().and_then(|s| s.into_string().ok()),
            Some("--pd") => pd = args.next().map(PathBuf::from),
            Some("--scan-au") => scan_au = true,
            Some("--presets") => list_presets = true,
            Some("--id") => id = args.next().and_then(|s| s.into_string().ok()),
            Some("--scan") => scan = args.next().map(PathBuf::from),
            Some("--title") => title = args.next().and_then(|s| s.into_string().ok()),
            Some("--state") => state = args.next().map(PathBuf::from),
            // A knob the DJ picked a parameter for: `slot:id`.
            Some("--pick") => {
                let pick = args.next().and_then(|s| s.into_string().ok());
                match pick.as_deref().and_then(|p| p.split_once(':')) {
                    Some((slot, id)) => match (slot.parse(), id.parse()) {
                        (Ok(slot), Ok(id)) => picks.push((slot, id)),
                        _ => fail(&format!("bad --pick {pick:?}")),
                    },
                    None => fail(&format!("bad --pick {pick:?}")),
                }
            }
            _ => fail(&format!("unknown argument {a:?}")),
        }
    }
    if let Some(file) = scan {
        run_scan(&file);
        opendj_plugin_host::leave(0);
    }
    if scan_au {
        run_scan_au();
        opendj_plugin_host::leave(0);
    }
    if list_presets {
        let found = match (clap, id, au) {
            (Some(file), Some(id), None) => opendj_plugin_host::clap::presets(&file, &id),
            #[cfg(target_os = "macos")]
            (None, _, Some(au)) => opendj_plugin_host::au::presets(&au),
            _ => fail("usage: opendj-plugin-host --presets (--clap <file> --id <id> | --au <id>)"),
        };
        run_presets(found);
        opendj_plugin_host::leave(0);
    }
    let plugin = match (test, clap, vst3, au, pd, id) {
        _ if builtin.is_some() => Plugin::Builtin {
            id: builtin.unwrap_or_default(),
        },
        (Some(t), None, None, None, None, _) => Plugin::Test(t),
        (None, Some(file), None, None, None, Some(id)) => Plugin::Clap { file, id },
        (None, None, Some(file), None, None, Some(id)) => Plugin::Vst3 { file, id },
        (None, None, None, Some(id), None, _) => Plugin::Au { id },
        (None, None, None, None, Some(file), _) => Plugin::Pd { file },
        _ => fail(
            "usage: opendj-plugin-host --shm <path> (--test <id> | --clap <file> --id <id> | --vst3 <bundle> --id <cid> | --au <type:subtype:maker> | --pd <patch> | --builtin <id>)",
        ),
    };
    let Some(shm_path) = shm_path else {
        fail("--shm <path> is needed");
    };
    opendj_plugin_host::display::set_helper_path(opendj_plugin_host::display::path_for(&shm_path));
    let shm =
        Arc::new(Shm::open(&shm_path).unwrap_or_else(|e| fail(&format!("shared memory: {e}"))));
    let h = shm.header();
    let sample_rate = h.sample_rate.load(Ordering::Relaxed);
    let loaded =
        effects::load(&plugin, sample_rate, shm.max_frames(), &picks).unwrap_or_else(|e| fail(&e));

    let info = &loaded.info;
    serve::describe(info, h, &say);
    let mut main = loaded.main;
    let mut no_main = serve::NoMain {
        state: Vec::new(),
        value: info.params.first().map(|p| p.value),
    };
    let mut params = serve::ParamSync::new(info.params.iter().map(|p| p.value as f32).collect());
    // A saved sound to start from, before the first block.
    if let Some(data) = state.as_ref().and_then(|p| std::fs::read(p).ok()) {
        let m: &mut dyn MainThread = match main.as_mut() {
            Some(m) => m.as_mut(),
            None => &mut no_main,
        };
        if let Err(e) = m.load_state(&data) {
            say(&format!("note\tthe saved sound didn't load: {}", clean(&e)));
        }
    }
    let effect = loaded.effect;
    let audio_shm = shm.clone();
    let audio = std::thread::Builder::new()
        .name("plugin-audio".into())
        .spawn(move || serve::run_audio(&audio_shm, effect, &mut std::io::stdin().lock()))
        .unwrap_or_else(|e| fail(&format!("audio thread: {e}")));
    say("ready");

    // Main thread: serve the plugin's main-thread requests, and its editor
    // window, until openDJ lets go. Exiting without tearing the plugin down
    // is deliberate: a plugin can't crash on the way out if it is never
    // asked to clean up.
    let title = title.unwrap_or_else(|| info.name.clone());
    let mut editor = EditorWindow::new(title);
    while !audio.is_finished() {
        let m: &mut dyn MainThread = match main.as_mut() {
            Some(m) => m.as_mut(),
            None => &mut no_main,
        };
        m.idle();
        serve::serve_latency(m, h);
        if serve::serve_state(m, h, state.as_deref(), &say) {
            params.loaded(h);
        }
        params.step(m, h);
        let wait = m
            .next_idle()
            .map_or(IDLE, |d| d.min(IDLE))
            .max(Duration::from_millis(1));
        editor.step(m, &h.editor, &h.editor_shown, wait);
        if editor.wants_run() {
            break;
        }
    }
    if !editor.wants_run() {
        opendj_plugin_host::leave(0);
    }
    // macOS, once a window was made: the system's loop runs the main thread
    // from here, and this is done whenever it is idle.
    editor.run(move |win, el| {
        if audio.is_finished() {
            opendj_plugin_host::leave(0);
        }
        let h = shm.header();
        let m: &mut dyn MainThread = match main.as_mut() {
            Some(m) => m.as_mut(),
            None => &mut no_main,
        };
        m.idle();
        serve::serve_latency(m, h);
        if serve::serve_state(m, h, state.as_deref(), &say) {
            params.loaded(h);
        }
        params.step(m, h);
        win.step_in(m, &h.editor, &h.editor_shown, el);
        m.next_idle()
            .map_or(IDLE, |d| d.min(IDLE))
            .max(Duration::from_millis(1))
    })
}

/// How often the plugin's main thread is served, at the longest.
const IDLE: Duration = Duration::from_millis(10);

fn run_scan_au() {
    #[cfg(target_os = "macos")]
    {
        print_found(&opendj_plugin_host::au::scan());
        say("done");
    }
    #[cfg(not(target_os = "macos"))]
    fail("Audio Units only run on macOS");
}

fn print_found(found: &[opendj_plugin_host::Descriptor]) {
    for d in found {
        say(&format!(
            "plugin\t{}\t{}\t{}\t{}\t{}",
            clean(&d.id),
            clean(&d.name),
            clean(&d.vendor),
            clean(&d.version),
            clean(&d.features.join(","))
        ));
    }
}

fn run_scan(file: &std::path::Path) {
    let found = if opendj_plugin_host::client::is_vst3(file) {
        opendj_plugin_host::vst3::scan(file)
    } else {
        opendj_plugin_host::clap::scan(file)
    };
    match found {
        Ok(found) => {
            print_found(&found);
            say("done");
        }
        Err(e) => fail(&e),
    }
}

fn run_presets(found: Result<Vec<(String, String)>, String>) {
    match found {
        Ok(found) => {
            for (name, reference) in found {
                // A reference is read back whole, so one that the line
                // format would change is left out.
                if !reference.contains(['\t', '\n', '\r']) {
                    say(&format!("preset\t{}\t{reference}", clean(&name)));
                }
            }
            say("done");
        }
        Err(e) => fail(&e),
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn fail(msg: &str) -> ! {
    say(&format!("error {}", clean(msg)));
    opendj_plugin_host::leave(2);
}
