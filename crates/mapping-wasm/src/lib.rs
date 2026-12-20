//! `opendj-mapping` for opendj.app: the mapping directory's submit Function
//! (website/functions/api/mappings) checks every upload with the same reader
//! and validator as `opendj mapping validate`.
//!
//! Build with `scripts/build_mapping_wasm.sh`. The module has no imports and
//! a plain C interface, so it runs in a Cloudflare Function without
//! wasm-bindgen:
//!
//! - `alloc(len) -> ptr` and `dealloc(ptr, len)` for the input text;
//! - `check(ptr, len, device_ptr, device_len) -> len` reads a mapping (and
//!   the device file it names, when `device_len` > 0) and returns the length
//!   of its JSON report, which `report_ptr()` points at until the next call;
//! - `diff(base_ptr, base_len, ptr, len, device_ptr, device_len) -> len`
//!   lists the rows a mapping changes compared with `base` (the official
//!   mapping), the same way.

use opendj_mapping::validate::{self, Issue, Level};
use opendj_mapping::{Device, File};
use serde_json::{json, Value};

/// The report on one upload: what it is, whether it can be published, the
/// issues found, and the mapping as version 2 for storing.
pub fn report(text: &str, device: Option<&str>) -> Value {
    let file = match opendj_mapping::read_str(text) {
        Ok(f) => f,
        Err(e) => return failed(format!("Can't read the file: {e}")),
    };
    let m = match file {
        File::Mapping(m) => m,
        File::Device(_) => return failed(
            "This is a device file. Device files come in through pull requests; upload a mapping."
                .into(),
        ),
    };
    let device = match device.map(Device::from_json).transpose() {
        Ok(d) => d,
        Err(e) => return failed(format!("Can't read the device file: {e}")),
    };
    if let (Some(name), None) = (&m.device, &device) {
        let mut r = failed(format!("The device file '{name}' isn't in openDJ yet."));
        r["device"] = json!(name);
        return r;
    }
    let issues = validate::mapping(&m, device.as_ref());
    let ok = !issues.iter().any(|i| i.level == Level::Error);
    json!({
        "ok": ok,
        "issues": issues.iter().map(issue).collect::<Vec<_>>(),
        "name": m.name,
        "device": m.device,
        "controller": m.controller.as_ref().map(|c| c.name.clone()).filter(|n| !n.is_empty()),
        "rows": m.rows.len(),
        "lights": m.lights.len(),
        "modifiers": m.modifiers.len(),
        "scripts": m.scripts.iter().map(|s| s.file.clone()).collect::<Vec<_>>(),
        "based_on": m.based_on,
        "mapping": m.to_json(),
    })
}

/// The rows `text` changes compared with `base`: `{ok, changes}`.
pub fn changes(base: &str, text: &str, device: Option<&str>) -> Value {
    let read = |t: &str| match opendj_mapping::read_str(t) {
        Ok(File::Mapping(m)) => Ok(m),
        Ok(File::Device(_)) => Err("a device file".to_string()),
        Err(e) => Err(e),
    };
    let (base, other) = match (read(base), read(text)) {
        (Ok(b), Ok(o)) => (b, o),
        (Err(e), _) | (_, Err(e)) => return json!({ "ok": false, "error": e }),
    };
    let device = device.and_then(|d| Device::from_json(d).ok());
    let changes = opendj_mapping::diff::rows(&base, &other, device.as_ref());
    json!({ "ok": true, "changes": changes })
}

fn issue(i: &Issue) -> Value {
    json!({
        "level": match i.level { Level::Error => "error", Level::Warning => "warning" },
        "path": i.path,
        "message": i.message,
    })
}

fn failed(message: String) -> Value {
    json!({ "ok": false, "issues": [{ "level": "error", "path": "", "message": message }] })
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

static REPORT: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// # Safety
/// Both buffers must be `len` bytes written after [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn check(ptr: *const u8, len: usize, dptr: *const u8, dlen: usize) -> usize {
    let text = String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len));
    let device =
        (dlen > 0).then(|| String::from_utf8_lossy(std::slice::from_raw_parts(dptr, dlen)));
    keep(report(&text, device.as_deref()))
}

/// # Safety
/// All three buffers must be `len` bytes written after [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn diff(
    bptr: *const u8,
    blen: usize,
    ptr: *const u8,
    len: usize,
    dptr: *const u8,
    dlen: usize,
) -> usize {
    let base = String::from_utf8_lossy(std::slice::from_raw_parts(bptr, blen));
    let text = String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len));
    let device =
        (dlen > 0).then(|| String::from_utf8_lossy(std::slice::from_raw_parts(dptr, dlen)));
    keep(changes(&base, &text, device.as_deref()))
}

fn keep(v: Value) -> usize {
    let mut kept = REPORT.lock().unwrap_or_else(|e| e.into_inner());
    *kept = v.to_string().into_bytes();
    kept.len()
}

/// The last report [`check`] or [`diff`] wrote.
#[no_mangle]
pub extern "C" fn report_ptr() -> *const u8 {
    REPORT.lock().unwrap_or_else(|e| e.into_inner()).as_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAPPING: &str = r#"{"format":"opendj-mapping","version":2,"name":"Test",
        "rows":[{"midi":"90 0B","bind":"[Channel1],play"}]}"#;

    #[test]
    fn reports_a_good_mapping() {
        let r = report(MAPPING, None);
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["rows"], 1);
        assert!(r["mapping"].as_str().unwrap().contains("[Channel1],play"));
    }

    #[test]
    fn turns_away_device_files_and_junk() {
        assert_eq!(report("not json", None)["ok"], false);
        let r = report(
            r#"{"format":"opendj-device","version":1,"name":"X","controls":{}}"#,
            None,
        );
        assert_eq!(r["ok"], false, "{r}");
    }

    #[test]
    fn needs_the_named_device() {
        let m = MAPPING.replace("\"name\":\"Test\"", "\"name\":\"Test\",\"device\":\"Nope\"");
        let r = report(&m, None);
        assert!(r["issues"][0]["message"]
            .as_str()
            .unwrap()
            .contains("isn't in openDJ"));
    }

    #[test]
    fn lists_changes() {
        let other = MAPPING.replace("[Channel1],play", "[Channel1],cue_default");
        let c = changes(MAPPING, &other, None);
        assert_eq!(c["changes"][0]["kind"], "changed", "{c}");
    }

    #[test]
    fn round_trips_through_the_c_interface() {
        unsafe {
            let p = alloc(MAPPING.len());
            std::ptr::copy_nonoverlapping(MAPPING.as_ptr(), p, MAPPING.len());
            let n = check(p, MAPPING.len(), std::ptr::null(), 0);
            dealloc(p, MAPPING.len());
            let v: Value =
                serde_json::from_slice(std::slice::from_raw_parts(report_ptr(), n)).unwrap();
            assert_eq!(v["ok"], true);
        }
    }
}
