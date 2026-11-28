use crate::log_msg;
use crate::sync::SrwLock;
use std::collections::BTreeSet;
use std::ffi::CString;
use std::fmt::Write as FmtWrite;
use std::fs;
use windows_sys::Win32::Storage::FileSystem::{MoveFileExA, MOVEFILE_REPLACE_EXISTING};
use windows_sys::Win32::System::SystemInformation::GetTickCount;

pub const MAX_KEYS: usize = 2048;

pub fn read_keys(text: &str) -> BTreeSet<u64> {
    let mut keys = BTreeSet::new();
    if text.len() > 2 * 1024 * 1024 || !text.contains("# prototype-vehicle-pbr-v1") {
        return keys;
    }
    const PREFIX: &str = "# vehicle-key=";
    for raw_line in text.lines() {
        if keys.len() >= MAX_KEYS {
            break;
        }
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.len() != PREFIX.len() + 16 || !line.starts_with(PREFIX) {
            continue;
        }
        let hex = &line[PREFIX.len()..];
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        if let Ok(key) = u64::from_str_radix(hex, 16) {
            if key != 0 {
                keys.insert(key);
            }
        }
    }
    keys
}

pub fn layer(keys: &BTreeSet<u64>) -> String {
    let mut s = String::from("#usda 1.0\n# prototype-vehicle-pbr-v1\n");
    for &key in keys {
        let _ = writeln!(&mut s, "# vehicle-key={:016X}", key);
    }
    s.push_str("(defaultPrim = \"RootNode\")\ndef Xform \"RootNode\" {\n def Scope \"Looks\" {\n");
    for (count, &key) in keys.iter().enumerate() {
        if count >= MAX_KEYS {
            break;
        }
        let id = format!("mat_{:016X}", key);
        // No diffuse/alpha attributes: mergeLegacyMaterial retains the game's
        // current baked paint and alpha state, including per-instance colours.
        // Painted bodywork is a dielectric; this is not bare metal or clearcoat.
        let _ = write!(
            &mut s,
            "  def Material \"{id}\" {{\n\
             \x20  token outputs:mdl:surface.connect = </RootNode/Looks/{id}/Shader.outputs:out>\n\
             \x20  def Shader \"Shader\" {{\n\
             \x20   uniform token info:implementationSource = \"sourceAsset\"\n\
             \x20   uniform asset info:mdl:sourceAsset = @./assets/AperturePBR_Model.mdl@\n\
             \x20   uniform token info:mdl:sourceAsset:subIdentifier = \"AperturePBR_Model\"\n\
             \x20   float inputs:reflection_roughness_constant = 0.28\n\
             \x20   float inputs:metallic_constant = 0\n\
             \x20   token outputs:out\n   }}\n  }}\n"
        );
    }
    s.push_str(" }\n}\n");
    s
}

struct VehiclePbrState {
    mod_path: String,
    keys: BTreeSet<u64>,
    last_write: u32,
    last_key: u32,
    dirty: bool,
    available: bool,
    additions: u32,
    errors: u32,
}

impl VehiclePbrState {
    const fn new() -> Self {
        Self {
            mod_path: String::new(),
            keys: BTreeSet::new(),
            last_write: 0,
            last_key: 0,
            dirty: false,
            available: false,
            additions: 0,
            errors: 0,
        }
    }
}

static STATE: SrwLock<VehiclePbrState> = SrwLock::new(VehiclePbrState::new());

pub fn initialize_vehicle_pbr(base_dir: &str) {
    let mut state = STATE.write();
    state.mod_path = format!(
        "{}rtx-remix\\mods\\prototype_rtx_vehicle_pbr\\mod.usda",
        base_dir
    );
    // Install the mod explicitly; never recreate a user-disabled/removed mod.
    let Ok(meta) = fs::metadata(&state.mod_path) else {
        return;
    };
    if meta.len() > 2 * 1024 * 1024 {
        return;
    }
    let Ok(bytes) = fs::read(&state.mod_path) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    state.available = text.contains("# prototype-vehicle-pbr-v1");
    if state.available {
        state.keys = read_keys(&text);
    }
    state.last_write = unsafe { GetTickCount() };
    log_msg!(
        "[V22-PBR] generated body material catalog enabled={} keys={}\n",
        state.available as i32,
        state.keys.len()
    );
}

pub fn queue_vehicle_pbr(key: u64) {
    let mut state = STATE.write();
    if !state.available || state.additions >= 128 || state.keys.len() >= MAX_KEYS {
        return;
    }
    if key != 0 && state.keys.insert(key) {
        state.dirty = true;
        state.additions += 1;
        state.last_key = unsafe { GetTickCount() };
    }
}

pub fn flush_vehicle_pbr() {
    let mut state = STATE.write();
    let now = unsafe { GetTickCount() };
    // No texture readbacks, device calls or USD writes in a draw. Batch new
    // colours at most once per minute, after a 5s quiet period. Some runtimes
    // reload USD live; others apply new keys on the next launch.
    if !state.dirty
        || now.wrapping_sub(state.last_write) < 60000
        || now.wrapping_sub(state.last_key) < 5000
    {
        return;
    }
    state.last_write = now;
    let pending = format!("{}.tmp", state.mod_path);
    let text = layer(&state.keys);
    let wrote = fs::write(&pending, text.as_bytes()).is_ok();
    let moved = if wrote {
        match (
            CString::new(pending.as_str()),
            CString::new(state.mod_path.as_str()),
        ) {
            (Ok(src), Ok(dst)) => unsafe {
                MoveFileExA(src.as_ptr() as *const u8, dst.as_ptr() as *const u8, MOVEFILE_REPLACE_EXISTING)
                    != 0
            },
            _ => false,
        }
    } else {
        false
    };
    if moved {
        state.dirty = false;
        log_msg!(
            "[V22-PBR] published keys={}; new colours load on USD refresh or next launch\n",
            state.keys.len()
        );
    } else {
        let errs = state.errors;
        state.errors += 1;
        if errs < 3 {
            log_msg!("[V22-PBR] catalog write failed; legacy paint preserved\n");
        }
    }
}
