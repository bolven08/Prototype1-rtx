use crate::ffi::d3d9::{
    com_add_ref, com_release, com_vtable, dev_create_vertex_buffer, failed, succeeded, vb_get_desc,
    D3DLOCK_DISCARD, D3DLOCK_READONLY, D3DPOOL_DEFAULT, D3DUSAGE_DYNAMIC, D3DUSAGE_WRITEONLY,
    D3DVERTEXBUFFER_DESC, DWORD, HRESULT, IDirect3DDevice9, IDirect3DVertexBuffer9, UINT,
};
use crate::ffi::minhook::{MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_RemoveHook, MH_OK};
use crate::log_msg;
use crate::policy::buffer_mirror::BufferMirror;
use crate::sync::SrwLock;
use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

pub type ParticleBufferWriteObserver = fn(*mut IDirect3DVertexBuffer9, UINT, UINT, DWORD);
pub type RawBufferLockObserver = fn(*mut c_void, UINT, UINT, *mut c_void, DWORD);
pub type RawBufferUnlockObserver = fn(*mut c_void);

type LockFn = unsafe extern "system" fn(
    *mut IDirect3DVertexBuffer9,
    UINT,
    UINT,
    *mut *mut c_void,
    DWORD,
) -> HRESULT;
type UnlockFn = unsafe extern "system" fn(*mut IDirect3DVertexBuffer9) -> HRESULT;

static ORIGINAL_LOCK: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIGINAL_UNLOCK: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static LOCK_ADDRESS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static UNLOCK_ADDRESS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ACTIVE: AtomicBool = AtomicBool::new(false);
static WRITE_OBSERVER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static RAW_LOCK_OBSERVER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static RAW_UNLOCK_OBSERVER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

struct Entry {
    buffer: usize,
    mirror: Option<Box<BufferMirror>>,
    mapped: usize,
    offset: usize,
    size: usize,
    flags: DWORD,
    touched: u64,
}

impl Entry {
    const EMPTY: Self = Self {
        buffer: 0,
        mirror: None,
        mapped: 0,
        offset: 0,
        size: 0,
        flags: 0,
        touched: 0,
    };
}

struct ProbeState {
    entries: [Entry; 32],
    touch: u64,
}

static PROBE: SrwLock<ProbeState> = SrwLock::new(ProbeState {
    entries: [Entry::EMPTY; 32],
    touch: 0,
});

// V60.4: Lightweight always-on CPU shadow mirror strictly for the 1-2 dynamic particle vertex
// buffers observed inside active occlusion queries (`V33-QUERY`). Preserves pre-discard vertex
// bytes across Prototype's mid-query `D3DLOCK_DISCARD` ring-buffer wraps (which previously dropped
// 66-72% of fire & smoke particle draws in heavy combat/intro scenes, causing violent flickering).
// Never AddRefs game buffers so `D3DPOOL_DEFAULT` resources cannot leak across `Device::Reset`.
const REPLAY_MIRROR_SLOTS: usize = 8;
pub const REPLAY_MIRROR_MAX_BYTES: usize = 1024 * 1024;

struct ReplayMirrorState {
    entries: [Entry; REPLAY_MIRROR_SLOTS],
    touch: u64,
}

static REPLAY_MIRROR: SrwLock<ReplayMirrorState> = SrwLock::new(ReplayMirrorState {
    entries: [Entry::EMPTY; REPLAY_MIRROR_SLOTS],
    touch: 0,
});
static REPLAY_WATCH_COUNT: AtomicUsize = AtomicUsize::new(0);
static IGNORED_INTERNAL_VB: AtomicUsize = AtomicUsize::new(0);

/// Marks the plugin's own internal replay scratch VB so its locks bypass write invalidation
/// and CPU mirroring.
pub fn set_ignored_internal_particle_vb(buffer: *mut IDirect3DVertexBuffer9) {
    IGNORED_INTERNAL_VB.store(buffer as usize, Ordering::Release);
}

/// Registers a dynamic particle VB (`size <= REPLAY_MIRROR_MAX_BYTES`) for lightweight CPU write
/// mirroring without taking a COM reference. Safe to call repeatedly per draw.
pub fn watch_replay_particle_vb(buffer: *mut IDirect3DVertexBuffer9, byte_size: usize) {
    let id = buffer as usize;
    if id == 0 || byte_size == 0 || byte_size > REPLAY_MIRROR_MAX_BYTES {
        return;
    }
    if id == IGNORED_INTERNAL_VB.load(Ordering::Relaxed) {
        return;
    }
    // Fast read-only hit check when already registered at matching size.
    if REPLAY_WATCH_COUNT.load(Ordering::Acquire) != 0 {
        let state = REPLAY_MIRROR.read();
        if state.entries.iter().any(|e| {
            e.buffer == id
                && e.mirror
                    .as_ref()
                    .is_some_and(|m| m.bytes.len() == byte_size)
        }) {
            return;
        }
    }
    let mut state = REPLAY_MIRROR.write();
    let next_touch = state.touch.wrapping_add(1);
    if let Some(e) = state.entries.iter_mut().find(|e| e.buffer == id) {
        e.touched = next_touch;
        if e.mirror
            .as_ref()
            .is_none_or(|m| m.bytes.len() != byte_size)
        {
            e.mirror = Some(Box::new(BufferMirror::new(byte_size)));
            e.mapped = 0;
        }
        state.touch = next_touch;
        return;
    }
    let mut slot_idx: Option<usize> = None;
    for (i, e) in state.entries.iter().enumerate() {
        if e.buffer == 0 {
            slot_idx = Some(i);
            break;
        }
        if e.mapped == 0 {
            match slot_idx {
                None => slot_idx = Some(i),
                Some(cur) if e.touched < state.entries[cur].touched => slot_idx = Some(i),
                _ => {}
            }
        }
    }
    let Some(idx) = slot_idx else {
        return;
    };
    let was_empty = state.entries[idx].buffer == 0;
    state.touch = next_touch;
    state.entries[idx] = Entry {
        buffer: id,
        mirror: Some(Box::new(BufferMirror::new(byte_size))),
        mapped: 0,
        offset: 0,
        size: 0,
        flags: 0,
        touched: next_touch,
    };
    if was_empty {
        REPLAY_WATCH_COUNT.fetch_add(1, Ordering::Release);
    }
}

/// Copies `[offset .. offset + bytes)` from the watched dynamic particle VB shadow mirror into
/// `target` (reusing `target`'s existing heap capacity). Returns `false` if any byte is unmirrored.
pub fn read_replay_particle_vb(
    buffer: *mut IDirect3DVertexBuffer9,
    offset: usize,
    bytes: usize,
    target: &mut Vec<u8>,
) -> bool {
    let id = buffer as usize;
    if id == 0 || bytes == 0 || bytes > REPLAY_MIRROR_MAX_BYTES {
        return false;
    }
    if REPLAY_WATCH_COUNT.load(Ordering::Acquire) == 0 {
        return false;
    }
    let state = REPLAY_MIRROR.read();
    let Some(mirror) = state
        .entries
        .iter()
        .find(|e| e.buffer == id && e.mapped == 0)
        .and_then(|e| e.mirror.as_ref())
    else {
        return false;
    };
    if !mirror.range(offset, bytes) || mirror.valid[offset..offset + bytes].contains(&0) {
        return false;
    }
    target.clear();
    target.extend_from_slice(&mirror.bytes[offset..offset + bytes]);
    true
}

/// Releases all replay particle VB shadow mirrors (called on `Device::Reset` and shutdown).
pub fn clear_replay_particle_vb_mirrors() {
    REPLAY_WATCH_COUNT.store(0, Ordering::Release);
    let mut state = REPLAY_MIRROR.write();
    for e in &mut state.entries {
        *e = Entry::EMPTY;
    }
    state.touch = 0;
}

fn find_mut(entries: &mut [Entry; 32], buffer: usize) -> Option<&mut Entry> {
    if buffer == 0 {
        return None;
    }
    entries.iter_mut().find(|e| e.buffer == buffer)
}

unsafe extern "system" fn on_lock(
    buffer: *mut IDirect3DVertexBuffer9,
    offset: UINT,
    size: UINT,
    data: *mut *mut c_void,
    flags: DWORD,
) -> HRESULT {
    let orig: LockFn = std::mem::transmute(ORIGINAL_LOCK.load(Ordering::Acquire));
    let hr = orig(buffer, offset, size, data, flags);
    if !buffer.is_null() && buffer as usize == IGNORED_INTERNAL_VB.load(Ordering::Relaxed) {
        return hr;
    }
    if succeeded(hr) && (flags & D3DLOCK_READONLY) == 0 {
        let obs = WRITE_OBSERVER.load(Ordering::Acquire);
        if !obs.is_null() {
            let f: ParticleBufferWriteObserver = std::mem::transmute(obs);
            f(buffer, offset, size, flags);
        }
        let raw_obs = RAW_LOCK_OBSERVER.load(Ordering::Acquire);
        if !raw_obs.is_null() && !data.is_null() && !(*data).is_null() {
            let f: RawBufferLockObserver = std::mem::transmute(raw_obs);
            f(buffer.cast(), offset, size, *data, flags);
        }
        if REPLAY_WATCH_COUNT.load(Ordering::Acquire) != 0 && !data.is_null() {
            let mut rstate = REPLAY_MIRROR.write();
            if let Some(e) = rstate.entries.iter_mut().find(|e| e.buffer == buffer as usize) {
                e.mapped = 0;
                if let Some(mirror) = e.mirror.as_mut() {
                    let off = offset as usize;
                    let n = if size != 0 {
                        size as usize
                    } else if off <= mirror.bytes.len() {
                        mirror.bytes.len() - off
                    } else {
                        0
                    };
                    let mapped_ptr = *data;
                    if mirror.range(off, n) && n != 0 && !mapped_ptr.is_null() {
                        if (flags & D3DLOCK_DISCARD) != 0 {
                            mirror.invalidate();
                        } else {
                            mirror.valid[off..off + n].fill(0);
                        }
                        e.mapped = mapped_ptr as usize;
                        e.offset = off;
                        e.size = n;
                        e.flags = flags;
                    } else {
                        mirror.invalidate();
                    }
                }
            }
        }
    }
    if ACTIVE.load(Ordering::Relaxed) && succeeded(hr) && !data.is_null() {
        if (flags & D3DLOCK_READONLY) == 0 {
            watch_particle_buffer(buffer);
        }
        let mut state = PROBE.write();
        if let Some(e) = find_mut(&mut state.entries, buffer as usize) {
            e.mapped = 0;
            if (flags & D3DLOCK_READONLY) == 0 {
                if let Some(mirror) = e.mirror.as_mut() {
                    let off = offset as usize;
                    let n = if size != 0 {
                        size as usize
                    } else if off <= mirror.bytes.len() {
                        mirror.bytes.len() - off
                    } else {
                        0
                    };
                    let mapped_ptr = *data;
                    if mirror.range(off, n) && n != 0 && !mapped_ptr.is_null() {
                        if (flags & D3DLOCK_DISCARD) != 0 {
                            mirror.invalidate();
                        } else {
                            mirror.valid[off..off + n].fill(0);
                        }
                        e.mapped = mapped_ptr as usize;
                        e.offset = off;
                        e.size = n;
                        e.flags = flags;
                    } else {
                        mirror.invalidate();
                    }
                }
            }
        }
    }
    hr
}

unsafe extern "system" fn on_unlock(buffer: *mut IDirect3DVertexBuffer9) -> HRESULT {
    if !buffer.is_null() && buffer as usize == IGNORED_INTERNAL_VB.load(Ordering::Relaxed) {
        let orig: UnlockFn = std::mem::transmute(ORIGINAL_UNLOCK.load(Ordering::Acquire));
        return orig(buffer);
    }
    let raw_unlock = RAW_UNLOCK_OBSERVER.load(Ordering::Acquire);
    if !raw_unlock.is_null() {
        let f: RawBufferUnlockObserver = std::mem::transmute(raw_unlock);
        f(buffer.cast());
    }
    if REPLAY_WATCH_COUNT.load(Ordering::Acquire) != 0 {
        let mut rstate = REPLAY_MIRROR.write();
        if let Some(e) = rstate.entries.iter_mut().find(|e| e.buffer == buffer as usize) {
            if e.mapped != 0 {
                if let Some(mirror) = e.mirror.as_mut() {
                    let src = std::slice::from_raw_parts(e.mapped as *const u8, e.size);
                    mirror.write(e.offset, Some(src), e.size, (e.flags & D3DLOCK_DISCARD) != 0);
                }
            }
            e.mapped = 0;
        }
    }
    if ACTIVE.load(Ordering::Relaxed) {
        let mut state = PROBE.write();
        if let Some(e) = find_mut(&mut state.entries, buffer as usize) {
            if e.mapped != 0 {
                if let Some(mirror) = e.mirror.as_mut() {
                    let src = std::slice::from_raw_parts(e.mapped as *const u8, e.size);
                    mirror.write(e.offset, Some(src), e.size, (e.flags & D3DLOCK_DISCARD) != 0);
                }
            }
            e.mapped = 0;
        }
    }
    let orig: UnlockFn = std::mem::transmute(ORIGINAL_UNLOCK.load(Ordering::Acquire));
    let hr = orig(buffer);
    if failed(hr) {
        if REPLAY_WATCH_COUNT.load(Ordering::Acquire) != 0 {
            let mut rstate = REPLAY_MIRROR.write();
            if let Some(e) = rstate.entries.iter_mut().find(|e| e.buffer == buffer as usize) {
                if let Some(mirror) = e.mirror.as_mut() {
                    mirror.invalidate();
                }
            }
        }
        if ACTIVE.load(Ordering::Relaxed) {
            let mut state = PROBE.write();
            if let Some(e) = find_mut(&mut state.entries, buffer as usize) {
                if let Some(mirror) = e.mirror.as_mut() {
                    mirror.invalidate();
                }
            }
        }
    }
    hr
}

pub fn set_particle_buffer_write_observer(observer: Option<ParticleBufferWriteObserver>) {
    let ptr = observer.map_or(std::ptr::null_mut(), |f| f as *mut c_void);
    WRITE_OBSERVER.store(ptr, Ordering::Release);
}

pub fn set_raw_buffer_lock_observers(
    on_lock_obs: Option<RawBufferLockObserver>,
    on_unlock_obs: Option<RawBufferUnlockObserver>,
) {
    RAW_LOCK_OBSERVER.store(
        on_lock_obs.map_or(std::ptr::null_mut(), |f| f as *mut c_void),
        Ordering::Release,
    );
    RAW_UNLOCK_OBSERVER.store(
        on_unlock_obs.map_or(std::ptr::null_mut(), |f| f as *mut c_void),
        Ordering::Release,
    );
}

pub fn particle_probe_lock_address() -> *mut c_void {
    LOCK_ADDRESS.load(Ordering::Acquire)
}

pub fn particle_probe_unlock_address() -> *mut c_void {
    UNLOCK_ADDRESS.load(Ordering::Acquire)
}

pub unsafe fn can_observe_particle_buffer_writes(buffer: *mut IDirect3DVertexBuffer9) -> bool {
    let lock_addr = LOCK_ADDRESS.load(Ordering::Acquire);
    !buffer.is_null() && !lock_addr.is_null() && *com_vtable(buffer.cast()).add(11) == lock_addr
}

pub unsafe fn initialize_particle_probe(device: *mut IDirect3DDevice9) -> bool {
    if !LOCK_ADDRESS.load(Ordering::Acquire).is_null()
        && !UNLOCK_ADDRESS.load(Ordering::Acquire).is_null()
    {
        return true;
    }
    let mut temp: *mut IDirect3DVertexBuffer9 = std::ptr::null_mut();
    if failed(dev_create_vertex_buffer(
        device,
        64,
        D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY,
        0,
        D3DPOOL_DEFAULT,
        &mut temp,
        std::ptr::null_mut(),
    )) || temp.is_null()
    {
        return false;
    }
    let table = com_vtable(temp.cast());
    let a = *table.add(11);
    let b = *table.add(12);
    let mut orig_a: *mut c_void = std::ptr::null_mut();
    let mut orig_b: *mut c_void = std::ptr::null_mut();
    let created_a = MH_CreateHook(a, on_lock as *mut c_void, &mut orig_a) == MH_OK;
    let created_b = created_a && MH_CreateHook(b, on_unlock as *mut c_void, &mut orig_b) == MH_OK;
    if created_b {
        ORIGINAL_LOCK.store(orig_a, Ordering::Release);
        ORIGINAL_UNLOCK.store(orig_b, Ordering::Release);
    }
    let ok = created_b && MH_EnableHook(a) == MH_OK && MH_EnableHook(b) == MH_OK;
    if !ok {
        if created_a {
            MH_DisableHook(a);
            MH_RemoveHook(a);
        }
        if created_b {
            MH_DisableHook(b);
            MH_RemoveHook(b);
        }
    } else {
        LOCK_ADDRESS.store(a, Ordering::Release);
        UNLOCK_ADDRESS.store(b, Ordering::Release);
    }
    com_release(temp);
    log_msg!("[V29-PROBE] CPU write observation available={} (no GPU readback)\n", ok as i32);
    ok
}

pub unsafe fn shutdown_particle_probe() {
    end_particle_probe();
    clear_replay_particle_vb_mirrors();
    IGNORED_INTERNAL_VB.store(0, Ordering::Release);
    WRITE_OBSERVER.store(std::ptr::null_mut(), Ordering::Release);
    RAW_LOCK_OBSERVER.store(std::ptr::null_mut(), Ordering::Release);
    RAW_UNLOCK_OBSERVER.store(std::ptr::null_mut(), Ordering::Release);
    let a = LOCK_ADDRESS.swap(std::ptr::null_mut(), Ordering::AcqRel);
    let b = UNLOCK_ADDRESS.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if !a.is_null() {
        MH_DisableHook(a);
        MH_RemoveHook(a);
    }
    if !b.is_null() {
        MH_DisableHook(b);
        MH_RemoveHook(b);
    }
    ORIGINAL_LOCK.store(std::ptr::null_mut(), Ordering::Release);
    ORIGINAL_UNLOCK.store(std::ptr::null_mut(), Ordering::Release);
}

pub unsafe fn end_particle_probe() {
    ACTIVE.store(false, Ordering::Release);
    let mut to_release = [0usize; 32];
    {
        let mut state = PROBE.write();
        for (i, e) in state.entries.iter_mut().enumerate() {
            to_release[i] = e.buffer;
            *e = Entry::EMPTY;
        }
    }
    for p in to_release {
        if p != 0 {
            com_release(p as *mut IDirect3DVertexBuffer9);
        }
    }
}

pub unsafe fn begin_particle_probe() {
    end_particle_probe();
    ACTIVE.store(true, Ordering::Release);
}

pub unsafe fn watch_particle_buffer(buffer: *mut IDirect3DVertexBuffer9) {
    let lock_addr = LOCK_ADDRESS.load(Ordering::Acquire);
    let unlock_addr = UNLOCK_ADDRESS.load(Ordering::Acquire);
    if buffer.is_null() || !ACTIVE.load(Ordering::Acquire) || lock_addr.is_null() {
        return;
    }
    let table = com_vtable(buffer.cast());
    if *table.add(11) != lock_addr || *table.add(12) != unlock_addr {
        return;
    }
    let release = {
        let mut state = PROBE.write();
        if !ACTIVE.load(Ordering::Relaxed) {
            return;
        }
        let buf_id = buffer as usize;
        let next_touch = state.touch + 1;
        if let Some(e) = find_mut(&mut state.entries, buf_id) {
            e.touched = next_touch;
            state.touch = next_touch;
            return;
        }
        let mut desc = D3DVERTEXBUFFER_DESC::default();
        if failed(vb_get_desc(buffer, &mut desc))
            || (desc.usage & D3DUSAGE_DYNAMIC) == 0
            || desc.size == 0
            || desc.size as usize > BufferMirror::LIMIT
        {
            return;
        }
        let mut slot_idx: Option<usize> = None;
        for (i, e) in state.entries.iter().enumerate() {
            if e.buffer == 0 {
                slot_idx = Some(i);
                break;
            }
            if e.mapped == 0 {
                match slot_idx {
                    None => slot_idx = Some(i),
                    Some(cur) if e.touched < state.entries[cur].touched => slot_idx = Some(i),
                    _ => {}
                }
            }
        }
        let Some(idx) = slot_idx else {
            return;
        };
        let mirror = Box::new(BufferMirror::new(desc.size as usize));
        com_add_ref(buffer);
        let release = state.entries[idx].buffer;
        state.touch = next_touch;
        state.entries[idx] = Entry {
            buffer: buf_id,
            mirror: Some(mirror),
            mapped: 0,
            offset: 0,
            size: 0,
            flags: 0,
            touched: next_touch,
        };
        release
    };
    if release != 0 {
        com_release(release as *mut IDirect3DVertexBuffer9);
    }
}

pub unsafe fn dump_particle_buffer<W: Write>(
    log: &mut W,
    directory: &str,
    sample: u32,
    buffer: *mut IDirect3DVertexBuffer9,
    offset: usize,
    bytes: usize,
    inline_data: *const c_void,
) {
    if bytes == 0 || bytes > BufferMirror::LIMIT {
        return;
    }
    let mut snapshot = vec![0u8; bytes];
    let ready = if !inline_data.is_null() {
        let src = std::slice::from_raw_parts((inline_data as *const u8).add(offset), bytes);
        snapshot.copy_from_slice(src);
        true
    } else {
        let state = PROBE.read();
        state
            .entries
            .iter()
            .find(|e| e.buffer == buffer as usize)
            .and_then(|e| e.mirror.as_ref())
            .is_some_and(|m| m.read(offset, bytes, &mut snapshot))
    };
    if !ready {
        let _ = writeln!(log, " PARTICLE_INPUT status=unavailable offset={offset} bytes={bytes}");
        return;
    }
    let name = format!("particle_{sample:04}.vb");
    let path = format!("{directory}\\{name}");
    let Ok(mut f) = File::create(&path) else {
        let _ = writeln!(log, " PARTICLE_INPUT status=file-error");
        return;
    };
    let written = f.write_all(&snapshot).is_ok() && f.flush().is_ok();
    let _ = writeln!(
        log,
        " PARTICLE_INPUT status={} file={name} offset={offset} bytes={bytes} source={}",
        if written { "saved" } else { "file-error" },
        if !inline_data.is_null() {
            "inline"
        } else {
            "observed-write"
        }
    );
}
