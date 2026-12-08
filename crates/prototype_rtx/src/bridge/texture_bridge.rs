use crate::bridge::api_lights::should_suppress_native_additive_light_pass;
use crate::bridge::facade_glow::{
    is_facade_glow_pair, record_rear_lod_culled, report_facade_glow, reset_facade_glow,
    warmup_facade_glow, FacadeGlowDraw,
};
use crate::bridge::remix_api_client::{
    configure_remix_api_from_ini_path, is_static_ffp_vs_excluded, record_suppressed_additive_pass,
    static_ffp_bypass_enabled,
};
use crate::bridge::particle_atlas::{prepare_premultiplied_atlas, reset_particle_atlases};
use crate::bridge::particle_blend::{build_particle_residual_shader, ParticleBlendDraw};
use crate::bridge::particle_probe::{begin_particle_probe, dump_particle_buffer, end_particle_probe};
use crate::bridge::particle_query_replay::{
    get_particle_query_replay_stats, particle_query_replay_frame, queue_particle_query_replay,
    reset_particle_query_replay, set_particle_query_replay_enabled, ParticleQueryReplayStats,
};
use crate::bridge::render_performance::{configure_render_performance, render_optimizations_enabled};
use crate::bridge::sky_reader_client::read_remix_sky_mode;
use crate::bridge::smoke_bridge::{
    record_rear_smoke_culled, report_smoke_bridge, reset_smoke_bridge, warmup_smoke_bridge,
    SmokeDraw,
};
use crate::bridge::submission_diagnostics::{
    current_depth_query_state, dump_submission_state, mark_plugin_raster_query,
    reset_submission_diagnostics, set_submission_query_barrier, submission_order, trace_submission,
    DepthQueryState,
};
use crate::bridge::sun_bridge::{
    configure_sun_bridge, has_fresh_skydome_sample, observe_sky_sun, reset_sun_observation,
    update_sun_bridge,
};
use crate::bridge::vehicle_paint::{
    baked_vehicle_paint_register, prepare_vehicle_paint, report_vehicle_paint, reset_vehicle_paint,
    vehicle_paint_hashes, vehicle_paint_status,
};
use crate::bridge::vehicle_pbr::{flush_vehicle_pbr, initialize_vehicle_pbr};
use crate::bridge::vertex_range_guard::{
    inspect_bound_geometry_for_static_ffp, set_vertex_range_guard_enabled, IndexedDrawPlan,
    StaticFfpGeometryInspection,
};
use crate::bridge::vram_guard::is_transition_cooldown_active;
use crate::bridge::window_glow::{report_window_glow, reset_window_glow, WindowGlowDraw};
use crate::engine::main_camera::{current_main_camera_eye_forward, current_main_camera_vp};
use crate::engine::visibility::{
    configure_engine_visibility, configure_smart360, depth_pass_optimization_active,
    engine_visibility_frame, is_smart360_active, native_shadow_optimization_active,
    record_depth_offscreen_skipped, record_depth_small_skipped, record_preserved_light,
    record_rear_particle_culled, report_engine_visibility, smart360_config_snapshot,
    smart360_cull_rear_particles_active, smart360_depth_min_primitives,
    smart360_emissive_lod_active, smart360_offscreen_depth_skip_active,
};
use crate::ffi::d3d9::{
    com_add_ref, com_release, d3dshader_version_major, dev_create_pixel_shader, dev_create_query,
    dev_create_texture, dev_create_vertex_shader, dev_get_fvf, dev_get_indices,
    dev_get_pixel_shader, dev_get_pixel_shader_constant_b, dev_get_pixel_shader_constant_f,
    dev_get_render_state, dev_get_render_target, dev_get_sampler_state, dev_get_stream_source,
    dev_get_texture, dev_get_texture_stage_state, dev_get_transform, dev_get_vertex_declaration,
    dev_get_vertex_shader, dev_get_vertex_shader_constant_f, dev_get_viewport, dev_set_fvf,
    dev_set_pixel_shader, dev_set_render_state, dev_set_sampler_state, dev_set_texture,
    dev_set_texture_stage_state, dev_set_vertex_declaration, dev_set_vertex_shader, failed,
    ib_get_desc, ps_get_function,
    query_issue, res_get_type, succeeded, surf_get_desc, tex_get_level_count, tex_get_level_desc,
    tex_lock_rect, tex_unlock_rect, vb_get_desc, vdecl_get_declaration, vs_get_function, ComRef,
    D3DBLENDOP_ADD, D3DBLEND_INVSRCALPHA, D3DBLEND_ONE, D3DBLEND_SRCALPHA, D3DCMP_LESSEQUAL,
    D3DFMT_A16B16G16R16F, D3DFMT_A1R5G5B5, D3DFMT_A4R4G4B4, D3DFMT_A8B8G8R8, D3DFMT_A8R8G8B8,
    D3DFMT_DXT1, D3DFMT_DXT2, D3DFMT_DXT3, D3DFMT_DXT4, D3DFMT_DXT5, D3DFMT_R5G6B5,
    D3DFMT_UNKNOWN, D3DFMT_X8B8G8R8, D3DFMT_X8R8G8B8, D3DFORMAT, D3DINDEXBUFFER_DESC,
    D3DISSUE_BEGIN, D3DISSUE_END, D3DLOCKED_RECT, D3DLOCK_READONLY, D3DMATRIX, D3DPOOL_MANAGED, D3DPRIMITIVETYPE, D3DQUERYTYPE_OCCLUSION, D3DRENDERSTATETYPE,
    D3DRS_ALPHABLENDENABLE, D3DRS_ALPHAFUNC, D3DRS_ALPHAREF, D3DRS_ALPHATESTENABLE, D3DRS_BLENDOP,
    D3DRS_COLORVERTEX, D3DRS_COLORWRITEENABLE, D3DRS_CULLMODE, D3DRS_DEPTHBIAS, D3DRS_DESTBLEND,
    D3DRS_LIGHTING,
    D3DRS_SLOPESCALEDEPTHBIAS, D3DRS_SRCBLEND, D3DRS_TEXTUREFACTOR, D3DRS_ZENABLE, D3DRS_ZFUNC,
    D3DRS_ZWRITEENABLE, D3DRTYPE_TEXTURE, D3DSAMPLERSTATETYPE, D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV,
    D3DSAMP_ADDRESSW, D3DSAMP_BORDERCOLOR, D3DSAMP_MAGFILTER, D3DSAMP_MAXANISOTROPY,
    D3DSAMP_MAXMIPLEVEL, D3DSAMP_MINFILTER, D3DSAMP_MIPFILTER, D3DSAMP_MIPMAPLODBIAS,
    D3DSAMP_SRGBTEXTURE, D3DSURFACE_DESC, D3DTA_ALPHAREPLICATE, D3DTA_CURRENT, D3DTA_DIFFUSE,
    D3DTA_TEXTURE, D3DTA_TFACTOR, D3DTEXTURESTAGESTATETYPE, D3DTOP_DISABLE, D3DTOP_MODULATE,
    D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTS_PROJECTION, D3DTS_VIEW, D3DTS_WORLD,
    D3DTSS_ALPHAARG1, D3DTSS_ALPHAARG2, D3DTSS_ALPHAOP, D3DTSS_COLORARG1, D3DTSS_COLORARG2,
    D3DTSS_COLOROP, D3DTSS_TEXCOORDINDEX, D3DTSS_TEXTURETRANSFORMFLAGS, D3DUSAGE_DEPTHSTENCIL,
    D3DUSAGE_RENDERTARGET, D3DVERTEXBUFFER_DESC, D3DVERTEXELEMENT9, D3DVIEWPORT9, D3DZB_TRUE,
    DWORD, IDirect3DBaseTexture9, IDirect3DDevice9, IDirect3DIndexBuffer9, IDirect3DPixelShader9,
    IDirect3DQuery9, IDirect3DSurface9, IDirect3DTexture9, IDirect3DVertexBuffer9,
    IDirect3DVertexDeclaration9, IDirect3DVertexShader9, INT, IUnknown, MAXD3DDECLLENGTH, UINT,
};
use crate::ffi::d3dx9::{
    d3dx_buffer_ptr, D3DXCreateTextureFromFileExA, D3DXDisassembleShader, D3DXSaveTextureToFileA,
    ID3DXBuffer, D3DFMT_FROM_FILE, D3DXIFF_DDS, D3DX_DEFAULT, D3DX_FILTER_NONE, D3DX_FROM_FILE,
};
use crate::log_msg;
use crate::math::bc_image::decode_bc_image;
use crate::math::matrix;
use crate::math::texture_hash::long_texture_hash;
use crate::policy::captured_uv_rules::captured_texcoord_index;
use crate::bridge::api_lights::request_engine_lights_dump;
use crate::policy::hotkey_policy::{
    accept_plugin_hotkeys, plugin_hotkey, valid_capture_label, HotkeyEdge, VK_LIGHT_DUMP_F11,
};
use crate::policy::material_policy::{choose_material_sampler, should_capture_material};
use crate::policy::particle_probe_policy::{particle_byte_range, ParticleSampleWindow};
use crate::policy::particles_policy::{
    classify_particle_pair, evaluate_particle_draw, parse_particles_ini, ParticleCategory,
    ParticleSkipReason, ParticlesConfig,
};
use crate::policy::sky_reader_protocol::SkyReaderSnapshot;
use crate::policy::static_ffp_policy::{
    evaluate_static_ffp_candidate, is_sky_like_depth_state, StaticFfpCandidate, StaticFfpReject,
};
use crate::policy::visibility_policy::{
    is_zfill_wvp_offscreen, should_cull_rear_emissive, should_cull_rear_particle, Smart360Config,
};
use crate::scopes::draw_state_scope::TextureCoordinatesScope;
use crate::scopes::ffp_texture_scope::SingleTextureScope;
use crate::shaders::shader_fixes::{
    bake_backdrop_albedo, camo_vehicle_lod_register, is_additive_pass_candidate,
    is_backdrop_material, is_captured_shadow_target, is_captured_zfill_pair_ex,
    is_d331_zfill_pair, is_depth_color_prepass, is_depth_disabled_soft_sprite,
    is_direct_sprite_pair, is_managed_diagnostic_texture, is_midground_pair, is_opaque_midground,
    is_planar_lod_pair, is_rgb_only_additive_pair, is_sky_or_backdrop_material,
    is_soft_sprite_blend, is_soft_sprite_pair, is_vertex_captured_fire, is_volume_smoke_pair,
    is_water_material_pair, is_window_glow_pair, pack_glass_material, pack_vehicle_paint,
    relocate_pixel_sampler0, solid_vehicle_register, swap_planar_texcoord_semantics,
    vehicle_glass_registers, verified_additive_pass, verified_albedo_sampler,
    vertex_captured_sprite, window_glow_intensity, CapturedSprite, RasterPass,
};
use crate::shaders::shader_metadata::{
    read_sampler_instructions, read_shader_metadata, ShaderMetadata,
};
use crate::sync::SrwLock;
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CStr, CString};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use windows_sys::Win32::Foundation::{GetLastError, BOOL, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryA, DeleteFileA, GetFileAttributesA, FILE_ATTRIBUTE_DIRECTORY, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, INVALID_FILE_ATTRIBUTES,
};
use windows_sys::Win32::System::Environment::GetEnvironmentVariableA;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameA;
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntA, GetPrivateProfileStringA,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const SAMPLER_STATES: [D3DSAMPLERSTATETYPE; 11] = [
    D3DSAMP_ADDRESSU,
    D3DSAMP_ADDRESSV,
    D3DSAMP_ADDRESSW,
    D3DSAMP_BORDERCOLOR,
    D3DSAMP_MAGFILTER,
    D3DSAMP_MINFILTER,
    D3DSAMP_MIPFILTER,
    D3DSAMP_MIPMAPLODBIAS,
    D3DSAMP_MAXMIPLEVEL,
    D3DSAMP_MAXANISOTROPY,
    D3DSAMP_SRGBTEXTURE,
];

const STAGE_6_TYPES: [D3DTEXTURESTAGESTATETYPE; 6] = [
    D3DTSS_COLOROP,
    D3DTSS_COLORARG1,
    D3DTSS_COLORARG2,
    D3DTSS_ALPHAOP,
    D3DTSS_ALPHAARG1,
    D3DTSS_ALPHAARG2,
];

#[derive(Clone, Copy)]
pub struct ShaderMatrices {
    pub world: D3DMATRIX,
    pub wvp: D3DMATRIX,
    pub has_world: bool,
    pub has_wvp: bool,
    pub hash: u64,
}

impl Default for ShaderMatrices {
    fn default() -> Self {
        Self {
            world: matrix::identity(),
            wvp: matrix::identity(),
            has_world: false,
            has_wvp: false,
            hash: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct DrawCallInfo {
    pub prim_type: D3DPRIMITIVETYPE,
    pub indexed: bool,
    pub base_vertex: INT,
    pub min_vertex: UINT,
    pub vertex_count: UINT,
    pub start_element: UINT,
    pub primitive_count: UINT,
    pub user_memory: bool,
    pub user_vertices: *const c_void,
    pub user_indices: *const c_void,
    pub user_stride: UINT,
    pub user_index_format: D3DFORMAT,
}

impl DrawCallInfo {
    pub fn buffered(
        prim_type: D3DPRIMITIVETYPE,
        indexed: bool,
        base_vertex: INT,
        min_vertex: UINT,
        vertex_count: UINT,
        start_element: UINT,
        primitive_count: UINT,
    ) -> Self {
        Self {
            prim_type,
            indexed,
            base_vertex,
            min_vertex,
            vertex_count,
            start_element,
            primitive_count,
            user_memory: false,
            user_vertices: std::ptr::null(),
            user_indices: std::ptr::null(),
            user_stride: 0,
            user_index_format: D3DFMT_UNKNOWN,
        }
    }
}

struct ShaderInfo {
    owner: *mut IUnknown, // retained: prevents pointer reuse in the lookup
    hash: u64,
    samplers: u16,
    usage_known: bool,
    pixel: bool,
    rule_stage: i32,
    rule_uv: i32, // -1 uses a verified pair rule, otherwise preserves current UV
    bytes: Vec<DWORD>,
    assembly: String,
    metadata: ShaderMetadata,
    planar_vs: *mut IDirect3DVertexShader9,
    planar_ps: *mut IDirect3DPixelShader9,
    planar_attempted: bool,
    relocated_ps: *mut IDirect3DPixelShader9,
    relocate_attempted: bool,
    fire_vs: *mut IDirect3DVertexShader9,
    fire_attempted: bool,
    residual_vs: *mut IDirect3DVertexShader9,
    residual_attempted: bool,
}

unsafe impl Send for ShaderInfo {}

#[derive(Clone, Copy)]
struct ShaderSnap {
    key: usize,
    hash: u64,
    samplers: u16,
    usage_known: bool,
    rule_stage: i32,
    rule_uv: i32,
    albedo_sampler: i32,
    world_register: i32,
    wvp_register: i32,
    relocated_ps: *mut IDirect3DPixelShader9,
}

impl ShaderInfo {
    fn snap(&self, key: usize) -> ShaderSnap {
        ShaderSnap {
            key,
            hash: self.hash,
            samplers: self.samplers,
            usage_known: self.usage_known,
            rule_stage: self.rule_stage,
            rule_uv: self.rule_uv,
            albedo_sampler: self.metadata.albedo_sampler,
            world_register: self.metadata.world_register,
            wvp_register: self.metadata.wvp_register,
            relocated_ps: self.relocated_ps,
        }
    }
}

#[derive(Clone, Copy)]
struct PaintTexture {
    color: DWORD,
    texture: *mut IDirect3DTexture9,
}

unsafe impl Send for PaintTexture {}

impl PaintTexture {
    const fn empty() -> Self {
        Self {
            color: 0,
            texture: std::ptr::null_mut(),
        }
    }
}

#[derive(Clone, Copy)]
struct BackdropTexture {
    source: *mut IDirect3DBaseTexture9,
    result: *mut IDirect3DTexture9,
}

unsafe impl Send for BackdropTexture {}

impl BackdropTexture {
    const fn empty() -> Self {
        Self {
            source: std::ptr::null_mut(),
            result: std::ptr::null_mut(),
        }
    }
}

#[derive(Clone, Copy)]
struct RouteProbe {
    ps: u64,
    seen: u64,
    world: u64,
    paint: u64,
    raster: u64,
    donor: u64,
    bound: u64,
    uv: u64,
    stages: u64,
    completed: u64,
}

impl RouteProbe {
    const fn new(ps: u64) -> Self {
        Self {
            ps,
            seen: 0,
            world: 0,
            paint: 0,
            raster: 0,
            donor: 0,
            bound: 0,
            uv: 0,
            stages: 0,
            completed: 0,
        }
    }

    fn reset(&mut self) {
        let ps = self.ps;
        *self = Self::new(ps);
    }
}

// Atomics for depth-batch barrier so `end_depth_batch()` is reentrant and never
// contends with `STATE` when called from `on_issue` or `Drop`.
static DEPTH_BATCH: AtomicPtr<IDirect3DQuery9> = AtomicPtr::new(std::ptr::null_mut());
static DEPTH_BATCH_LENGTH: AtomicU32 = AtomicU32::new(0);
static DEPTH_BATCHING: AtomicBool = AtomicBool::new(false);
static PROFILE_DEPTH_BATCHES: AtomicBool = AtomicBool::new(false);
static DEPTH_QUERY: AtomicPtr<IDirect3DQuery9> = AtomicPtr::new(std::ptr::null_mut());
static QUERY_FAILURES: AtomicU32 = AtomicU32::new(0);
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);

// Lock-free hot-path draw/pass counters to eliminate per-draw SrwLock write contention.
static HOT_FRAME_WORLD: AtomicU64 = AtomicU64::new(0);
static HOT_FRAME_OVERRIDES: AtomicU64 = AtomicU64::new(0);
static HOT_FRAME_UNMAPPED: AtomicU64 = AtomicU64::new(0);
static HOT_FRAME_AVOIDED_STATE: AtomicU64 = AtomicU64::new(0);
static HOT_FRAME_UV: AtomicU64 = AtomicU64::new(0);
static HOT_FRAME_RASTER_DEPTH: AtomicU64 = AtomicU64::new(0);
static HOT_NATIVE_SHADOW_DRAWS: AtomicU32 = AtomicU32::new(0);
static HOT_DEPTH_COLOR_DRAWS: AtomicU32 = AtomicU32::new(0);
static HOT_DEPTH_COLOR_PRIMS: AtomicU64 = AtomicU64::new(0);
static HOT_DEPTH_CAMERA_SKIPS: AtomicU32 = AtomicU32::new(0);
static HOT_MASKED_DEPTH_FORWARDS: AtomicU32 = AtomicU32::new(0);
static HOT_DEPTH_BATCH_OPENS: AtomicU32 = AtomicU32::new(0);
static HOT_DEPTH_BATCH_REUSES: AtomicU32 = AtomicU32::new(0);
static HOT_PROFILE_DEPTH_DRAWS: AtomicU32 = AtomicU32::new(0);

// V59: `[Particles]` config + lock-free per-frame particle budget & telemetry counters.
static PARTICLES_CONFIG: SrwLock<ParticlesConfig> = SrwLock::new(ParticlesConfig {
    disable_smoke: false,
    disable_fire: false,
    disable_dust_and_sprites: false,
    disable_particle_query_replay: false,
    particle_max_distance: 95.0,
    particle_max_draws_per_frame: 96,
});
static REPLAY_QUERIED_INI_FLAG: AtomicBool = AtomicBool::new(true);
static FRAME_PARTICLES_KEPT: AtomicU32 = AtomicU32::new(0);
static PARTICLES_KEPT_TOTAL: AtomicU64 = AtomicU64::new(0);
static PARTICLES_SKIPPED_DISABLED: AtomicU64 = AtomicU64::new(0);
static PARTICLES_SKIPPED_DISTANCE: AtomicU64 = AtomicU64::new(0);
static PARTICLES_SKIPPED_BUDGET: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default)]
pub struct ParticleTelemetrySnapshot {
    pub kept: u64,
    pub skipped_disabled: u64,
    pub skipped_distance: u64,
    pub skipped_budget: u64,
}

static LAST_PARTICLE_TELEMETRY: SrwLock<ParticleTelemetrySnapshot> =
    SrwLock::new(ParticleTelemetrySnapshot {
        kept: 0,
        skipped_disabled: 0,
        skipped_distance: 0,
        skipped_budget: 0,
    });

pub fn particles_config() -> ParticlesConfig {
    *PARTICLES_CONFIG.read()
}

pub fn set_particles_config(cfg: ParticlesConfig) {
    let clean = cfg.sanitized();
    *PARTICLES_CONFIG.write() = clean;
    let replay_allow =
        REPLAY_QUERIED_INI_FLAG.load(Ordering::Relaxed) && !clean.disable_particle_query_replay;
    unsafe {
        set_particle_query_replay_enabled(replay_allow);
    }
}

pub fn particle_telemetry_snapshot() -> ParticleTelemetrySnapshot {
    *LAST_PARTICLE_TELEMETRY.read()
}

// ============================================================================
// V60 Stage 0: `[V60-STATIC-FFP]` Telemetry & Top-VS Tracker
// ============================================================================

static SFFP_BYPASSED: AtomicU64 = AtomicU64::new(0);
static SFFP_KEPT_VS: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_NON_INDEXED: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_COOLDOWN: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_SPECIAL: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_SKY: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_EXCLUDED: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_NO_WORLD: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_BLEND: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_SKINNED: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_DECL: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_OFFSET: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_MUTATED: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_UNVERIFIED: AtomicU64 = AtomicU64::new(0);
static SFFP_REJ_DYNAMIC: AtomicU64 = AtomicU64::new(0);

#[inline]
fn record_static_ffp_reject(reject: StaticFfpReject) {
    SFFP_KEPT_VS.fetch_add(1, Ordering::Relaxed);
    match reject {
        StaticFfpReject::NonIndexed => {
            SFFP_REJ_NON_INDEXED.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::Cooldown => {
            SFFP_REJ_COOLDOWN.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::SkyOrDepthState => {
            SFFP_REJ_SKY.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::SpecialPass => {
            SFFP_REJ_SPECIAL.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::ExcludedVs => {
            SFFP_REJ_EXCLUDED.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::NoWorldMatrix => {
            SFFP_REJ_NO_WORLD.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::AlphaBlend => {
            SFFP_REJ_BLEND.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::SkinnedOrUi => {
            SFFP_REJ_SKINNED.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::MissingDecl | StaticFfpReject::UnsupportedDecl => {
            SFFP_REJ_DECL.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::UnsupportedGeometryOffset => {
            SFFP_REJ_OFFSET.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::MutatedBuffer => {
            SFFP_REJ_MUTATED.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::UnverifiedRange => {
            SFFP_REJ_UNVERIFIED.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::DynamicBuffer => {
            SFFP_REJ_DYNAMIC.fetch_add(1, Ordering::Relaxed);
        }
        StaticFfpReject::None | StaticFfpReject::Disabled => {}
    }
}

// V60.1: One-shot 1-frame diagnostic dump for `ZWRITEENABLE==0` / sky / non-scene draws.
static SFFP_DUMP_ACTIVE: AtomicBool = AtomicBool::new(false);

struct SffpSkyDumpState {
    frame: u32,
    seen: HashSet<(u64, u64, u32, u32, u32, u32, u8)>,
}

static SFFP_SKY_DUMP: SrwLock<Option<SffpSkyDumpState>> = SrwLock::new(None);

pub fn request_static_ffp_sky_dump() {
    let mut guard = SFFP_SKY_DUMP.write();
    *guard = Some(SffpSkyDumpState {
        frame: u32::MAX,
        seen: HashSet::with_capacity(64),
    });
    SFFP_DUMP_ACTIVE.store(true, Ordering::Release);
    log_msg!("[V60-STATIC-FFP-DUMP] armed (will log 1 world frame of ZWrite=0 / sky / non-scene draws)\n");
}

#[allow(clippy::too_many_arguments)]
fn record_static_ffp_sky_dump_draw(
    cur_frame: u32,
    ps_hash: u64,
    vs_hash: u64,
    donor: i32,
    tex_type: u32,
    z_enable: u32,
    z_write: u32,
    z_func: u32,
    cull_mode: u32,
    alpha_blend: bool,
    non_scene_camera: bool,
    sky_or_backdrop: bool,
    prim_count: u32,
    decision: StaticFfpReject,
) {
    let mut guard = SFFP_SKY_DUMP.write();
    let Some(st) = guard.as_mut() else {
        SFFP_DUMP_ACTIVE.store(false, Ordering::Release);
        return;
    };
    if st.frame == u32::MAX {
        st.frame = cur_frame;
        log_msg!("[V60-STATIC-FFP-DUMP] begin frame={}\n", cur_frame);
    } else if st.frame != cur_frame {
        let finished_frame = st.frame;
        let count = st.seen.len();
        *guard = None;
        SFFP_DUMP_ACTIVE.store(false, Ordering::Release);
        log_msg!(
            "[V60-STATIC-FFP-DUMP] finished frame={} uniqueEntries={}\n",
            finished_frame,
            count
        );
        return;
    }
    let interesting = z_write == 0
        || z_enable == 0
        || sky_or_backdrop
        || non_scene_camera
        || (tex_type != 0 && tex_type != D3DRTYPE_TEXTURE);
    if !interesting || st.seen.len() >= 64 {
        return;
    }
    let key = (
        ps_hash,
        vs_hash,
        z_enable,
        z_write,
        z_func,
        cull_mode,
        alpha_blend as u8,
    );
    if st.seen.insert(key) {
        log_msg!(
            "[V60-STATIC-FFP-DUMP] frame={} ps={:016X} vs={:016X} donor={} texType={} zEn={} zWr={} zFunc={} cull={} blend={} nonSceneCam={} skyShader={} prims={} decision={:?}\n",
            cur_frame,
            ps_hash,
            vs_hash,
            donor,
            tex_type,
            z_enable,
            z_write,
            z_func,
            cull_mode,
            alpha_blend as i32,
            non_scene_camera as i32,
            sky_or_backdrop as i32,
            prim_count,
            decision
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StaticFfpTelemetrySnapshot {
    pub enabled: bool,
    pub bypassed: u64,
    pub kept_vs: u64,
    pub rej_non_indexed: u64,
    pub rej_cooldown: u64,
    pub rej_special: u64,
    pub rej_sky: u64,
    pub rej_excluded: u64,
    pub rej_no_world: u64,
    pub rej_blend: u64,
    pub rej_skinned: u64,
    pub rej_decl: u64,
    pub rej_offset: u64,
    pub rej_mutated: u64,
    pub rej_unverified: u64,
    pub rej_dynamic: u64,
    pub top_vs: [(u64, u64); 8],
    pub top_vs_count: usize,
}

static STATIC_FFP_VS_TABLE: SrwLock<[(u64, u64); 32]> = SrwLock::new([(0, 0); 32]);
static LAST_STATIC_FFP_TELEMETRY: SrwLock<StaticFfpTelemetrySnapshot> =
    SrwLock::new(StaticFfpTelemetrySnapshot {
        enabled: false,
        bypassed: 0,
        kept_vs: 0,
        rej_non_indexed: 0,
        rej_cooldown: 0,
        rej_special: 0,
        rej_sky: 0,
        rej_excluded: 0,
        rej_no_world: 0,
        rej_blend: 0,
        rej_skinned: 0,
        rej_decl: 0,
        rej_offset: 0,
        rej_mutated: 0,
        rej_unverified: 0,
        rej_dynamic: 0,
        top_vs: [(0, 0); 8],
        top_vs_count: 0,
    });

pub fn reset_static_ffp_telemetry_for_test() {
    SFFP_BYPASSED.store(0, Ordering::Relaxed);
    SFFP_KEPT_VS.store(0, Ordering::Relaxed);
    SFFP_REJ_NON_INDEXED.store(0, Ordering::Relaxed);
    SFFP_REJ_COOLDOWN.store(0, Ordering::Relaxed);
    SFFP_REJ_SPECIAL.store(0, Ordering::Relaxed);
    SFFP_REJ_SKY.store(0, Ordering::Relaxed);
    SFFP_REJ_EXCLUDED.store(0, Ordering::Relaxed);
    SFFP_REJ_NO_WORLD.store(0, Ordering::Relaxed);
    SFFP_REJ_BLEND.store(0, Ordering::Relaxed);
    SFFP_REJ_SKINNED.store(0, Ordering::Relaxed);
    SFFP_REJ_DECL.store(0, Ordering::Relaxed);
    SFFP_REJ_OFFSET.store(0, Ordering::Relaxed);
    SFFP_REJ_MUTATED.store(0, Ordering::Relaxed);
    SFFP_REJ_UNVERIFIED.store(0, Ordering::Relaxed);
    SFFP_REJ_DYNAMIC.store(0, Ordering::Relaxed);
    *STATIC_FFP_VS_TABLE.write() = [(0, 0); 32];
    *LAST_STATIC_FFP_TELEMETRY.write() = StaticFfpTelemetrySnapshot::default();
}

fn record_static_ffp_vs_hit(vs_hash: u64) {
    if vs_hash == 0 {
        return;
    }
    let mut tbl = STATIC_FFP_VS_TABLE.write();
    let mut free_idx = None;
    for (i, entry) in tbl.iter_mut().enumerate() {
        if entry.0 == vs_hash {
            entry.1 = entry.1.saturating_add(1);
            return;
        }
        if entry.0 == 0 && free_idx.is_none() {
            free_idx = Some(i);
        }
    }
    if let Some(idx) = free_idx {
        tbl[idx] = (vs_hash, 1);
    }
}

pub fn static_ffp_telemetry_snapshot() -> StaticFfpTelemetrySnapshot {
    let mut snap = *LAST_STATIC_FFP_TELEMETRY.read();
    snap.enabled = static_ffp_bypass_enabled();
    let live_b = SFFP_BYPASSED.load(Ordering::Relaxed);
    let live_k = SFFP_KEPT_VS.load(Ordering::Relaxed);
    if snap.bypassed == 0 && snap.kept_vs == 0 && (live_b != 0 || live_k != 0) {
        snap.bypassed = live_b;
        snap.kept_vs = live_k;
        snap.rej_non_indexed = SFFP_REJ_NON_INDEXED.load(Ordering::Relaxed);
        snap.rej_cooldown = SFFP_REJ_COOLDOWN.load(Ordering::Relaxed);
        snap.rej_special = SFFP_REJ_SPECIAL.load(Ordering::Relaxed);
        snap.rej_sky = SFFP_REJ_SKY.load(Ordering::Relaxed);
        snap.rej_excluded = SFFP_REJ_EXCLUDED.load(Ordering::Relaxed);
        snap.rej_no_world = SFFP_REJ_NO_WORLD.load(Ordering::Relaxed);
        snap.rej_blend = SFFP_REJ_BLEND.load(Ordering::Relaxed);
        snap.rej_skinned = SFFP_REJ_SKINNED.load(Ordering::Relaxed);
        snap.rej_decl = SFFP_REJ_DECL.load(Ordering::Relaxed);
        snap.rej_offset = SFFP_REJ_OFFSET.load(Ordering::Relaxed);
        snap.rej_mutated = SFFP_REJ_MUTATED.load(Ordering::Relaxed);
        snap.rej_unverified = SFFP_REJ_UNVERIFIED.load(Ordering::Relaxed);
        snap.rej_dynamic = SFFP_REJ_DYNAMIC.load(Ordering::Relaxed);
    }
    snap
}

fn flush_static_ffp_telemetry() {
    let enabled = static_ffp_bypass_enabled();
    let bypassed = SFFP_BYPASSED.swap(0, Ordering::Relaxed);
    let kept_vs = SFFP_KEPT_VS.swap(0, Ordering::Relaxed);
    let rej_non_indexed = SFFP_REJ_NON_INDEXED.swap(0, Ordering::Relaxed);
    let rej_cooldown = SFFP_REJ_COOLDOWN.swap(0, Ordering::Relaxed);
    let rej_special = SFFP_REJ_SPECIAL.swap(0, Ordering::Relaxed);
    let rej_sky = SFFP_REJ_SKY.swap(0, Ordering::Relaxed);
    let rej_excluded = SFFP_REJ_EXCLUDED.swap(0, Ordering::Relaxed);
    let rej_no_world = SFFP_REJ_NO_WORLD.swap(0, Ordering::Relaxed);
    let rej_blend = SFFP_REJ_BLEND.swap(0, Ordering::Relaxed);
    let rej_skinned = SFFP_REJ_SKINNED.swap(0, Ordering::Relaxed);
    let rej_decl = SFFP_REJ_DECL.swap(0, Ordering::Relaxed);
    let rej_offset = SFFP_REJ_OFFSET.swap(0, Ordering::Relaxed);
    let rej_mutated = SFFP_REJ_MUTATED.swap(0, Ordering::Relaxed);
    let rej_unverified = SFFP_REJ_UNVERIFIED.swap(0, Ordering::Relaxed);
    let rej_dynamic = SFFP_REJ_DYNAMIC.swap(0, Ordering::Relaxed);

    let mut vs_entries = {
        let mut tbl = STATIC_FFP_VS_TABLE.write();
        let copy = *tbl;
        *tbl = [(0, 0); 32];
        copy
    };
    vs_entries.sort_unstable_by(|a, b| b.1.cmp(&a.1));

    let mut top_vs = [(0u64, 0u64); 8];
    let mut top_vs_count = 0usize;
    for &(h, c) in &vs_entries {
        if h != 0 && c != 0 && top_vs_count < top_vs.len() {
            top_vs[top_vs_count] = (h, c);
            top_vs_count += 1;
        }
    }

    *LAST_STATIC_FFP_TELEMETRY.write() = StaticFfpTelemetrySnapshot {
        enabled,
        bypassed,
        kept_vs,
        rej_non_indexed,
        rej_cooldown,
        rej_special,
        rej_sky,
        rej_excluded,
        rej_no_world,
        rej_blend,
        rej_skinned,
        rej_decl,
        rej_offset,
        rej_mutated,
        rej_unverified,
        rej_dynamic,
        top_vs,
        top_vs_count,
    };

    if enabled || bypassed != 0 || kept_vs != 0 {
        let mut top_str = String::new();
        for (i, &(h, c)) in top_vs[..top_vs_count].iter().enumerate() {
            if i > 0 {
                top_str.push(' ');
            }
            use std::fmt::Write as _;
            let _ = write!(&mut top_str, "{:016X}({})", h, c);
        }
        if top_str.is_empty() {
            top_str.push_str("none");
        }
        log_msg!(
            "[V60-STATIC-FFP] enabled={} bypassed={} keptVs={} rej(nonIdx={} cool={} sky={} special={} excl={} noWorld={} blend={} skin={} decl={} offset={} mut={} unv={} dyn={}) topVS=[{}]\n",
            enabled as i32,
            bypassed,
            kept_vs,
            rej_non_indexed,
            rej_cooldown,
            rej_sky,
            rej_special,
            rej_excluded,
            rej_no_world,
            rej_blend,
            rej_skinned,
            rej_decl,
            rej_offset,
            rej_mutated,
            rej_unverified,
            rej_dynamic,
            top_str
        );
    }
}

pub fn solid_paint_texture_count() -> u32 {
    STATE
        .read()
        .as_ref()
        .map_or(0, |st| st.paint_texture_count as u32)
}

pub fn texture_bridge_ini_path() -> String {
    STATE
        .read()
        .as_ref()
        .map(|st| st.ini_path.clone())
        .unwrap_or_default()
}

pub fn reload_all_ini_settings() {
    with_state(|st| {
        load_settings(st);
    });
}

pub fn route_facade_glow_enabled() -> bool {
    STATE.read().as_ref().is_none_or(|st| st.route_facade_glow)
}

pub fn set_route_facade_glow_enabled(enabled: bool) {
    with_state(|st| st.route_facade_glow = enabled);
}

pub fn route_window_glow_enabled() -> bool {
    STATE.read().as_ref().is_none_or(|st| st.route_window_glow)
}

pub fn set_route_window_glow_enabled(enabled: bool) {
    with_state(|st| st.route_window_glow = enabled);
}

#[inline]
fn is_probed_ps(ps: u64) -> bool {
    matches!(
        ps,
        0xAD1D_07A9_D5D1_4821
            | 0x9ACD_D5C8_2A8C_03CE
            | 0x2663_2311_C1D3_EB18
            | 0x2075_EF9E_C6AB_975A
            | 0x1B6A_8783_2A52_6035
            | 0x5AA6_47C3_6853_F701
            | 0x693A_12B5_9715_A972
            | 0xEBCB_1F78_DAC2_AD90
            | 0xDC2F_77B9_2AA0_81C8
            | 0x5778_B3E9_51E5_F1E4
            | 0x8EFE_A3C6_DEF7_F748
            | 0x2F8F_7DD0_F37D_6005
            | 0xFC63_1B22_7FDD_F45E
    )
}

struct TextureBridgeState {
    shaders: HashMap<usize, ShaderInfo>,
    samples: HashMap<u64, u32>,
    detailed_samples: HashSet<u64>,
    particle_sample_windows: HashMap<u64, ParticleSampleWindow>,
    dumped_textures: Vec<*mut IDirect3DBaseTexture9>,
    dumped_shaders: Vec<usize>,
    base_dir: String,
    ini_path: String,
    capture_dir: String,
    capture_file: Option<BufWriter<File>>,
    submission_file: Option<BufWriter<File>>,
    capture_start_frame: u32,
    submission_count: u32,
    capture_replay_start: ParticleQueryReplayStats,
    isolate_particle_textures: bool,
    enabled: bool,
    auto_capture: bool,
    captured_once: bool,
    rasterize_depth: bool,
    fix_planar_lod: bool,
    fix_midground_alpha: bool,
    water_material: bool,
    water_key: *mut IDirect3DTexture9,
    water_key_attempted: bool,
    rasterize_light_passes: bool,
    rasterize_soft_effects: bool,
    approximate_vehicle_paint: bool,
    fix_solid_vehicles: bool,
    route_soft_sprites: bool,
    fix_backdrop_color: bool,
    fix_additive_opacity: bool,
    route_window_glow: bool,
    fix_vehicle_glass: bool,
    route_facade_glow: bool,
    capture_fire_vertex_color: bool,
    capture_sprite_vertex_color: bool,
    sprite_captures: [u32; 5],
    fire_captures: u32,
    bus_trace_frame: u32,
    bus_trace_count: u32,
    paint_textures: [PaintTexture; 256],
    paint_texture_count: usize,
    backdrop_textures: [BackdropTexture; 8],
    backdrop_texture_count: usize,
    route_direct_sprites: bool,
    rasterize_volume_smoke: bool,
    capture_volume_smoke: bool,
    capture_baked_bus: bool,
    capture_premultiplied_atlas: bool,
    split_particle_blend: bool,
    residual_draws: u32,
    bus_ffp_attempted: u32,
    bus_ffp_applied: u32,
    frame_solid_vehicles: u64,
    frame_soft_sprites: u64,
    frame_backdrop: u64,
    frame_avoided_state_calls: u64,
    native_shadow_draws: u32,
    depth_color_draws: u32,
    depth_camera_skips: u32,
    masked_depth_forwards: u32,
    profile_depth_frames: u32,
    profile_depth_draws: u32,
    depth_batch_opens: u32,
    depth_batch_reuses: u32,
    depth_color_primitives: u64,
    frame_light_passes: u64,
    frame_soft_effects: u64,
    frame_vehicle_paint: u64,
    frame_water: u64,
    frame_damaged_base: u64,
    frame_midground: u64,
    frame_opaque_midground: u64,
    frame_fading_midground: u64,
    frame_raster_depth: u64,
    frame_planar: u64,
    frame_uv: u64,
    hotkeys: [HotkeyEdge; 4],
    light_dump_hotkey: HotkeyEdge,
    capture_key: u32,
    request_poll_tick: DWORD,
    request_arm_tick: DWORD,
    world_frames: u32,
    capture_frames: u32,
    frame: u32,
    max_dumps: u32,
    dumps_this_frame: u32,
    dump_attempts: u32,
    samples_this_frame: u32,
    max_managed_dumps: u32,
    generated_dumps: u32,
    sample_limit: u32,
    total_samples: u32,
    frame_world: u64,
    frame_overrides: u64,
    frame_unmapped: u64,
    route_probes: [RouteProbe; 13],
}

unsafe impl Send for TextureBridgeState {}

impl TextureBridgeState {
    fn new() -> Self {
        Self {
            shaders: HashMap::new(),
            samples: HashMap::new(),
            detailed_samples: HashSet::new(),
            particle_sample_windows: HashMap::new(),
            dumped_textures: Vec::new(),
            dumped_shaders: Vec::new(),
            base_dir: String::new(),
            ini_path: String::new(),
            capture_dir: String::new(),
            capture_file: None,
            submission_file: None,
            capture_start_frame: 0,
            submission_count: 0,
            capture_replay_start: ParticleQueryReplayStats::default(),
            isolate_particle_textures: true,
            enabled: true,
            auto_capture: false,
            captured_once: false,
            rasterize_depth: true,
            fix_planar_lod: true,
            fix_midground_alpha: true,
            water_material: false,
            water_key: std::ptr::null_mut(),
            water_key_attempted: false,
            rasterize_light_passes: true,
            rasterize_soft_effects: true,
            approximate_vehicle_paint: true,
            fix_solid_vehicles: true,
            route_soft_sprites: true,
            fix_backdrop_color: false,
            fix_additive_opacity: true,
            route_window_glow: true,
            fix_vehicle_glass: true,
            route_facade_glow: true,
            capture_fire_vertex_color: true,
            capture_sprite_vertex_color: true,
            sprite_captures: [0; 5],
            fire_captures: 0,
            bus_trace_frame: u32::MAX,
            bus_trace_count: 0,
            paint_textures: [PaintTexture::empty(); 256],
            paint_texture_count: 0,
            backdrop_textures: [BackdropTexture::empty(); 8],
            backdrop_texture_count: 0,
            route_direct_sprites: true,
            rasterize_volume_smoke: true,
            capture_volume_smoke: true,
            capture_baked_bus: true,
            capture_premultiplied_atlas: true,
            split_particle_blend: true,
            residual_draws: 0,
            bus_ffp_attempted: 0,
            bus_ffp_applied: 0,
            frame_solid_vehicles: 0,
            frame_soft_sprites: 0,
            frame_backdrop: 0,
            frame_avoided_state_calls: 0,
            native_shadow_draws: 0,
            depth_color_draws: 0,
            depth_camera_skips: 0,
            masked_depth_forwards: 0,
            profile_depth_frames: 0,
            profile_depth_draws: 0,
            depth_batch_opens: 0,
            depth_batch_reuses: 0,
            depth_color_primitives: 0,
            frame_light_passes: 0,
            frame_soft_effects: 0,
            frame_vehicle_paint: 0,
            frame_water: 0,
            frame_damaged_base: 0,
            frame_midground: 0,
            frame_opaque_midground: 0,
            frame_fading_midground: 0,
            frame_raster_depth: 0,
            frame_planar: 0,
            frame_uv: 0,
            hotkeys: [HotkeyEdge::default(); 4],
            light_dump_hotkey: HotkeyEdge::default(),
            capture_key: 0,
            request_poll_tick: 0,
            request_arm_tick: 0,
            world_frames: 0,
            capture_frames: 0,
            frame: 0,
            max_dumps: 0,
            dumps_this_frame: 0,
            dump_attempts: 0,
            samples_this_frame: 0,
            max_managed_dumps: 48,
            generated_dumps: 0,
            sample_limit: 4,
            total_samples: 0,
            frame_world: 0,
            frame_overrides: 0,
            frame_unmapped: 0,
            route_probes: [
                RouteProbe::new(0xAD1D_07A9_D5D1_4821),
                RouteProbe::new(0x9ACD_D5C8_2A8C_03CE),
                RouteProbe::new(0x2663_2311_C1D3_EB18),
                RouteProbe::new(0x2075_EF9E_C6AB_975A),
                RouteProbe::new(0x1B6A_8783_2A52_6035),
                RouteProbe::new(0x5AA6_47C3_6853_F701),
                RouteProbe::new(0x693A_12B5_9715_A972),
                RouteProbe::new(0xEBCB_1F78_DAC2_AD90),
                RouteProbe::new(0xDC2F_77B9_2AA0_81C8),
                RouteProbe::new(0x5778_B3E9_51E5_F1E4),
                RouteProbe::new(0x8EFE_A3C6_DEF7_F748),
                RouteProbe::new(0x2F8F_7DD0_F37D_6005),
                RouteProbe::new(0xFC63_1B22_7FDD_F45E),
            ],
        }
    }

    fn probe_material(&mut self, ps: u64, world: bool) -> Option<usize> {
        for (i, probe) in self.route_probes.iter_mut().enumerate() {
            if probe.ps == ps {
                probe.seen += 1;
                probe.world += world as u64;
                return Some(i);
            }
        }
        None
    }
}

static STATE: SrwLock<Option<TextureBridgeState>> = SrwLock::new(None);

fn with_state<R>(f: impl FnOnce(&mut TextureBridgeState) -> R) -> R {
    let mut guard = STATE.write();
    let st = guard.get_or_insert_with(TextureBridgeState::new);
    f(st)
}

fn hash_bytes(data: &[u8]) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn hex64(value: u64) -> String {
    format!("{:016X}", value)
}

fn read_ini_int(ini: &str, section: &str, key: &str, default: i32) -> i32 {
    let Ok(c_ini) = CString::new(ini) else {
        return default;
    };
    let Ok(c_sec) = CString::new(section) else {
        return default;
    };
    let Ok(c_key) = CString::new(key) else {
        return default;
    };
    unsafe {
        GetPrivateProfileIntA(
            c_sec.as_ptr() as *const u8,
            c_key.as_ptr() as *const u8,
            default,
            c_ini.as_ptr() as *const u8,
        ) as i32
    }
}

fn read_ini_str(ini: &str, section: &str, key: &str) -> Option<String> {
    let c_ini = CString::new(ini).ok()?;
    let c_sec = CString::new(section).ok()?;
    let c_key = CString::new(key).ok()?;
    let mut buf = [0u8; 64];
    let len = unsafe {
        GetPrivateProfileStringA(
            c_sec.as_ptr() as *const u8,
            c_key.as_ptr() as *const u8,
            b"\0".as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            c_ini.as_ptr() as *const u8,
        )
    } as usize;
    if len == 0 {
        return None;
    }
    let s = std::str::from_utf8(&buf[..len.min(buf.len())]).ok()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_owned())
    }
}

fn read_ini_int_sections(ini: &str, sections: &[&str], key: &str, default: i32) -> i32 {
    for &sec in sections {
        if let Some(val) = read_ini_str(ini, sec, key) {
            if let Ok(parsed) = val.parse::<i32>() {
                return parsed;
            }
        }
    }
    default
}

fn read_ini_f32_sections(ini: &str, sections: &[&str], key: &str, default: f32) -> f32 {
    for &sec in sections {
        if let Some(val) = read_ini_str(ini, sec, key) {
            if let Ok(parsed) = val.parse::<f32>() {
                if parsed.is_finite() {
                    return parsed;
                }
            }
        }
    }
    default
}

unsafe fn find_shader_fast(shader: *mut IUnknown, pixel: bool) -> Option<ShaderSnap> {
    if shader.is_null() {
        return None;
    }
    let key = shader as usize;
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(info) = st.shaders.get(&key) {
                return Some(info.snap(key));
            }
        }
    }
    with_state(|st| find_shader(st, shader, pixel))
}

fn open_shared_write(path: &str) -> Option<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(path)
        .ok()
}

unsafe fn analyze_shader(info: &mut ShaderInfo) {
    info.metadata = read_shader_metadata(&info.bytes, info.pixel);
    let mut disassembly: ComRef<ID3DXBuffer> = ComRef::null();
    if info.bytes.is_empty()
        || failed(D3DXDisassembleShader(
            info.bytes.as_ptr(),
            0,
            std::ptr::null(),
            disassembly.out_ptr(),
        ))
        || disassembly.is_null()
    {
        return;
    }
    let ptr = d3dx_buffer_ptr(disassembly.as_ptr()) as *const i8;
    if !ptr.is_null() {
        info.assembly = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    }
    if !info.pixel || d3dshader_version_major(info.bytes[0]) < 2 {
        return;
    }
    read_sampler_instructions(&info.assembly, &mut info.metadata);
    info.samplers = info.metadata.samplers;
    info.usage_known = info.metadata.usage_known;
}

unsafe fn find_shader(st: &mut TextureBridgeState, shader: *mut IUnknown, pixel: bool) -> Option<ShaderSnap> {
    if shader.is_null() {
        return None;
    }
    let key = shader as usize;
    if let Some(info) = st.shaders.get(&key) {
        return Some(info.snap(key));
    }
    if st.shaders.len() >= 2048 {
        return None; // bounded ownership
    }
    let mut size: UINT = 0;
    let hr = if pixel {
        ps_get_function(shader as *mut IDirect3DPixelShader9, std::ptr::null_mut(), &mut size)
    } else {
        vs_get_function(shader as *mut IDirect3DVertexShader9, std::ptr::null_mut(), &mut size)
    };
    if failed(hr) || size < 4 || size > 1024 * 1024 || size % 4 != 0 {
        return None;
    }
    let mut bytes = vec![0u32; (size / 4) as usize];
    let hr2 = if pixel {
        ps_get_function(
            shader as *mut IDirect3DPixelShader9,
            bytes.as_mut_ptr().cast(),
            &mut size,
        )
    } else {
        vs_get_function(
            shader as *mut IDirect3DVertexShader9,
            bytes.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if failed(hr2) {
        return None;
    }
    let raw_bytes = std::slice::from_raw_parts(bytes.as_ptr() as *const u8, size as usize);
    let hash = hash_bytes(raw_bytes);
    let mut info = ShaderInfo {
        owner: shader,
        hash,
        samplers: 0,
        usage_known: false,
        pixel,
        rule_stage: -1,
        rule_uv: -1,
        bytes,
        assembly: String::new(),
        metadata: ShaderMetadata::default(),
        planar_vs: std::ptr::null_mut(),
        planar_ps: std::ptr::null_mut(),
        planar_attempted: false,
        relocated_ps: std::ptr::null_mut(),
        relocate_attempted: false,
        fire_vs: std::ptr::null_mut(),
        fire_attempted: false,
        residual_vs: std::ptr::null_mut(),
        residual_attempted: false,
    };
    analyze_shader(&mut info);
    if pixel {
        let section = format!("PS_{}", hex64(info.hash));
        info.rule_stage = read_ini_int(&st.ini_path, &section, "AlbedoSampler", -1);
        info.rule_uv = read_ini_int(&st.ini_path, &section, "TexcoordIndex", -1);
    }
    com_add_ref(shader);
    if pixel {
        log_msg!(
            "[V24-MATERIAL] ps={} name={} albedo=s{} used={:04X} known={} verifiedAlbedo=s{}\n",
            hex64(info.hash),
            info.metadata.albedo_name,
            info.metadata.albedo_sampler,
            info.samplers,
            info.usage_known as i32,
            verified_albedo_sampler(info.hash)
        );
    }
    let snap = info.snap(key);
    st.shaders.insert(key, info);
    Some(snap)
}

unsafe fn prepare_relocated_shader(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    ps_key: usize,
) -> *mut IDirect3DPixelShader9 {
    let Some(ps) = st.shaders.get_mut(&ps_key) else {
        return std::ptr::null_mut();
    };
    if !ps.usage_known || (ps.samplers & 0x8000) != 0 {
        return std::ptr::null_mut();
    }
    if !ps.relocate_attempted {
        let mut patched = Vec::new();
        if relocate_pixel_sampler0(&ps.bytes, &mut patched) {
            dev_create_pixel_shader(dev, patched.as_ptr(), &mut ps.relocated_ps);
        }
        ps.relocate_attempted = true;
        log_msg!(
            "[V24] sampler0-to15 ps={:016X} created={}\n",
            ps.hash,
            (!ps.relocated_ps.is_null()) as i32
        );
    }
    ps.relocated_ps
}

unsafe fn prepare_fire_vertex(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    vs_key: usize,
) -> *mut IDirect3DVertexShader9 {
    let Some(vs) = st.shaders.get_mut(&vs_key) else {
        return std::ptr::null_mut();
    };
    if !vs.fire_attempted {
        let mut bytes = Vec::new();
        if swap_planar_texcoord_semantics(&vs.bytes, false, &mut bytes) {
            dev_create_vertex_shader(dev, bytes.as_ptr(), &mut vs.fire_vs);
        }
        vs.fire_attempted = true;
        log_msg!(
            "[V24-FIRE] vertex color/UV shader created={}\n",
            (!vs.fire_vs.is_null()) as i32
        );
    }
    vs.fire_vs
}

unsafe fn prepare_planar_pair(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    ps_key: usize,
    vs_key: usize,
) -> (*mut IDirect3DVertexShader9, *mut IDirect3DPixelShader9) {
    let (ps_hash, vs_hash) = match (st.shaders.get(&ps_key), st.shaders.get(&vs_key)) {
        (Some(p), Some(v)) => (p.hash, v.hash),
        _ => return (std::ptr::null_mut(), std::ptr::null_mut()),
    };
    if !is_planar_lod_pair(ps_hash, vs_hash) {
        return (std::ptr::null_mut(), std::ptr::null_mut());
    }
    let planar_vs = {
        let vs = st.shaders.get_mut(&vs_key).unwrap();
        if !vs.planar_attempted {
            let mut bytes = Vec::new();
            if swap_planar_texcoord_semantics(&vs.bytes, false, &mut bytes) {
                dev_create_vertex_shader(dev, bytes.as_ptr(), &mut vs.planar_vs);
            }
            vs.planar_attempted = true;
            log_msg!(
                "[V24-PLANAR] vs={:016X} linkage patch created={}\n",
                vs.hash,
                (!vs.planar_vs.is_null()) as i32
            );
        }
        vs.planar_vs
    };
    let planar_ps = {
        let ps = st.shaders.get_mut(&ps_key).unwrap();
        if !ps.planar_attempted {
            let mut bytes = Vec::new();
            if swap_planar_texcoord_semantics(&ps.bytes, true, &mut bytes) {
                dev_create_pixel_shader(dev, bytes.as_ptr(), &mut ps.planar_ps);
            }
            ps.planar_attempted = true;
            log_msg!(
                "[V24-PLANAR] ps={:016X} linkage patch created={}\n",
                ps.hash,
                (!ps.planar_ps.is_null()) as i32
            );
        }
        ps.planar_ps
    };
    if !planar_vs.is_null() && !planar_ps.is_null() {
        (planar_vs, planar_ps)
    } else {
        (std::ptr::null_mut(), std::ptr::null_mut())
    }
}

unsafe fn prepare_residual_vs(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    vs_key: usize,
) -> *mut IDirect3DVertexShader9 {
    let Some(vs) = st.shaders.get_mut(&vs_key) else {
        return std::ptr::null_mut();
    };
    if !vs.residual_attempted {
        vs.residual_attempted = true;
        let mut bytes = Vec::new();
        if build_particle_residual_shader(&vs.bytes, &mut bytes) {
            dev_create_vertex_shader(dev, bytes.as_ptr(), &mut vs.residual_vs);
        }
        log_msg!(
            "[V30-BLEND] residual shader created={}\n",
            (!vs.residual_vs.is_null()) as i32
        );
    }
    vs.residual_vs
}

unsafe fn prepare_solid_color_texture(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    color: DWORD,
) -> *mut IDirect3DTexture9 {
    for i in 0..st.paint_texture_count {
        if st.paint_textures[i].color == color {
            return st.paint_textures[i].texture;
        }
    }
    // These are plugin-owned immutable 1x1 material textures. No game texture
    // pointer cache/readback, no eviction/hash churn, bounded to 256 colors.
    if st.paint_texture_count == st.paint_textures.len() {
        return std::ptr::null_mut();
    }
    let mut texture: ComRef<IDirect3DTexture9> = ComRef::null();
    if failed(dev_create_texture(
        dev,
        1,
        1,
        1,
        0,
        D3DFMT_A8R8G8B8,
        D3DPOOL_MANAGED,
        texture.out_ptr(),
        std::ptr::null_mut(),
    )) || texture.is_null()
    {
        return std::ptr::null_mut();
    }
    let mut lock = D3DLOCKED_RECT::default();
    if failed(tex_lock_rect(texture.as_ptr(), 0, &mut lock, std::ptr::null(), 0))
        || lock.p_bits.is_null()
    {
        return std::ptr::null_mut();
    }
    *(lock.p_bits as *mut DWORD) = color;
    if failed(tex_unlock_rect(texture.as_ptr(), 0)) {
        return std::ptr::null_mut();
    }
    let raw = texture.as_ptr();
    com_add_ref(raw);
    let idx = st.paint_texture_count;
    st.paint_texture_count += 1;
    st.paint_textures[idx] = PaintTexture {
        color,
        texture: raw,
    };
    raw
}

unsafe fn prepare_solid_texture(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    reg: i32,
) -> *mut IDirect3DTexture9 {
    let mut rgba = [0.0f32; 4];
    let mut color: DWORD = 0;
    if failed(dev_get_pixel_shader_constant_f(
        dev,
        reg as u32,
        rgba.as_mut_ptr(),
        1,
    )) || !pack_vehicle_paint(&rgba, &mut color)
    {
        return std::ptr::null_mut();
    }
    prepare_solid_color_texture(st, dev, color)
}

unsafe fn prepare_backdrop_texture(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    src: *mut IDirect3DBaseTexture9,
) -> *mut IDirect3DTexture9 {
    if src.is_null() {
        return std::ptr::null_mut();
    }
    for i in 0..st.backdrop_texture_count {
        if st.backdrop_textures[i].source == src {
            return st.backdrop_textures[i].result;
        }
    }
    if st.backdrop_texture_count == st.backdrop_textures.len()
        || res_get_type(src) != D3DRTYPE_TEXTURE
    {
        return std::ptr::null_mut();
    }
    let src_tex = src as *mut IDirect3DTexture9;
    let mut d = D3DSURFACE_DESC::default();
    if failed(tex_get_level_desc(src_tex, 0, &mut d))
        || d.pool != D3DPOOL_MANAGED
        || d.usage != 0
        || d.width == 0
        || d.height == 0
        || d.width > 1024
        || d.height > 1024
    {
        return std::ptr::null_mut();
    }
    let bc: u32 = match d.format {
        D3DFMT_DXT1 => 1,
        D3DFMT_DXT3 => 2,
        D3DFMT_DXT5 => 3,
        D3DFMT_A8R8G8B8 | D3DFMT_X8R8G8B8 => 4,
        _ => return std::ptr::null_mut(),
    };
    let mut src_lock = D3DLOCKED_RECT::default();
    if failed(tex_lock_rect(
        src_tex,
        0,
        &mut src_lock,
        std::ptr::null(),
        D3DLOCK_READONLY,
    )) || src_lock.p_bits.is_null()
    {
        return std::ptr::null_mut();
    }
    let w = d.width;
    let h = d.height;
    let mut decoded = vec![0u32; (w as usize) * (h as usize)];
    let decode_ok = if bc <= 3 {
        let block_bytes = if bc == 1 { 8usize } else { 16usize };
        let row_bytes = (((w + 3) / 4) as usize) * block_bytes;
        let block_rows = ((h + 3) / 4) as usize;
        if (src_lock.pitch as usize) >= row_bytes && block_rows > 0 {
            let pitch = src_lock.pitch as usize;
            let total = (block_rows - 1) * pitch + row_bytes;
            let data = std::slice::from_raw_parts(src_lock.p_bits as *const u8, total);
            decode_bc_image(data, pitch, bc, w, h, &mut decoded);
            true
        } else {
            false
        }
    } else {
        let row_bytes = (w as usize) * 4;
        if (src_lock.pitch as usize) >= row_bytes {
            let pitch = src_lock.pitch as usize;
            let base = src_lock.p_bits as *const u8;
            let opaque_or = if d.format == D3DFMT_X8R8G8B8 {
                0xFF00_0000u32
            } else {
                0
            };
            for y in 0..(h as usize) {
                let row = std::slice::from_raw_parts(base.add(y * pitch) as *const u32, w as usize);
                for x in 0..(w as usize) {
                    decoded[y * (w as usize) + x] = row[x] | opaque_or;
                }
            }
            true
        } else {
            false
        }
    };
    let unlocked = succeeded(tex_unlock_rect(src_tex, 0));
    if !decode_ok || !unlocked {
        return std::ptr::null_mut();
    }

    let mut mip = Vec::with_capacity(decoded.len());
    bake_backdrop_albedo(&decoded, &mut mip);
    let mip_bytes = std::slice::from_raw_parts(mip.as_ptr() as *const u8, mip.len() * 4);
    let baked_hash = long_texture_hash(mip_bytes);

    let mut out_tex: ComRef<IDirect3DTexture9> = ComRef::null();
    if failed(dev_create_texture(
        dev,
        w,
        h,
        0,
        0,
        D3DFMT_A8R8G8B8,
        D3DPOOL_MANAGED,
        out_tex.out_ptr(),
        std::ptr::null_mut(),
    )) || out_tex.is_null()
    {
        return std::ptr::null_mut();
    }

    let raw = out_tex.as_ptr();
    let levels = tex_get_level_count(raw);
    let mut mw = w;
    let mut mh = h;
    for level in 0..levels {
        let mut lock = D3DLOCKED_RECT::default();
        if failed(tex_lock_rect(raw, level, &mut lock, std::ptr::null(), 0))
            || lock.p_bits.is_null()
        {
            return std::ptr::null_mut();
        }
        let dst_base = lock.p_bits as *mut u8;
        let pitch = lock.pitch as usize;
        for y in 0..mh {
            std::ptr::copy_nonoverlapping(
                mip.as_ptr().add((y as usize) * (mw as usize)) as *const u8,
                dst_base.add((y as usize) * pitch),
                (mw as usize) * 4,
            );
        }
        if failed(tex_unlock_rect(raw, level)) {
            return std::ptr::null_mut();
        }
        if mw == 1 && mh == 1 {
            break;
        }
        let nw = (mw / 2).max(1);
        let nh = (mh / 2).max(1);
        let mut next = vec![0u32; (nw as usize) * (nh as usize)];
        for y in 0..nh {
            for x in 0..nw {
                let mut pixel = 0u32;
                for shift in [0u32, 8, 16, 24] {
                    let mut sum = 0u32;
                    for dy in 0..2u32 {
                        for dx in 0..2u32 {
                            let sy = (2 * y + dy).min(mh - 1);
                            let sx = (2 * x + dx).min(mw - 1);
                            sum += (mip[(sy * mw + sx) as usize] >> shift) & 255;
                        }
                    }
                    pixel |= ((sum + 2) / 4) << shift;
                }
                next[(y * nw + x) as usize] = pixel;
            }
        }
        mip = next;
        mw = nw;
        mh = nh;
    }

    com_add_ref(src);
    com_add_ref(raw);
    let idx = st.backdrop_texture_count;
    st.backdrop_texture_count += 1;
    st.backdrop_textures[idx] = BackdropTexture {
        source: src,
        result: raw,
    };
    log_msg!(
        "[V60-BACKDROP] baked horizon texture {}x{} hash={:016X}\n",
        w,
        h,
        baked_hash
    );
    raw
}

unsafe fn color_texture(tex: *mut IDirect3DBaseTexture9) -> bool {
    if tex.is_null() || res_get_type(tex) != D3DRTYPE_TEXTURE {
        return false;
    }
    let mut d = D3DSURFACE_DESC::default();
    if failed(tex_get_level_desc(tex as *mut IDirect3DTexture9, 0, &mut d)) {
        return false;
    }
    if (d.usage & (D3DUSAGE_RENDERTARGET | D3DUSAGE_DEPTHSTENCIL)) != 0 {
        return false;
    }
    matches!(
        d.format,
        D3DFMT_DXT1
            | D3DFMT_DXT2
            | D3DFMT_DXT3
            | D3DFMT_DXT4
            | D3DFMT_DXT5
            | D3DFMT_A8R8G8B8
            | D3DFMT_X8R8G8B8
            | D3DFMT_A8B8G8R8
            | D3DFMT_X8B8G8R8
            | D3DFMT_R5G6B5
            | D3DFMT_A1R5G5B5
            | D3DFMT_A4R4G4B4
    )
}

fn close_capture(st: &mut TextureBridgeState) {
    if let Some(mut f) = st.submission_file.take() {
        let _ = f.flush();
    }
    unsafe { end_particle_probe() };
    if let Some(mut f) = st.capture_file.take() {
        let replay = get_particle_query_replay_stats();
        let _ = writeln!(
            f,
            "QUERY_REPLAY queued={} replayed={} invalidated={} discarded={} failed={} unrelatedWrites={} discardWrites={}",
            replay.queued - st.capture_replay_start.queued,
            replay.replayed - st.capture_replay_start.replayed,
            replay.invalidated - st.capture_replay_start.invalidated,
            replay.discarded - st.capture_replay_start.discarded,
            replay.failed - st.capture_replay_start.failed,
            replay.unrelated_writes - st.capture_replay_start.unrelated_writes,
            replay.discard_writes - st.capture_replay_start.discard_writes
        );
        let _ = writeln!(
            f,
            "END samples={} textureAttempts={}",
            st.total_samples, st.dump_attempts
        );
        let _ = f.flush();
        log_msg!("[V24] Capture saved: {}\n", st.capture_dir);
    }
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    unsafe {
        for p in st.dumped_textures.drain(..) {
            com_release(p);
        }
    }
    st.dumped_shaders.clear();
    st.samples.clear();
    st.detailed_samples.clear();
    st.particle_sample_windows.clear();
    st.capture_frames = 0;
}

fn load_settings(st: &mut TextureBridgeState) {
    let ini = st.ini_path.clone();
    configure_render_performance(
        read_ini_int(&ini, "Performance", "Enabled", 1) != 0,
        read_ini_int(&ini, "Performance", "Profile", 1) != 0,
    );
    configure_sun_bridge(&ini);
    configure_remix_api_from_ini_path(&ini);
    crate::street_lamps::configure_street_lamps_from_ini_path(&ini);
    let smart_secs = ["Smart360", "Visibility", "Compatibility"];
    let smart_cfg = Smart360Config {
        enabled: read_ini_int_sections(&ini, &smart_secs, "Smart360Enabled", 1) != 0,
        native_shadow_optimization: read_ini_int_sections(
            &ini,
            &smart_secs,
            "NativeShadowOptimization",
            1,
        ) != 0,
        depth_pass_optimization: read_ini_int_sections(
            &ini,
            &smart_secs,
            "DepthPassOptimization",
            1,
        ) != 0,
        offscreen_depth_skip: read_ini_int_sections(
            &ini,
            &smart_secs,
            "Smart360OffscreenDepthSkip",
            1,
        ) != 0,
        depth_min_primitives: read_ini_int_sections(
            &ini,
            &smart_secs,
            "Smart360DepthMinPrimitives",
            0,
        )
        .max(0) as u32,
        cull_rear_particles: read_ini_int_sections(
            &ini,
            &smart_secs,
            "Smart360CullRearParticles",
            1,
        ) != 0,
        near_distance: read_ini_f32_sections(&ini, &smart_secs, "Smart360NearDistance", 40.0),
        medium_distance: read_ini_f32_sections(&ini, &smart_secs, "Smart360MediumDistance", 150.0),
        far_distance: read_ini_f32_sections(&ini, &smart_secs, "Smart360FarDistance", 350.0),
        close_min_radius: read_ini_f32_sections(&ini, &smart_secs, "Smart360CloseMinRadius", 0.45),
        near_min_radius: read_ini_f32_sections(&ini, &smart_secs, "Smart360NearMinRadius", 2.0),
        medium_min_radius: read_ini_f32_sections(
            &ini,
            &smart_secs,
            "Smart360MediumMinRadius",
            7.5,
        ),
        far_min_radius: read_ini_f32_sections(&ini, &smart_secs, "Smart360FarMinRadius", 20.0),
        hysteresis: read_ini_f32_sections(&ini, &smart_secs, "Smart360Hysteresis", 0.15),
        sun_aware: read_ini_int_sections(&ini, &smart_secs, "Smart360SunAware", 1) != 0,
        preserve_reflections: read_ini_int_sections(
            &ini,
            &smart_secs,
            "Smart360PreserveReflections",
            1,
        ) != 0,
        preserve_lights: read_ini_int_sections(&ini, &smart_secs, "Smart360PreserveLights", 1) != 0,
        preserve_emissives: read_ini_int_sections(
            &ini,
            &smart_secs,
            "Smart360PreserveEmissives",
            1,
        ) != 0,
        architecture_lod: read_ini_int_sections(&ini, &smart_secs, "Smart360ArchitectureLOD", 1)
            != 0,
        emissive_lod: read_ini_int_sections(&ini, &smart_secs, "Smart360EmissiveLOD", 1) != 0,
        diagnostics: read_ini_int_sections(&ini, &smart_secs, "Smart360Diagnostics", 1) != 0,
    };
    configure_smart360(smart_cfg);
    configure_engine_visibility(
        read_ini_int(&ini, "Visibility", "Mode", 0),
        read_ini_int(&ini, "Visibility", "MarginUnits", 8) as u32,
        read_ini_int(&ini, "Visibility", "MaxAddedPerTask", 16) as u32,
        read_ini_int(&ini, "Visibility", "NearbyRadius", 32) as u32,
    );
    st.route_direct_sprites = read_ini_int(&ini, "Compatibility", "RouteDirectParticleSprites", 1) != 0;
    st.rasterize_volume_smoke = read_ini_int(&ini, "Compatibility", "RasterizeVolumeSmoke", 1) != 0;
    st.capture_volume_smoke = read_ini_int(&ini, "Compatibility", "CaptureVolumeSmoke", 1) != 0;
    st.capture_baked_bus = read_ini_int(&ini, "Compatibility", "CaptureBakedBusMaterial", 1) != 0;
    st.capture_premultiplied_atlas =
        read_ini_int(&ini, "Compatibility", "CapturePremultipliedAtlas", 1) != 0;
    st.split_particle_blend = read_ini_int(&ini, "Compatibility", "SplitParticleBlend", 1) != 0;
    st.enabled = read_ini_int(&ini, "Textures", "Enabled", 1) != 0;
    st.auto_capture = read_ini_int(&ini, "Diagnostics", "AutoCapture", 0) != 0;
    st.rasterize_depth = read_ini_int(&ini, "Compatibility", "RasterizeDepthPrepasses", 1) != 0;
    st.fix_planar_lod = read_ini_int(&ini, "Compatibility", "FixPlanarLodUV", 1) != 0;
    st.fix_midground_alpha = read_ini_int(&ini, "Compatibility", "FixOpaqueMidgroundAlpha", 1) != 0;
    st.rasterize_light_passes =
        read_ini_int(&ini, "Compatibility", "RasterizeAdditiveLightPasses", 1) != 0;
    st.rasterize_soft_effects = read_ini_int(&ini, "Compatibility", "RasterizeSoftEffects", 1) != 0;
    st.approximate_vehicle_paint =
        read_ini_int(&ini, "Compatibility", "ApproximateVehiclePaint", 1) != 0;
    st.fix_solid_vehicles = read_ini_int(&ini, "Compatibility", "FixSolidVehicleMaterials", 1) != 0;
    st.fix_additive_opacity =
        read_ini_int(&ini, "Compatibility", "FixAdditiveSpriteOpacity", 1) != 0;
    st.fix_vehicle_glass = read_ini_int(&ini, "Compatibility", "FixVehicleGlass", 1) != 0;
    st.capture_fire_vertex_color =
        read_ini_int(&ini, "Compatibility", "CaptureFireVertexColor", 1) != 0;
    st.isolate_particle_textures =
        read_ini_int(&ini, "Compatibility", "IsolateParticleTextures", 1) != 0;
    let replay_ini = read_ini_int(&ini, "Compatibility", "ReplayQueriedParticles", 1) != 0;
    REPLAY_QUERIED_INI_FLAG.store(replay_ini, Ordering::Relaxed);
    let particles_text = std::fs::read_to_string(&ini).unwrap_or_default();
    let particles_cfg = parse_particles_ini(&particles_text);
    *PARTICLES_CONFIG.write() = particles_cfg;
    unsafe {
        set_particle_query_replay_enabled(replay_ini && !particles_cfg.disable_particle_query_replay);
    }
    crate::bridge::submission_diagnostics::set_query_throttle_enabled(
        read_ini_int(&ini, "Performance", "ThrottleQueryGetData", 1) != 0,
    );
    log_msg!(
        "[V59-PARTICLES] Config: disableSmoke={} disableFire={} disableDustSprites={} disableQueryReplay={} maxDist={:.0} maxDraws={}\n",
        particles_cfg.disable_smoke as i32,
        particles_cfg.disable_fire as i32,
        particles_cfg.disable_dust_and_sprites as i32,
        particles_cfg.disable_particle_query_replay as i32,
        particles_cfg.particle_max_distance,
        particles_cfg.particle_max_draws_per_frame
    );
    st.capture_sprite_vertex_color =
        read_ini_int(&ini, "Compatibility", "CaptureSpriteVertexColor", 1) != 0;
    st.route_window_glow = read_ini_int(&ini, "Compatibility", "RouteWindowGlow", 1) != 0;
    st.route_facade_glow = read_ini_int(&ini, "Compatibility", "RouteFacadeGlow", 1) != 0;
    st.route_soft_sprites = read_ini_int(&ini, "Compatibility", "RouteSoftParticleSprites", 1) != 0;
    st.fix_backdrop_color = read_ini_int(&ini, "Compatibility", "FixBackdropColor", 0) != 0;
    set_vertex_range_guard_enabled(
        read_ini_int(&ini, "Compatibility", "FixVertexBufferRange", 1) != 0,
    );
    log_msg!(
        "[V24] solidVehicles={} softSprites={} backdropColor={}\n",
        st.fix_solid_vehicles as i32,
        st.route_soft_sprites as i32,
        st.fix_backdrop_color as i32
    );
    log_msg!(
        "[V24] AdditiveLightRaster={} softEffectRaster={} approximateVehiclePaint={}\n",
        st.rasterize_light_passes as i32,
        st.rasterize_soft_effects as i32,
        st.approximate_vehicle_paint as i32
    );

    let water_requested = read_ini_int(&ini, "Compatibility", "FixWaterMaterial", 1) != 0;
    let water_mod = format!("{}rtx-remix\\mods\\prototype_rtx_water\\mod.usda", st.base_dir);
    let water_attrs = CString::new(water_mod.as_str())
        .map(|c| unsafe { GetFileAttributesA(c.as_ptr() as *const u8) })
        .unwrap_or(INVALID_FILE_ATTRIBUTES);
    st.water_material = water_requested
        && water_attrs != INVALID_FILE_ATTRIBUTES
        && (water_attrs & FILE_ATTRIBUTE_DIRECTORY) == 0;
    log_msg!(
        "[V24] Water material requested={} packagePresent={} enabled={}\n",
        water_requested as i32,
        (water_attrs != INVALID_FILE_ATTRIBUTES) as i32,
        st.water_material as i32
    );

    st.max_dumps = (read_ini_int(&ini, "Diagnostics", "MaxTextureDumps", 0) as u32).min(256);
    st.max_managed_dumps =
        (read_ini_int(&ini, "Diagnostics", "MaxManagedTextureDumps", 48) as u32).min(64);
    st.sample_limit = (read_ini_int(&ini, "Diagnostics", "SamplesPerShaderPair", 4) as u32)
        .min(16)
        .max(1);
    st.capture_key = plugin_hotkey(
        2,
        read_ini_int(&ini, "Diagnostics", "CaptureKey", 0) as u32,
    );
    for s in st.shaders.values_mut() {
        if !s.pixel {
            continue;
        }
        let section = format!("PS_{}", hex64(s.hash));
        s.rule_stage = read_ini_int(&ini, &section, "AlbedoSampler", -1);
        s.rule_uv = read_ini_int(&ini, &section, "TexcoordIndex", -1);
    }
    log_msg!(
        "[V24] Settings: textures={} autoCapture={} rasterDepth={} planarLod={}\n",
        st.enabled as i32,
        st.auto_capture as i32,
        st.rasterize_depth as i32,
        st.fix_planar_lod as i32
    );
    log_msg!(
        "[V24] Opaque midground alpha fix={}\n",
        st.fix_midground_alpha as i32
    );
}

fn begin_capture(st: &mut TextureBridgeState, reason: &str) {
    if st.capture_file.is_some() {
        log_msg!("[V28.1] Capture already active; request ignored\n");
        return;
    }
    close_capture(st);
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    let suffix = format!(
        "capture_{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    );
    let root = format!("{}prototype_rtx_capture", st.base_dir);
    if let Ok(c_root) = CString::new(root.as_str()) {
        unsafe { CreateDirectoryA(c_root.as_ptr() as *const u8, std::ptr::null()) };
    }
    st.capture_dir = format!("{}\\{}", root, suffix);
    let created = CString::new(st.capture_dir.as_str())
        .map(|c| unsafe { CreateDirectoryA(c.as_ptr() as *const u8, std::ptr::null()) != 0 })
        .unwrap_or(false);
    if !created {
        log_msg!(
            "[V24] Cannot create capture directory, error={}\n",
            unsafe { GetLastError() }
        );
        return;
    }
    let Some(draws_file) = open_shared_write(&format!("{}\\draws.txt", st.capture_dir)) else {
        log_msg!("[V24] Cannot create capture log\n");
        return;
    };
    let mut cap_writer = BufWriter::new(draws_file);
    st.capture_start_frame = st.frame;
    st.submission_count = 0;
    st.capture_replay_start = get_particle_query_replay_stats();
    if let Some(sub_file) = open_shared_write(&format!("{}\\draw-order.csv", st.capture_dir)) {
        let mut sub_writer = BufWriter::with_capacity(64 * 1024, sub_file);
        let _ = writeln!(
            sub_writer,
            "frame,sequence,originalPS,originalVS,world,nullPS,rt,width,height,format,gameQueries,pluginQueries,queryOverflow,z,stencil,stencilFunc,stencilZFail,clipPlanes,s0,s1,s2,s3,s4,s5,s6,s7"
        );
        st.submission_file = Some(sub_writer);
    }
    st.captured_once = true;
    st.total_samples = 0;
    st.dump_attempts = 0;
    st.generated_dumps = 0;
    st.capture_frames = 360;
    unsafe { begin_particle_probe() };
    let _ = writeln!(
        cap_writer,
        "V29 CPU particle input probe; raw ranges include unreferenced vertices in indexed draws. No GPU readback."
    );
    let _ = writeln!(
        cap_writer,
        "V20 original textures and shader constants; MX matrices are effective Remix transforms. Texture identifiers are process pointers, not Remix hashes."
    );
    let _ = writeln!(
        cap_writer,
        "CAPTURE_TRIGGER {reason}; label is user-supplied, vision mode is not detected automatically."
    );
    st.capture_file = Some(cap_writer);
    CAPTURE_ACTIVE.store(true, Ordering::Relaxed);
    log_msg!("[V24] Capture started: {}\n", st.capture_dir);
}

fn poll_capture_request(st: &mut TextureBridgeState, allowed: bool, camera_ready: bool) {
    if !allowed || !camera_ready {
        st.request_arm_tick = 0;
        return;
    }
    let now = unsafe { GetTickCount() };
    if st.capture_file.is_some() || now.wrapping_sub(st.request_poll_tick) < 1000 {
        return;
    }
    st.request_poll_tick = now;
    let path = format!("{}prototype_rtx_capture.request", st.base_dir);
    let Ok(c_path) = CString::new(path.as_str()) else {
        return;
    };
    if unsafe { GetFileAttributesA(c_path.as_ptr() as *const u8) } == INVALID_FILE_ATTRIBUTES {
        st.request_arm_tick = 0;
        return;
    }
    if st.request_arm_tick == 0 {
        st.request_arm_tick = now;
        return;
    }
    if now.wrapping_sub(st.request_arm_tick) < 2000 {
        return;
    }
    let Ok(mut f) = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
    else {
        return;
    };
    let mut buf = [0u8; 33];
    let n = f.read(&mut buf).unwrap_or(0);
    drop(f);
    let valid = n > 0
        && n <= 31
        && !buf[..n].contains(&0)
        && std::str::from_utf8(&buf[..n]).is_ok_and(valid_capture_label);
    if !valid {
        log_msg!("[V28.1] Invalid capture request rejected\n");
        unsafe { DeleteFileA(c_path.as_ptr() as *const u8) };
        st.request_arm_tick = 0;
        return;
    }
    let label = std::str::from_utf8(&buf[..n]).unwrap().to_owned();
    begin_capture(st, &label);
    if st.capture_file.is_some() && unsafe { DeleteFileA(c_path.as_ptr() as *const u8) } == 0 {
        log_msg!(
            "[V28.1] Capture request cleanup failed error={}\n",
            unsafe { GetLastError() }
        );
    }
    st.request_arm_tick = 0;
}

fn dump_shader(st: &mut TextureBridgeState, shader_key: usize) {
    if shader_key == 0 || st.dumped_shaders.contains(&shader_key) {
        return;
    }
    let Some(s) = st.shaders.get(&shader_key) else {
        return;
    };
    st.dumped_shaders.push(shader_key);
    let stem = format!(
        "{}\\{}{}",
        st.capture_dir,
        if s.pixel { "ps_" } else { "vs_" },
        hex64(s.hash)
    );
    let _ = std::fs::write(format!("{stem}.asm"), s.assembly.as_bytes());
    let bin_bytes = unsafe {
        std::slice::from_raw_parts(s.bytes.as_ptr() as *const u8, s.bytes.len() * 4)
    };
    let _ = std::fs::write(format!("{stem}.bin"), bin_bytes);
}

#[allow(clippy::too_many_arguments)]
unsafe fn capture_draw(
    st: &mut TextureBridgeState,
    dev: *mut IDirect3DDevice9,
    ps: ShaderSnap,
    vs: Option<ShaderSnap>,
    textures: &[ComRef<IDirect3DBaseTexture9>; 16],
    draw: &DrawCallInfo,
    donor: i32,
    world: bool,
    raster_pass: RasterPass,
) {
    if st.capture_file.is_none() || st.total_samples >= 1024 {
        return;
    }
    let vs_hash = vs.map_or(0, |v| v.hash);
    let pair = ps.hash ^ vs_hash.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let count = *st.samples.get(&pair).unwrap_or(&0);

    let (ability_diagnostic, has_decal, has_damage, has_hive) = st
        .shaders
        .get(&ps.key)
        .map(|s| {
            (
                s.assembly.contains("consume_colour"),
                s.assembly.contains("decal"),
                s.assembly.contains("damage"),
                s.assembly.contains("hive_color"),
            )
        })
        .unwrap_or((false, false, false, false));

    let particle_diagnostic = vs.is_some()
        && (is_direct_sprite_pair(ps.hash, vs_hash)
            || is_soft_sprite_pair(ps.hash, vs_hash)
            || is_volume_smoke_pair(ps.hash, vs_hash));
    let facade_diagnostic =
        vs.is_some() && (is_facade_glow_pair(ps.hash, vs_hash) || is_midground_pair(ps.hash, vs_hash));
    let targeted = facade_diagnostic
        || particle_diagnostic
        || ability_diagnostic
        || has_decal
        || has_damage
        || has_hive
        || ps.hash == 0x1559_FD7C_EBA2_424E
        || (vs.is_some() && is_water_material_pair(ps.hash, vs_hash))
        || is_additive_pass_candidate(ps.hash)
        || ps.hash == 0x2AB0_904D_6806_E008
        || ps.hash == 0x2663_2311_C1D3_EB18
        || ps.hash == 0xAD1D_07A9_D5D1_4821
        || ps.hash == 0x9ACD_D5C8_2A8C_03CE
        || ps.hash == 0x1B6A_8783_2A52_6035
        || ps.hash == 0x2F8F_7DD0_F37D_6005
        || (vs.is_some()
            && (is_direct_sprite_pair(ps.hash, vs_hash) || is_soft_sprite_pair(ps.hash, vs_hash)))
        || ps.hash == 0x8F29_7D90_5593_7476;
    let detailed = world && (targeted || draw.user_memory);
    let mut buffer: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
    let mut indices: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
    let mut offset: UINT = 0;
    let mut stride: UINT = 0;
    let mut detail_key = pair;
    let particle_input = world && particle_diagnostic;
    if detailed && count < (if particle_input { 128 } else { 32 }) && st.samples_this_frame < 12 {
        if !draw.user_memory {
            dev_get_stream_source(dev, 0, buffer.out_ptr(), &mut offset, &mut stride);
            dev_get_indices(dev, indices.out_ptr());
        }
        let mut mix = |value: u64| {
            detail_key ^= value
                .wrapping_add(0x9e37_79b9_7f4a_7c15)
                .wrapping_add(detail_key << 6)
                .wrapping_add(detail_key >> 2);
        };
        if particle_input {
            mix((st.frame / 15) as u64);
        }
        if ability_diagnostic {
            let mut active: BOOL = 0;
            dev_get_pixel_shader_constant_b(dev, 0, &mut active, 1);
            mix(active as u64);
            mix((st.frame / 30) as u64);
        }
        mix(draw.user_memory as u64);
        mix(draw.user_vertices as usize as u64);
        mix(draw.user_indices as usize as u64);
        mix(draw.user_stride as u64);
        mix(draw.user_index_format as u64);
        mix(buffer.as_ptr() as usize as u64);
        mix(indices.as_ptr() as usize as u64);
        mix(offset as u64);
        mix(stride as u64);
        mix(draw.prim_type as u64);
        mix(draw.indexed as u64);
        mix(draw.base_vertex as UINT as u64);
        mix(draw.min_vertex as u64);
        mix(draw.vertex_count as u64);
        mix(draw.start_element as u64);
        mix(draw.primitive_count as u64);
        for s in 0..16 {
            if (ps.samplers & (1u16 << s)) != 0 {
                mix(textures[s].as_ptr() as usize as u64);
            }
        }
    }

    let do_log = if particle_input {
        !st.detailed_samples.contains(&detail_key)
            && st
                .particle_sample_windows
                .entry(pair)
                .or_default()
                .available(st.frame, count, st.samples_this_frame, st.total_samples)
    } else {
        should_capture_material(
            detailed,
            st.detailed_samples.contains(&detail_key),
            count,
            st.sample_limit,
            st.frame,
            st.samples_this_frame,
            st.total_samples,
        )
    };

    if do_log {
        if particle_input {
            st.particle_sample_windows
                .entry(pair)
                .or_default()
                .record(st.frame);
        }
        if detailed {
            st.detailed_samples.insert(detail_key);
        }
        *st.samples.entry(pair).or_insert(0) += 1;
        st.total_samples += 1;
        st.samples_this_frame += 1;
        dump_shader(st, ps.key);
        if let Some(v) = vs {
            dump_shader(st, v.key);
        }
        let frame = st.frame;
        let total_samples = st.total_samples;
        let capture_dir = st.capture_dir.clone();
        if let Some(ref mut f) = st.capture_file {
            let mut target: ComRef<IDirect3DSurface9> = ComRef::null();
            let mut target_desc = D3DSURFACE_DESC::default();
            let mut z: DWORD = 0;
            let mut color: DWORD = 0;
            if succeeded(dev_get_render_target(dev, 0, target.out_ptr())) && !target.is_null() {
                surf_get_desc(target.as_ptr(), &mut target_desc);
            }
            dev_get_render_state(dev, D3DRS_ZENABLE, &mut z);
            dev_get_render_state(dev, D3DRS_COLORWRITEENABLE, &mut color);
            let mut viewport = D3DVIEWPORT9::default();
            dev_get_viewport(dev, &mut viewport);
            let _ = writeln!(
                f,
                "DRAW frame={frame} ps={} vs={} used={:04X} known={} prim={} donor={donor} world={} rt={}x{} vp={}x{} z={z} color={color}",
                hex64(ps.hash),
                hex64(vs_hash),
                ps.samplers,
                ps.usage_known as i32,
                draw.primitive_count,
                world as i32,
                target_desc.width,
                target_desc.height,
                viewport.width,
                viewport.height
            );
            let _ = writeln!(
                f,
                " PASS rtFormat={} rtUsage={:08X} depthPrepass={} planarPair={}",
                target_desc.format,
                target_desc.usage,
                is_depth_color_prepass(ps.hash) as i32,
                (vs.is_some() && is_planar_lod_pair(ps.hash, vs_hash)) as i32
            );
            let _ = writeln!(f, " RASTER_INTENT kind={}", raster_pass as u32);
            dump_submission_state(f, dev);
            let _ = writeln!(
                f,
                " MATERIAL_INTENT ps={:016X} vs={:016X} solidRegister={} softSpritePair={} backdrop={}",
                ps.hash,
                vs_hash,
                if vs.is_some() {
                    solid_vehicle_register(ps.hash, vs_hash)
                } else {
                    -1
                },
                (vs.is_some() && is_soft_sprite_pair(ps.hash, vs_hash)) as i32,
                (vs.is_some() && is_backdrop_material(ps.hash, vs_hash)) as i32
            );
            let (mut alpha_test, mut alpha_blend, mut alpha_func, mut alpha_ref, mut src_blend, mut dest_blend) =
                (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
            dev_get_render_state(dev, D3DRS_ALPHATESTENABLE, &mut alpha_test);
            dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut alpha_blend);
            dev_get_render_state(dev, D3DRS_ALPHAFUNC, &mut alpha_func);
            dev_get_render_state(dev, D3DRS_ALPHAREF, &mut alpha_ref);
            dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src_blend);
            dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dest_blend);
            let _ = writeln!(
                f,
                " ALPHA test={alpha_test} blend={alpha_blend} func={alpha_func} ref={alpha_ref} src={src_blend} dst={dest_blend}"
            );
            let _ = writeln!(
                f,
                " DRAW_RANGE indexed={} type={} baseVertex={} minVertex={} vertices={} start={} detail={}",
                draw.indexed as i32,
                draw.prim_type,
                draw.base_vertex,
                draw.min_vertex,
                draw.vertex_count,
                draw.start_element,
                detailed as i32
            );
            const STATES: [D3DRENDERSTATETYPE; 6] = [
                D3DRS_ZWRITEENABLE,
                D3DRS_ZFUNC,
                D3DRS_DEPTHBIAS,
                D3DRS_SLOPESCALEDEPTHBIAS,
                D3DRS_TEXTUREFACTOR,
                D3DRS_BLENDOP,
            ];
            for state in STATES {
                let mut value: DWORD = 0;
                if succeeded(dev_get_render_state(dev, state, &mut value)) {
                    let _ = writeln!(f, " RS id={state} value={value:08X}");
                }
            }
            for s in 0..2u32 {
                for state in STAGE_6_TYPES {
                    let mut value: DWORD = 0;
                    if succeeded(dev_get_texture_stage_state(dev, s, state, &mut value)) {
                        let _ = writeln!(f, " TSS stage={s} id={state} value={value:08X}");
                    }
                }
            }
            let mut declaration: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
            if succeeded(dev_get_vertex_declaration(dev, declaration.out_ptr()))
                && !declaration.is_null()
            {
                let mut elements = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
                let mut n = elements.len() as UINT;
                if succeeded(vdecl_get_declaration(
                    declaration.as_ptr(),
                    elements.as_mut_ptr(),
                    &mut n,
                )) {
                    for el in elements.iter().take(n as usize) {
                        let _ = writeln!(
                            f,
                            " DECL stream={} offset={} type={} usage={} index={}",
                            el.stream, el.offset, el.type_, el.usage, el.usage_index
                        );
                    }
                }
            }
            let mut constants = [[0.0f32; 4]; 40];
            if succeeded(dev_get_vertex_shader_constant_f(
                dev,
                0,
                constants[0].as_mut_ptr(),
                40,
            )) {
                for (i, c) in constants.iter().enumerate() {
                    let _ = writeln!(f, " VC{i} {} {} {} {}", c[0], c[1], c[2], c[3]);
                }
            }
            let mut booleans = [0 as BOOL; 16];
            if succeeded(dev_get_pixel_shader_constant_b(dev, 0, booleans.as_mut_ptr(), 16)) {
                let _ = write!(f, " PS_BOOL");
                for &v in &booleans {
                    let _ = write!(f, " {}", (v != 0) as i32);
                }
                let _ = writeln!(f);
            }
            let mut pixel_constants = [[0.0f32; 4]; 96];
            if succeeded(dev_get_pixel_shader_constant_f(
                dev,
                0,
                pixel_constants[0].as_mut_ptr(),
                96,
            )) {
                for (i, c) in pixel_constants.iter().enumerate() {
                    let _ = writeln!(f, " PC{i} {} {} {} {}", c[0], c[1], c[2], c[3]);
                }
            }
            if !draw.user_memory {
                if buffer.is_null() {
                    dev_get_stream_source(dev, 0, buffer.out_ptr(), &mut offset, &mut stride);
                }
                if indices.is_null() {
                    dev_get_indices(dev, indices.out_ptr());
                }
                let _ = writeln!(
                    f,
                    " GEOMETRY vb={:p} ib={:p} streamOffset={offset} stride={stride}",
                    buffer.as_ptr(),
                    indices.as_ptr()
                );
            } else {
                let _ = writeln!(
                    f,
                    " GEOMETRY_UP vertices={:p} indices={:p} stride={} indexFormat={}",
                    draw.user_vertices, draw.user_indices, draw.user_stride, draw.user_index_format
                );
            }
            let mut vb_desc = D3DVERTEXBUFFER_DESC::default();
            let mut ib_desc = D3DINDEXBUFFER_DESC::default();
            if !buffer.is_null() && succeeded(vb_get_desc(buffer.as_ptr(), &mut vb_desc)) {
                let _ = writeln!(
                    f,
                    " VB_DESC size={} usage={:08X} pool={} fvf={:08X}",
                    vb_desc.size, vb_desc.usage, vb_desc.pool, vb_desc.fvf
                );
            }
            if !indices.is_null() && succeeded(ib_get_desc(indices.as_ptr(), &mut ib_desc)) {
                let _ = writeln!(
                    f,
                    " IB_DESC size={} usage={:08X} pool={} format={}",
                    ib_desc.size, ib_desc.usage, ib_desc.pool, ib_desc.format
                );
            }
            if particle_input {
                if let Some((begin, length)) = particle_byte_range(
                    draw.indexed,
                    draw.prim_type,
                    draw.base_vertex,
                    draw.min_vertex,
                    draw.vertex_count,
                    draw.start_element,
                    draw.primitive_count,
                    if draw.user_memory { 0 } else { offset },
                    if draw.user_memory {
                        draw.user_stride
                    } else {
                        stride
                    },
                ) {
                    dump_particle_buffer(
                        f,
                        &capture_dir,
                        total_samples,
                        buffer.as_ptr(),
                        begin,
                        length,
                        if draw.user_memory {
                            draw.user_vertices
                        } else {
                            std::ptr::null()
                        },
                    );
                } else {
                    let _ = writeln!(f, " PARTICLE_INPUT status=range-rejected");
                }
            }
            const TRANSFORM_TYPES: [u32; 3] = [D3DTS_WORLD, D3DTS_VIEW, D3DTS_PROJECTION];
            const LABELS: [&str; 3] = ["WORLD", "VIEW", "PROJECTION"];
            for t in 0..3 {
                let mut m = D3DMATRIX::default();
                if succeeded(dev_get_transform(dev, TRANSFORM_TYPES[t], &mut m)) {
                    for r in 0..4 {
                        let _ = writeln!(
                            f,
                            " MX_{}_{r} {} {} {} {}",
                            LABELS[t], m.m[r][0], m.m[r][1], m.m[r][2], m.m[r][3]
                        );
                    }
                }
            }
            if let Some(v) = vs {
                let _ = writeln!(
                    f,
                    " MATRIX_REGISTERS world={} wvp={}",
                    v.world_register, v.wvp_register
                );
            }
        }
    }

    // Prefer the actual window mask before unrelated textures fill the F8 quota.
    let mask_stage: usize = if facade_diagnostic {
        if is_midground_pair(ps.hash, vs_hash) {
            if ps.hash == 0x60F8_D280_1374_E3BB {
                3
            } else {
                2
            }
        } else {
            7
        }
    } else {
        16
    };

    for index in 0..16usize {
        let stage = if mask_stage == 16 {
            index
        } else if index == 0 {
            mask_stage
        } else if index <= mask_stage {
            index - 1
        } else {
            index
        };
        let texture = textures[stage].as_ptr();
        if texture.is_null() || res_get_type(texture) != D3DRTYPE_TEXTURE {
            continue;
        }
        let mut d = D3DSURFACE_DESC::default();
        if failed(tex_get_level_desc(texture as *mut IDirect3DTexture9, 0, &mut d)) {
            continue;
        }
        let name = format!("tex_{:p}.dds", texture);
        if do_log {
            let (mut u, mut v, mut srgb, mut tci, mut flags) = (0u32, 0u32, 0u32, 0u32, 0u32);
            dev_get_sampler_state(dev, stage as u32, D3DSAMP_ADDRESSU, &mut u);
            dev_get_sampler_state(dev, stage as u32, D3DSAMP_ADDRESSV, &mut v);
            dev_get_sampler_state(dev, stage as u32, D3DSAMP_SRGBTEXTURE, &mut srgb);
            if stage < 8 {
                dev_get_texture_stage_state(dev, stage as u32, D3DTSS_TEXCOORDINDEX, &mut tci);
                dev_get_texture_stage_state(
                    dev,
                    stage as u32,
                    D3DTSS_TEXTURETRANSFORMFLAGS,
                    &mut flags,
                );
            }
            if let Some(ref mut f) = st.capture_file {
                let _ = writeln!(
                    f,
                    " S{stage}={name} {}x{} fmt={} usage={:08X} pool={} u={u} v={v} srgb={srgb} tci={tci} flags={flags}",
                    d.width, d.height, d.format, d.usage, d.pool
                );
            }
        }
        let managed_eligible = world && targeted && is_managed_diagnostic_texture(&d);
        let water_diagnostic = vs.is_some() && is_water_material_pair(ps.hash, vs_hash);
        let managed_limit = if water_diagnostic {
            st.max_managed_dumps.saturating_sub(1)
        } else if particle_diagnostic {
            st.max_managed_dumps.saturating_sub(2)
        } else {
            st.max_managed_dumps.saturating_sub(10)
        };
        let limit = if st.max_dumps != 0 {
            st.max_dumps
        } else if managed_eligible {
            managed_limit
        } else {
            0
        };
        let used_or_stale_light = (ps.samplers & (1u16 << stage)) != 0
            || (raster_pass == RasterPass::AdditiveLight && stage == 0 && managed_eligible);
        if st.dump_attempts >= limit
            || st.dumps_this_frame >= 1
            || !used_or_stale_light
            || !color_texture(texture)
            || d.width > 4096
            || d.height > 4096
            || st.dumped_textures.contains(&texture)
        {
            continue;
        }
        com_add_ref(texture);
        st.dumped_textures.push(texture);
        st.dump_attempts += 1;
        st.dumps_this_frame += 1;
        let full = format!("{}\\{}", st.capture_dir, name);
        let hr = CString::new(full.as_str())
            .map(|c| {
                D3DXSaveTextureToFileA(c.as_ptr(), D3DXIFF_DDS, texture, std::ptr::null())
            })
            .unwrap_or(-1);
        if let Some(ref mut f) = st.capture_file {
            let _ = writeln!(f, "DUMP {name} hr={:08X}", hr as u32);
        }
    }
}

pub fn initialize_texture_bridge() {
    let mut path_buf = [0u8; 260];
    let len = unsafe {
        GetModuleFileNameA(
            std::ptr::null_mut(),
            path_buf.as_mut_ptr(),
            path_buf.len() as u32,
        )
    } as usize;
    let exe = String::from_utf8_lossy(&path_buf[..len.min(path_buf.len())]);
    let base_dir = match exe.rfind('\\') {
        Some(pos) => exe[..=pos].to_owned(),
        None => String::new(),
    };
    let ini_path = format!("{}prototype_rtx.ini", base_dir);
    initialize_vehicle_pbr(&base_dir);
    let capture_key = with_state(|st| {
        st.base_dir = base_dir;
        st.ini_path = ini_path;
        load_settings(st);
        st.capture_key
    });
    log_msg!(
        "[V29] F7 toggle routing; F9 reload rules. CaptureKey={} (119=F8; 0=file request only). Each key press starts a separate capture.\n",
        capture_key
    );
}

/// Synchronizes `texture_bridge`'s internal frame counter to the global `Present` frame counter
/// (preventing cache timestamp drift across vanilla D3D9 passthrough when `texture_bridge_frame`
/// is skipped).
pub fn sync_texture_bridge_frame(frame: u32) {
    with_state(|st| {
        st.frame = frame;
    });
}

pub fn texture_bridge_frame(camera_ready: bool) {
    end_depth_batch();
    unsafe { particle_query_replay_frame() };
    engine_visibility_frame();
    flush_vehicle_pbr();
    update_sun_bridge();

    let report_vis = with_state(|st| {
        let prof_draws = st.profile_depth_draws + HOT_PROFILE_DEPTH_DRAWS.swap(0, Ordering::Relaxed);
        if PROFILE_DEPTH_BATCHES.load(Ordering::Relaxed) && prof_draws > 500 {
            st.profile_depth_frames += 1;
            if st.profile_depth_frames % 240 == 0 {
                let batch = st.profile_depth_frames != 240 && st.profile_depth_frames != 720;
                DEPTH_BATCHING.store(batch, Ordering::Relaxed);
                let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
                unsafe { GetLocalTime(&mut now) };
                log_msg!(
                    "[V54-AB] time={:02}:{:02}:{:02} gameplayFrames={} batch={}\n",
                    now.wHour,
                    now.wMinute,
                    now.wSecond,
                    st.profile_depth_frames,
                    batch as i32
                );
                if st.profile_depth_frames == 960 {
                    PROFILE_DEPTH_BATCHES.store(false, Ordering::Relaxed);
                }
            }
        }
        st.profile_depth_draws = 0;

        // Fold lock-free per-frame counters into state once per frame.
        st.frame_world += HOT_FRAME_WORLD.swap(0, Ordering::Relaxed);
        st.frame_overrides += HOT_FRAME_OVERRIDES.swap(0, Ordering::Relaxed);
        st.frame_unmapped += HOT_FRAME_UNMAPPED.swap(0, Ordering::Relaxed);
        st.frame_avoided_state_calls += HOT_FRAME_AVOIDED_STATE.swap(0, Ordering::Relaxed);
        st.frame_uv += HOT_FRAME_UV.swap(0, Ordering::Relaxed);
        st.frame_raster_depth += HOT_FRAME_RASTER_DEPTH.swap(0, Ordering::Relaxed);
        st.native_shadow_draws = st
            .native_shadow_draws
            .saturating_add(HOT_NATIVE_SHADOW_DRAWS.swap(0, Ordering::Relaxed));
        st.depth_color_draws = st
            .depth_color_draws
            .saturating_add(HOT_DEPTH_COLOR_DRAWS.swap(0, Ordering::Relaxed));
        st.depth_color_primitives += HOT_DEPTH_COLOR_PRIMS.swap(0, Ordering::Relaxed);
        st.depth_camera_skips = st
            .depth_camera_skips
            .saturating_add(HOT_DEPTH_CAMERA_SKIPS.swap(0, Ordering::Relaxed));
        st.masked_depth_forwards = st
            .masked_depth_forwards
            .saturating_add(HOT_MASKED_DEPTH_FORWARDS.swap(0, Ordering::Relaxed));
        st.depth_batch_opens = st
            .depth_batch_opens
            .saturating_add(HOT_DEPTH_BATCH_OPENS.swap(0, Ordering::Relaxed));
        st.depth_batch_reuses = st
            .depth_batch_reuses
            .saturating_add(HOT_DEPTH_BATCH_REUSES.swap(0, Ordering::Relaxed));

        let next_frame = st.frame.wrapping_add(1);
        let global_frame = crate::bridge::vram_guard::current_vram_frame();
        st.frame = crate::bridge::vram_guard::effective_retire_base_frame(next_frame, global_frame);
        st.dumps_this_frame = 0;
        st.samples_this_frame = 0;
        st.submission_count = 0;
        if st.capture_file.is_some() && st.capture_frames != 0 {
            st.capture_frames -= 1;
            if st.capture_frames == 0 {
                close_capture(st);
            }
        }
        if camera_ready && st.frame_world >= 10 {
            st.world_frames += 1;
            if st.world_frames >= 120 && st.auto_capture && !st.captured_once {
                st.captured_once = true;
                begin_capture(st, "automatic");
            }
        }

        let mut foreground_pid: DWORD = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut foreground_pid) };
        let mut bridge = SkyReaderSnapshot::default();
        let game_pid = unsafe { GetCurrentProcessId() };
        let fresh_bridge = foreground_pid != game_pid && read_remix_sky_mode(&mut bridge);
        let allowed = accept_plugin_hotkeys(
            foreground_pid,
            game_pid,
            fresh_bridge,
            bridge.status,
            bridge.server_pid,
        );
        // V60: Culling toggle (F6) and texture-routing reset/toggle (F7) hotkeys removed.
        // All culling and reset controls live exclusively in the in-game menu (`Insert`/`F10`)
        // and `prototype_rtx.ini`. Only `F9` (INI hot-reload) and optional `CaptureKey` remain.
        let mut presses = [false; 4];
        for i in [2usize, 3usize] {
            let key = plugin_hotkey(i as u32, st.capture_key);
            let down = key != 0 && (unsafe { GetAsyncKeyState(key as i32) } & (0x8000u16 as i16)) != 0;
            presses[i] = st.hotkeys[i].pressed(down, allowed);
        }
        if presses[2] {
            if camera_ready {
                close_capture(st);
                begin_capture(st, "keyboard");
            } else {
                log_msg!("[V24] Capture deferred: camera not ready\n");
            }
        }
        if presses[3] {
            load_settings(st);
        }
        let alt_down = (unsafe { GetAsyncKeyState(VK_MENU as i32) } & (0x8000u16 as i16)) != 0;
        let f11_down = (unsafe { GetAsyncKeyState(VK_LIGHT_DUMP_F11 as i32) } & (0x8000u16 as i16)) != 0;
        if st.light_dump_hotkey.pressed(f11_down, allowed && !alt_down) {
            let _ = request_engine_lights_dump();
        }
        poll_capture_request(st, allowed, camera_ready);

        let periodic = st.frame % 300 == 0;
        if periodic {
            log_msg!(
                "[V24-INPUT] foreground={} game={} bridge={} status={} accepted={}\n",
                foreground_pid,
                game_pid,
                bridge.server_pid,
                bridge.status,
                allowed as i32
            );
            for probe in &mut st.route_probes {
                if probe.seen != 0 {
                    log_msg!(
                        "[V24-ROUTE] ps={:016X} seen={} world={} paintReady={} raster={} donorReady={} bound={} uvApplied={} stageApplied={} completed={}\n",
                        probe.ps,
                        probe.seen,
                        probe.world,
                        probe.paint,
                        probe.raster,
                        probe.donor,
                        probe.bound,
                        probe.uv,
                        probe.stages,
                        probe.completed
                    );
                    probe.reset();
                }
            }
            log_msg!(
                "[V24-STATS] frame={} world={} routed={} unmapped={}\n",
                st.frame,
                st.frame_world,
                st.frame_overrides,
                st.frame_unmapped
            );
            log_msg!(
                "[V24-FIXES] depthRaster={} planar={} directUV={} queryFailures={}\n",
                st.frame_raster_depth,
                st.frame_planar,
                st.frame_uv,
                QUERY_FAILURES.load(Ordering::Relaxed)
            );
            log_msg!(
                "[V30-BLEND] residualDraws={} enabled={}\n",
                st.residual_draws,
                st.split_particle_blend as i32
            );
            st.residual_draws = 0;
            log_msg!(
                "[V24-LOD] draws={} opaqueFixed={} fadingOrOtherAlpha={}\n",
                st.frame_midground,
                st.frame_opaque_midground,
                st.frame_fading_midground
            );
            log_msg!(
                "[V24-MATERIAL-FIXES] water={} damagedBase={}\n",
                st.frame_water,
                st.frame_damaged_base
            );
            log_msg!(
                "[V24-PASSES] additiveLightRaster={} softEffectRaster={} vehiclePaint={}\n",
                st.frame_light_passes,
                st.frame_soft_effects,
                st.frame_vehicle_paint
            );
            log_msg!(
                "[V45-PASSES] frames=300 nativeShadowDraws={} depthColorRaster={} depthColorPrimitives={}\n",
                st.native_shadow_draws,
                st.depth_color_draws,
                st.depth_color_primitives
            );
            st.native_shadow_draws = 0;
            st.depth_color_draws = 0;
            st.depth_color_primitives = 0;
            log_msg!(
                "[V46-DEPTH] frames=300 cameraScopesSkipped={}\n",
                st.depth_camera_skips
            );
            log_msg!(
                "[V52-DEPTH] frames=300 maskedNative={} rgbRaster={}\n",
                st.masked_depth_forwards,
                st.depth_camera_skips
            );
            st.masked_depth_forwards = 0;
            log_msg!(
                "[V53-DEPTH] batchBegins={} reused={} enabled={}\n",
                st.depth_batch_opens,
                st.depth_batch_reuses,
                DEPTH_BATCHING.load(Ordering::Relaxed) as i32
            );
            st.depth_batch_opens = 0;
            st.depth_batch_reuses = 0;
            st.depth_camera_skips = 0;
            report_vehicle_paint();
            report_smoke_bridge();
            report_window_glow();
            report_facade_glow();
            log_msg!(
                "[V27-BUS] attempted={} converted={} enabled={}\n",
                st.bus_ffp_attempted,
                st.bus_ffp_applied,
                st.capture_baked_bus as i32
            );
            st.bus_ffp_attempted = 0;
            st.bus_ffp_applied = 0;
            log_msg!(
                "[V24-FIRE] fixedFunctionDraws={} enabled={}\n",
                st.fire_captures,
                st.capture_fire_vertex_color as i32
            );
            st.fire_captures = 0;
            log_msg!(
                "[V26-SPRITE] straight={} rgbAdditive={} atlasFirstFrame={} textureAlphaAdditive={} enabled={}\n",
                st.sprite_captures[1],
                st.sprite_captures[2],
                st.sprite_captures[3],
                st.sprite_captures[4],
                st.capture_sprite_vertex_color as i32
            );
            st.sprite_captures = [0; 5];
            log_msg!(
                "[V24-MATERIALS] solidVehicles={} softSprites={} backdrop={}\n",
                st.frame_solid_vehicles,
                st.frame_soft_sprites,
                st.frame_backdrop
            );
            log_msg!(
                "[V42-STATE] last-frame redundant sampler/UV calls avoided={}\n",
                st.frame_avoided_state_calls
            );
            let p_kept = PARTICLES_KEPT_TOTAL.swap(0, Ordering::Relaxed);
            let p_dis = PARTICLES_SKIPPED_DISABLED.swap(0, Ordering::Relaxed);
            let p_dist = PARTICLES_SKIPPED_DISTANCE.swap(0, Ordering::Relaxed);
            let p_bud = PARTICLES_SKIPPED_BUDGET.swap(0, Ordering::Relaxed);
            *LAST_PARTICLE_TELEMETRY.write() = ParticleTelemetrySnapshot {
                kept: p_kept,
                skipped_disabled: p_dis,
                skipped_distance: p_dist,
                skipped_budget: p_bud,
            };
            if p_kept != 0 || p_dis != 0 || p_dist != 0 || p_bud != 0 {
                log_msg!(
                    "[V59-PARTICLES] kept={} skippedDisabled={} skippedDist={} skippedBudget={}\n",
                    p_kept,
                    p_dis,
                    p_dist,
                    p_bud
                );
            }
            flush_static_ffp_telemetry();
        }
        FRAME_PARTICLES_KEPT.store(0, Ordering::Relaxed);

        st.frame_world = 0;
        st.frame_overrides = 0;
        st.frame_unmapped = 0;
        st.frame_raster_depth = 0;
        st.frame_planar = 0;
        st.frame_uv = 0;
        st.frame_midground = 0;
        st.frame_opaque_midground = 0;
        st.frame_fading_midground = 0;
        st.frame_water = 0;
        st.frame_damaged_base = 0;
        st.frame_solid_vehicles = 0;
        st.frame_soft_sprites = 0;
        st.frame_backdrop = 0;
        st.frame_avoided_state_calls = 0;
        st.frame_light_passes = 0;
        st.frame_soft_effects = 0;
        st.frame_vehicle_paint = 0;
        periodic
    });

    if report_vis {
        report_engine_visibility();
    }
}

pub fn texture_bridge_capture_active() -> bool {
    CAPTURE_ACTIVE.load(Ordering::Relaxed)
}

pub unsafe fn warmup_texture_bridge_effects(dev: *mut IDirect3DDevice9) {
    if dev.is_null() {
        return;
    }
    warmup_smoke_bridge(dev);
    warmup_facade_glow(dev);
}

pub fn reset_texture_bridge() {
    end_depth_batch();
    unsafe { reset_particle_query_replay() };
    reset_submission_diagnostics();
    reset_smoke_bridge();
    reset_window_glow();
    reset_facade_glow();
    reset_particle_atlases();
    reset_vehicle_paint();
    reset_sun_observation();
    let dq = DEPTH_QUERY.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if !dq.is_null() {
        unsafe { com_release(dq) };
    }
    with_state(|st| {
        unsafe {
            com_release(st.water_key);
        }
        st.water_key = std::ptr::null_mut();
        st.water_key_attempted = false;
        close_capture(st);
        unsafe {
            for i in 0..st.paint_texture_count {
                com_release(st.paint_textures[i].texture);
                st.paint_textures[i] = PaintTexture::empty();
            }
            for i in 0..st.backdrop_texture_count {
                com_release(st.backdrop_textures[i].source);
                com_release(st.backdrop_textures[i].result);
                st.backdrop_textures[i] = BackdropTexture::empty();
            }
        }
        st.paint_texture_count = 0;
        st.backdrop_texture_count = 0;
        unsafe {
            for (_, s) in st.shaders.drain() {
                com_release(s.planar_vs);
                com_release(s.planar_ps);
                com_release(s.relocated_ps);
                com_release(s.fire_vs);
                com_release(s.residual_vs);
                com_release(s.owner);
            }
        }
        st.world_frames = 0;
    });
}

pub unsafe fn is_current_depth_disabled_world_effect(device: *mut IDirect3DDevice9) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        with_state(|st| {
            if !st.enabled || !st.route_soft_sprites || !st.capture_sprite_vertex_color {
                return false;
            }
            let mut ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
            let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
            if failed(dev_get_pixel_shader(device, ps.out_ptr())) {
                return false;
            }
            let Some(pixel) = find_shader(st, ps.as_ptr() as *mut IUnknown, true) else {
                return false;
            };
            if pixel.hash != 0x949E_8C98_528D_9AD4 || pixel.rule_stage >= 0 || pixel.rule_uv >= 0 {
                return false;
            }
            if failed(dev_get_vertex_shader(device, vs.out_ptr())) {
                return false;
            }
            let Some(vertex) = find_shader(st, vs.as_ptr() as *mut IUnknown, false) else {
                return false;
            };
            if vertex.hash != 0x634C_73BF_0907_833E {
                return false;
            }
            let (mut blend, mut src, mut dst, mut op, mut zwrite) = (0u32, 0u32, 0u32, 0u32, 0u32);
            succeeded(dev_get_render_state(device, D3DRS_ALPHABLENDENABLE, &mut blend))
                && succeeded(dev_get_render_state(device, D3DRS_SRCBLEND, &mut src))
                && succeeded(dev_get_render_state(device, D3DRS_DESTBLEND, &mut dst))
                && succeeded(dev_get_render_state(device, D3DRS_BLENDOP, &mut op))
                && succeeded(dev_get_render_state(device, D3DRS_ZWRITEENABLE, &mut zwrite))
                && is_depth_disabled_soft_sprite(pixel.hash, vertex.hash, blend, src, dst, op, zwrite)
        })
    }))
    .unwrap_or(false)
}

pub unsafe fn read_current_shader_matrices(
    device: *mut IDirect3DDevice9,
    current_vs: *mut *mut IDirect3DVertexShader9,
) -> ShaderMatrices {
    let mut result = ShaderMatrices::default();
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if failed(dev_get_vertex_shader(device, current_vs)) || (*current_vs).is_null() {
            return;
        }
        let Some(shader) = find_shader_fast(*current_vs as *mut IUnknown, false) else {
            return;
        };
        result.hash = shader.hash;
        let world = shader.world_register;
        let wvp = shader.wvp_register;
        if render_optimizations_enabled() && world >= 0 && wvp >= 0 && (world - wvp).abs() == 4 {
            let mut constants = [[0.0f32; 4]; 8];
            if succeeded(dev_get_vertex_shader_constant_f(
                device,
                world.min(wvp) as u32,
                constants[0].as_mut_ptr(),
                8,
            )) {
                let w_off = if world < wvp { 0 } else { 4 };
                let wvp_off = if wvp < world { 0 } else { 4 };
                for r in 0..4 {
                    result.world.m[r] = constants[w_off + r];
                    result.wvp.m[r] = constants[wvp_off + r];
                }
                result.has_world = matrix::is_finite(&result.world);
                result.has_wvp = matrix::is_finite(&result.wvp);
                return;
            }
        }
        let read_mat = |index: i32, out: &mut D3DMATRIX| -> bool {
            index >= 0
                && succeeded(dev_get_vertex_shader_constant_f(
                    device,
                    index as u32,
                    out.m[0].as_mut_ptr(),
                    4,
                ))
                && matrix::is_finite(out)
        };
        result.has_world = read_mat(world, &mut result.world);
        result.has_wvp = read_mat(wvp, &mut result.wvp);
    }));
    result
}

pub unsafe fn read_current_world_matrix(
    device: *mut IDirect3DDevice9,
    out: &mut D3DMATRIX,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        if failed(dev_get_vertex_shader(device, vs.out_ptr())) || vs.is_null() {
            return false;
        }
        let Some(shader) = find_shader_fast(vs.as_ptr() as *mut IUnknown, false) else {
            return false;
        };
        if shader.world_register < 0 {
            return false;
        }
        let mut value = D3DMATRIX::default();
        if failed(dev_get_vertex_shader_constant_f(
            device,
            shader.world_register as u32,
            value.m[0].as_mut_ptr(),
            4,
        )) || !matrix::is_finite(&value)
        {
            return false;
        }
        let det = matrix::determinant(&value);
        if !det.is_finite() || det.abs() < 1.0e-8 {
            return false;
        }
        *out = value;
        true
    }))
    .unwrap_or(false)
}

pub fn can_skip_native_shadow_draw() -> bool {
    native_shadow_optimization_active()
        && !CAPTURE_ACTIVE.load(Ordering::Relaxed)
        && current_depth_query_state() == DepthQueryState::Idle
}

pub unsafe fn match_native_shadow_draw(
    dev: *mut IDirect3DDevice9,
    ps_hash: &mut u64,
    vs_hash: &mut u64,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let active = {
            let guard = STATE.read();
            match guard.as_ref() {
                Some(st) => st.enabled && st.capture_file.is_none() && st.rasterize_depth,
                None => false,
            }
        };
        if !active {
            return false;
        }
        let (mut color, mut zwrite) = (0u32, 0u32);
        if failed(dev_get_render_state(dev, D3DRS_COLORWRITEENABLE, &mut color))
            || color != 0
            || failed(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut zwrite))
            || zwrite == 0
        {
            return false;
        }
        let Some(desc) = crate::bridge::hooks::get_shadow_rt0_desc(dev) else {
            return false;
        };
        if !is_captured_shadow_target(&desc, color, zwrite) {
            return false;
        }
        let mut ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
        let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        if failed(dev_get_pixel_shader(dev, ps.out_ptr()))
            || failed(dev_get_vertex_shader(dev, vs.out_ptr()))
        {
            return false;
        }
        let Some(pixel) = find_shader_fast(ps.as_ptr() as *mut IUnknown, true) else {
            return false;
        };
        let Some(vertex) = find_shader_fast(vs.as_ptr() as *mut IUnknown, false) else {
            return false;
        };
        let include_d331 = depth_pass_optimization_active() || native_shadow_optimization_active();
        if pixel.rule_stage >= 0
            || pixel.rule_uv >= 0
            || !is_captured_zfill_pair_ex(pixel.hash, vertex.hash, include_d331)
        {
            return false;
        }
        *ps_hash = pixel.hash;
        *vs_hash = vertex.hash;
        HOT_NATIVE_SHADOW_DRAWS.fetch_add(1, Ordering::Relaxed);
        true
    }))
    .unwrap_or(false)
}

unsafe fn open_raster_query(device: *mut IDirect3DDevice9) -> *mut IDirect3DQuery9 {
    let mut dq = DEPTH_QUERY.load(Ordering::Acquire);
    if dq.is_null() {
        let mut created: *mut IDirect3DQuery9 = std::ptr::null_mut();
        if failed(dev_create_query(device, D3DQUERYTYPE_OCCLUSION, &mut created))
            || created.is_null()
        {
            if QUERY_FAILURES.fetch_add(1, Ordering::Relaxed) < 4 {
                log_msg!("[V24] Depth prepass query unavailable; draw forwarded unchanged\n");
            }
            return std::ptr::null_mut();
        }
        DEPTH_QUERY.store(created, Ordering::Release);
        dq = created;
    }
    mark_plugin_raster_query(dq);
    if !dq.is_null() && succeeded(query_issue(dq, D3DISSUE_BEGIN)) {
        com_add_ref(dq);
        return dq;
    }
    if QUERY_FAILURES.fetch_add(1, Ordering::Relaxed) < 4 {
        log_msg!("[V24] Depth prepass query begin failed; draw forwarded unchanged\n");
    }
    std::ptr::null_mut()
}

pub fn end_depth_batch() {
    let query = DEPTH_BATCH.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if query.is_null() {
        return;
    }
    // Clear before Issue: the query detour and particle replay may reenter.
    DEPTH_BATCH_LENGTH.store(0, Ordering::Relaxed);
    unsafe {
        if failed(query_issue(query, D3DISSUE_END)) {
            DEPTH_BATCHING.store(false, Ordering::Relaxed);
            PROFILE_DEPTH_BATCHES.store(false, Ordering::Relaxed);
        }
        com_release(query);
    }
}

pub fn configure_depth_batching(available: bool) {
    let _order = submission_order().lock();
    end_depth_batch();
    DEPTH_BATCHING.store(available, Ordering::Relaxed);
    let mut flag = [0u8; 2];
    let prof = available
        && unsafe {
            GetEnvironmentVariableA(
                b"PROTOTYPE_RTX_PROFILE_DEPTH_BATCH\0".as_ptr(),
                flag.as_mut_ptr(),
                flag.len() as u32,
            ) == 1
                && flag[0] == b'1'
        };
    PROFILE_DEPTH_BATCHES.store(prof, Ordering::Relaxed);
    with_state(|st| {
        st.profile_depth_frames = 0;
        st.profile_depth_draws = 0;
    });
    set_submission_query_barrier(if available {
        Some(end_depth_batch)
    } else {
        None
    });
}

unsafe fn begin_depth_color(
    device: *mut IDirect3DDevice9,
    primitives: UINT,
    owned: &mut *mut IDirect3DQuery9,
    allow_batch: bool,
) -> bool {
    if !DEPTH_BATCH.load(Ordering::Acquire).is_null()
        && allow_batch
        && DEPTH_BATCH_LENGTH.load(Ordering::Relaxed) < 128
    {
        DEPTH_BATCH_LENGTH.fetch_add(1, Ordering::Relaxed);
        HOT_DEPTH_BATCH_REUSES.fetch_add(1, Ordering::Relaxed);
        HOT_DEPTH_COLOR_DRAWS.fetch_add(1, Ordering::Relaxed);
        HOT_DEPTH_COLOR_PRIMS.fetch_add(primitives as u64, Ordering::Relaxed);
        return true;
    }
    end_depth_batch();
    let state = current_depth_query_state();
    if state == DepthQueryState::Unknown {
        return false;
    }
    let mut opened_new = false;
    let mut opened_batch = false;
    if state == DepthQueryState::Idle {
        let q = open_raster_query(device);
        if q.is_null() {
            return false;
        }
        opened_new = true;
        if allow_batch
            && DEPTH_BATCHING.load(Ordering::Relaxed)
            && !CAPTURE_ACTIVE.load(Ordering::Relaxed)
        {
            DEPTH_BATCH.store(q, Ordering::Release);
            DEPTH_BATCH_LENGTH.store(1, Ordering::Relaxed);
            *owned = std::ptr::null_mut();
            opened_batch = true;
        } else {
            *owned = q;
        }
    }
    if opened_batch {
        HOT_DEPTH_BATCH_OPENS.fetch_add(1, Ordering::Relaxed);
    }
    if opened_new {
        HOT_FRAME_RASTER_DEPTH.fetch_add(1, Ordering::Relaxed);
    }
    HOT_DEPTH_COLOR_DRAWS.fetch_add(1, Ordering::Relaxed);
    HOT_DEPTH_COLOR_PRIMS.fetch_add(primitives as u64, Ordering::Relaxed);
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthDecision {
    None,
    Submit,
    Skip,
}

pub struct DepthColorDraw {
    pub ps: u64,
    pub vs: u64,
    query: *mut IDirect3DQuery9,
}

impl Default for DepthColorDraw {
    fn default() -> Self {
        Self::new()
    }
}

impl DepthColorDraw {
    pub fn new() -> Self {
        Self {
            ps: 0,
            vs: 0,
            query: std::ptr::null_mut(),
        }
    }

    pub unsafe fn begin(
        &mut self,
        dev: *mut IDirect3DDevice9,
        draw: &DrawCallInfo,
        writes_rgb: bool,
    ) -> DepthDecision {
        if !render_optimizations_enabled() {
            return DepthDecision::None;
        }
        let include_d331 = depth_pass_optimization_active();
        let matched = catch_unwind(AssertUnwindSafe(|| -> Option<(ShaderSnap, ShaderSnap)> {
            let active = {
                let guard = STATE.read();
                match guard.as_ref() {
                    Some(st) => st.enabled && st.rasterize_depth,
                    None => false,
                }
            };
            if !active {
                return None;
            }
            let mut pixel: ComRef<IDirect3DPixelShader9> = ComRef::null();
            if failed(dev_get_pixel_shader(dev, pixel.out_ptr())) {
                return None;
            }
            let shader = find_shader_fast(pixel.as_ptr() as *mut IUnknown, true)?;
            let candidate_ps = shader.hash == 0xEF27_8C5B_532B_80E4
                || shader.hash == 0xCBCE_F46B_B22A_3D94
                || (include_d331 && shader.hash == 0xC3F6_3CFF_91FC_FBAF);
            if shader.rule_stage >= 0 || shader.rule_uv >= 0 || !candidate_ps {
                return None;
            }
            let mut vs_obj: ComRef<IDirect3DVertexShader9> = ComRef::null();
            if failed(dev_get_vertex_shader(dev, vs_obj.out_ptr())) {
                return None;
            }
            let vertex = find_shader_fast(vs_obj.as_ptr() as *mut IUnknown, false)?;
            if !is_captured_zfill_pair_ex(shader.hash, vertex.hash, include_d331) {
                return None;
            }
            Some((shader, vertex))
        }))
        .ok()
        .flatten();

        let Some((shader, vertex)) = matched else {
            return DepthDecision::None;
        };

        // V57: In Smart 360° (mode=4), skip redundant zfill prepasses when no game occlusion
        // query is active: (1) placed objects strictly behind or far outside the main screen
        // frustum, and (2) small non-occluder clutter meshes (<= depth_min_primitives).
        // Large on-screen occluders (>96 tris), world-space chunks, and capture/query frames
        // stay untouched so D24S8 depth, soft effects, and occlusion queries remain accurate.
        // V59: Never skip zfill inside interiors (when `has_fresh_skydome_sample()` is false, e.g., Morgue)
        // or on large road/terrain/building occluders (`primitive_count >= 512`), preventing
        // flickering roads, horizon blocks, and interior lighting anchors.
        if writes_rgb
            && smart360_offscreen_depth_skip_active()
            && !CAPTURE_ACTIVE.load(Ordering::Relaxed)
            && current_depth_query_state() == DepthQueryState::Idle
            && has_fresh_skydome_sample()
            && draw.primitive_count < 512
        {
            let wvp_reg = if vertex.wvp_register >= 0 {
                Some(vertex.wvp_register as u32)
            } else if is_d331_zfill_pair(shader.hash, vertex.hash)
                || (shader.hash == 0xEF27_8C5B_532B_80E4 && vertex.hash == 0x8B5F_0F54_DF02_2C14)
            {
                Some(0)
            } else {
                None
            };
            if let (Some(reg), Some(main_vp)) = (wvp_reg, current_main_camera_vp()) {
                let mut wvp = D3DMATRIX::default();
                if succeeded(dev_get_vertex_shader_constant_f(
                    dev,
                    reg,
                    wvp.m[0].as_mut_ptr(),
                    4,
                )) && is_zfill_wvp_offscreen(&wvp.m, &main_vp.m)
                {
                    self.ps = shader.hash;
                    self.vs = vertex.hash;
                    record_depth_offscreen_skipped(draw.primitive_count);
                    return DepthDecision::Skip;
                }
            }
            let min_prims = smart360_depth_min_primitives();
            if min_prims > 0 && draw.primitive_count <= min_prims {
                self.ps = shader.hash;
                self.vs = vertex.hash;
                record_depth_small_skipped(draw.primitive_count);
                return DepthDecision::Skip;
            }
        }

        // A masked draw already goes through the fork's native color-write test.
        // Starting our own query here would turn ignored RTX draws into raster work.
        if writes_rgb {
            if !begin_depth_color(dev, draw.primitive_count, &mut self.query, true) {
                return DepthDecision::None;
            }
            HOT_DEPTH_CAMERA_SKIPS.fetch_add(1, Ordering::Relaxed);
            HOT_FRAME_WORLD.fetch_add(1, Ordering::Relaxed);
            if PROFILE_DEPTH_BATCHES.load(Ordering::Relaxed) {
                HOT_PROFILE_DEPTH_DRAWS.fetch_add(1, Ordering::Relaxed);
            }
        } else {
            end_depth_batch();
            HOT_MASKED_DEPTH_FORWARDS.fetch_add(1, Ordering::Relaxed);
        }
        self.ps = shader.hash;
        self.vs = vertex.hash;

        if CAPTURE_ACTIVE.load(Ordering::Relaxed) {
            let mut textures: [ComRef<IDirect3DBaseTexture9>; 16] = Default::default();
            for slot in 0..16 {
                dev_get_texture(dev, slot as u32, textures[slot].out_ptr());
            }
            let res = catch_unwind(AssertUnwindSafe(|| {
                with_state(|st| {
                    capture_draw(
                        st,
                        dev,
                        shader,
                        Some(vertex),
                        &textures,
                        draw,
                        -1,
                        writes_rgb,
                        if writes_rgb {
                            RasterPass::Depth
                        } else {
                            RasterPass::None
                        },
                    );
                });
            }));
            if res.is_err() {
                log_msg!("[V52-DEPTH] diagnostic sample unavailable\n");
            }
        }
        DepthDecision::Submit
    }

    pub unsafe fn trace(&self, dev: *mut IDirect3DDevice9, writes_rgb: bool) {
        if !CAPTURE_ACTIVE.load(Ordering::Relaxed) {
            return;
        }
        with_state(|st| {
            let age = st.frame.wrapping_sub(st.capture_start_frame);
            if (age == 15 || age == 90) && st.submission_count < 8192 {
                let frame = st.frame;
                let seq = st.submission_count;
                if let Some(ref mut f) = st.submission_file {
                    st.submission_count += 1;
                    trace_submission(f, dev, frame, seq, self.ps, self.vs, writes_rgb);
                }
            }
        });
    }
}

impl Drop for DepthColorDraw {
    fn drop(&mut self) {
        if !self.query.is_null() {
            unsafe {
                query_issue(self.query, D3DISSUE_END);
                com_release(self.query);
            }
            self.query = std::ptr::null_mut();
        }
    }
}

struct PendingStaticFfpEval {
    bypass_on: bool,
    dump_active: bool,
    cur_frame: u32,
    ps_hash: u64,
    vs_hash: u64,
    donor: i32,
    tex_type: u32,
    z_enable_val: DWORD,
    z_write_val: DWORD,
    z_func_val: DWORD,
    cull_mode_val: DWORD,
    alpha_blend_enabled: bool,
    non_scene_camera: bool,
    sky_or_backdrop: bool,
    uv_applied: bool,
    eff_tci: u8,
    orig_vs: ComRef<IDirect3DVertexShader9>,
    orig_ps: ComRef<IDirect3DPixelShader9>,
}

pub struct MaterialDrawScope {
    single_texture: SingleTextureScope<*mut IDirect3DDevice9>,
    coordinates: TextureCoordinatesScope<*mut IDirect3DDevice9>,
    trace_ps: u64,
    trace_vs: u64,
    trace_world: bool,
    skip_draw: bool,
    query_replay_eligible: bool,
    smoke: Option<Box<SmokeDraw>>,
    window_glow: Option<Box<WindowGlowDraw>>,
    facade_glow: Option<Box<FacadeGlowDraw>>,
    particle_blend: Option<Box<ParticleBlendDraw>>,
    sprite_depth_changed: bool,
    sprite_z_enable: DWORD,
    sprite_z_func: DWORD,
    sprite_blend_changed: bool,
    sprite_source_blend: DWORD,
    effect_factor_changed: bool,
    effect_stage1_changed: bool,
    effect_factor: DWORD,
    effect_stage1: [DWORD; 6],
    effect_lighting: DWORD,
    effect_lighting_changed: bool,
    relocated_sampler: bool,
    sprite_stages_changed: bool,
    texture15_changed: bool,
    sampler15_writes: u16,
    sprite_stage0_writes: u32,
    original_texture15: *mut IDirect3DBaseTexture9,
    sampler15_values: [DWORD; 11],
    original_sprite_stages: [DWORD; 6],
    device: *mut IDirect3DDevice9,
    raster_query: *mut IDirect3DQuery9,
    original_vs: *mut IDirect3DVertexShader9,
    original_ps: *mut IDirect3DPixelShader9,
    shaders_changed: bool,
    opacity_changed: bool,
    original_alpha_test: DWORD,
    original_alpha_blend: DWORD,
    original_texture: *mut IDirect3DBaseTexture9,
    texture_changed: bool,
    sampler_changed: [bool; 11],
    sampler_values: [DWORD; 11],
    tint_changed: bool,
    original_tint: DWORD,
    original_tint_stages: [DWORD; 3],
    // V60 Stage 0: D3D9 FFP Static Bypass saved stage, lighting, decl/FVF & coordinate states
    ffp_bypass_applied: bool,
    ffp_stage0_saved: [DWORD; 6],
    ffp_stage0_writes: u8,
    ffp_stage1_saved: [DWORD; 2],
    ffp_stage1_writes: u8,
    ffp_lighting_saved: DWORD,
    ffp_lighting_changed: bool,
    ffp_colorvertex_saved: DWORD,
    ffp_colorvertex_changed: bool,
    ffp_coords_applied_here: bool,
    ffp_orig_decl: *mut IDirect3DVertexDeclaration9,
    ffp_orig_fvf: DWORD,
    ffp_decl_changed: bool,
    ffp_pending: Option<PendingStaticFfpEval>,
    // Resolved diffuse/albedo texture pointer for street lamp profile matching (valid for scope lifetime).
    albedo_texture: *mut IDirect3DBaseTexture9,
}

impl MaterialDrawScope {
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn new(
        dev: *mut IDirect3DDevice9,
        world: bool,
        non_scene_camera: bool,
        draw: &DrawCallInfo,
        target_format: D3DFORMAT,
        camera_shader: *mut IDirect3DVertexShader9,
        world_pos: Option<[f32; 3]>,
    ) -> Self {
        let mut scope = Self {
            single_texture: SingleTextureScope::new(dev),
            coordinates: TextureCoordinatesScope::new(dev),
            trace_ps: 0,
            trace_vs: 0,
            trace_world: world,
            skip_draw: false,
            query_replay_eligible: false,
            smoke: None,
            window_glow: None,
            facade_glow: None,
            particle_blend: None,
            sprite_depth_changed: false,
            sprite_z_enable: 0,
            sprite_z_func: 0,
            sprite_blend_changed: false,
            sprite_source_blend: 0,
            effect_factor_changed: false,
            effect_stage1_changed: false,
            effect_factor: 0,
            effect_stage1: [0; 6],
            effect_lighting: 0,
            effect_lighting_changed: false,
            relocated_sampler: false,
            sprite_stages_changed: false,
            texture15_changed: false,
            sampler15_writes: 0,
            sprite_stage0_writes: 0,
            original_texture15: std::ptr::null_mut(),
            sampler15_values: [0; 11],
            original_sprite_stages: [0; 6],
            device: dev,
            raster_query: std::ptr::null_mut(),
            original_vs: std::ptr::null_mut(),
            original_ps: std::ptr::null_mut(),
            shaders_changed: false,
            opacity_changed: false,
            original_alpha_test: 0,
            original_alpha_blend: 0,
            original_texture: std::ptr::null_mut(),
            texture_changed: false,
            sampler_changed: [false; 11],
            sampler_values: [0; 11],
            tint_changed: false,
            original_tint: 0,
            original_tint_stages: [0; 3],
            ffp_bypass_applied: false,
            ffp_stage0_saved: [0; 6],
            ffp_stage0_writes: 0,
            ffp_stage1_saved: [0; 2],
            ffp_stage1_writes: 0,
            ffp_lighting_saved: 0,
            ffp_lighting_changed: false,
            ffp_colorvertex_saved: 0,
            ffp_colorvertex_changed: false,
            ffp_coords_applied_here: false,
            ffp_orig_decl: std::ptr::null_mut(),
            ffp_orig_fvf: 0,
            ffp_decl_changed: false,
            ffp_pending: None,
            albedo_texture: std::ptr::null_mut(),
        };
        scope.init(
            dev,
            world,
            non_scene_camera,
            draw,
            target_format,
            camera_shader,
            world_pos,
        );
        scope
    }

    #[inline]
    pub fn original_ps(&self) -> u64 {
        self.trace_ps
    }

    #[inline]
    pub fn original_vs(&self) -> u64 {
        self.trace_vs
    }

    #[inline]
    pub fn should_skip_draw(&self) -> bool {
        self.skip_draw
    }

    #[inline]
    pub fn albedo_texture(&self) -> *mut IDirect3DBaseTexture9 {
        self.albedo_texture
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn init(
        &mut self,
        dev: *mut IDirect3DDevice9,
        world: bool,
        non_scene_camera: bool,
        draw: &DrawCallInfo,
        target_format: D3DFORMAT,
        camera_shader: *mut IDirect3DVertexShader9,
        world_pos: Option<[f32; 3]>,
    ) {
        let flags = {
            let guard = STATE.read();
            let Some(st) = guard.as_ref() else {
                return;
            };
            let active = world
                || st.capture_file.is_some()
                || st.rasterize_light_passes
                || st.rasterize_soft_effects
                || st.rasterize_volume_smoke;
            if !active {
                None
            } else {
                Some((
                    st.enabled,
                    st.rasterize_depth,
                    st.fix_planar_lod,
                    st.fix_midground_alpha,
                    st.water_material,
                    st.rasterize_light_passes,
                    st.rasterize_soft_effects,
                    st.approximate_vehicle_paint,
                    st.fix_solid_vehicles,
                    st.route_soft_sprites,
                    st.fix_backdrop_color,
                    st.fix_additive_opacity,
                    st.route_window_glow,
                    st.fix_vehicle_glass,
                    st.route_facade_glow,
                    st.capture_fire_vertex_color,
                    st.capture_sprite_vertex_color,
                    st.isolate_particle_textures,
                    st.route_direct_sprites,
                    st.rasterize_volume_smoke,
                    st.capture_volume_smoke,
                    st.capture_baked_bus,
                    st.capture_premultiplied_atlas,
                    st.split_particle_blend,
                    st.frame,
                    st.capture_start_frame,
                ))
            }
        };
        if world {
            HOT_FRAME_WORLD.fetch_add(1, Ordering::Relaxed);
        }
        let Some((
            enabled,
            rasterize_depth,
            fix_planar_lod,
            fix_midground_alpha,
            water_material,
            rasterize_light_passes,
            rasterize_soft_effects,
            approximate_vehicle_paint,
            fix_solid_vehicles,
            route_soft_sprites,
            fix_backdrop_color,
            fix_additive_opacity,
            route_window_glow,
            fix_vehicle_glass,
            route_facade_glow,
            capture_fire_vertex_color,
            capture_sprite_vertex_color,
            isolate_particle_textures,
            route_direct_sprites,
            rasterize_volume_smoke,
            capture_volume_smoke,
            capture_baked_bus,
            capture_premultiplied_atlas,
            split_particle_blend,
            cur_frame,
            capture_start_frame,
        )) = flags
        else {
            return;
        };

        let mut ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
        let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        if failed(dev_get_pixel_shader(dev, ps.out_ptr())) || ps.is_null() {
            return; // preserve native fixed-function materials
        }
        if !camera_shader.is_null() {
            com_add_ref(camera_shader);
            vs = ComRef::from_raw(camera_shader);
        } else {
            dev_get_vertex_shader(dev, vs.out_ptr());
        }

        let Some(shader) = find_shader_fast(ps.as_ptr() as *mut IUnknown, true) else {
            return;
        };
        let vertex = find_shader_fast(vs.as_ptr() as *mut IUnknown, false);
        let probe = if is_probed_ps(shader.hash) {
            with_state(|st| st.probe_material(shader.hash, world))
        } else {
            None
        };
        let vs_hash = vertex.map_or(0, |v| v.hash);
        self.trace_ps = shader.hash;
        self.trace_vs = vs_hash;

        // V59: Early `[Particles]` skip BEFORE `MaterialDrawScope` work, `VertexRangeGuard`,
        // `SmokeDraw`, `ParticleAtlas`, and `V33-QUERY` replay. Never affects window glow / facades.
        if world && vertex.is_some() && !CAPTURE_ACTIVE.load(Ordering::Relaxed) {
            let p_cat = classify_particle_pair(shader.hash, vs_hash);
            if p_cat != ParticleCategory::None {
                let p_cfg = particles_config();
                let cam_eye = current_main_camera_eye_forward().map(|(e, _)| e);
                let kept_now = FRAME_PARTICLES_KEPT.load(Ordering::Relaxed);
                match evaluate_particle_draw(p_cat, world_pos, cam_eye, kept_now, &p_cfg) {
                    ParticleSkipReason::Keep => {
                        FRAME_PARTICLES_KEPT.fetch_add(1, Ordering::Relaxed);
                        PARTICLES_KEPT_TOTAL.fetch_add(1, Ordering::Relaxed);
                    }
                    ParticleSkipReason::DisabledCategory => {
                        PARTICLES_SKIPPED_DISABLED.fetch_add(1, Ordering::Relaxed);
                        self.skip_draw = true;
                        return;
                    }
                    ParticleSkipReason::OverDistance => {
                        PARTICLES_SKIPPED_DISTANCE.fetch_add(1, Ordering::Relaxed);
                        self.skip_draw = true;
                        return;
                    }
                    ParticleSkipReason::OverFrameBudget => {
                        PARTICLES_SKIPPED_BUDGET.fetch_add(1, Ordering::Relaxed);
                        self.skip_draw = true;
                        return;
                    }
                }
            }
        }

        // The full-size FP16 target receives a depth value, never the tree's albedo.
        if enabled
            && world
            && rasterize_depth
            && target_format == D3DFMT_A16B16G16R16F
            && vertex.is_some()
            && is_captured_zfill_pair_ex(shader.hash, vs_hash, depth_pass_optimization_active())
            && shader.rule_stage < 0
            && shader.rule_uv < 0
            && render_optimizations_enabled()
        {
            if begin_depth_color(dev, draw.primitive_count, &mut self.raster_query, false) {
                if CAPTURE_ACTIVE.load(Ordering::Relaxed) {
                    let mut originals: [ComRef<IDirect3DBaseTexture9>; 16] = Default::default();
                    for s in 0..16 {
                        dev_get_texture(dev, s as u32, originals[s].out_ptr());
                    }
                    let res = catch_unwind(AssertUnwindSafe(|| {
                        with_state(|st| {
                            capture_draw(
                                st,
                                dev,
                                shader,
                                vertex,
                                &originals,
                                draw,
                                -1,
                                world,
                                RasterPass::Depth,
                            );
                        });
                    }));
                    if res.is_err() {
                        log_msg!("[V45-PASSES] depth diagnostic unavailable\n");
                    }
                }
                return;
            }
        }

        if enabled
            && world
            && route_window_glow
            && route_facade_glow
            && shader.rule_stage < 0
            && shader.rule_uv < 0
            && vertex.is_some()
            && is_facade_glow_pair(shader.hash, vs_hash)
        {
            let is_lod = shader.hash == 0x60F8_D280_1374_E3BB;
            let is_horizon = shader.hash == 0x8F29_7D90_5593_7476;
            // Horizon backdrop ring (`8F29`) uses identity world matrix (`world_pos = 0,0,0`)
            // spanning 360° around Manhattan — never rear-cull it by origin position.
            let cull_rear = !is_horizon
                && !CAPTURE_ACTIVE.load(Ordering::Relaxed)
                && smart360_emissive_lod_active()
                && world_pos
                    .zip(current_main_camera_eye_forward())
                    .is_some_and(|(pos, (eye, fwd))| {
                        should_cull_rear_emissive(pos, eye, fwd, is_lod, &smart360_config_snapshot())
                    });
            if cull_rear {
                record_rear_lod_culled(is_lod);
            } else {
                let mut fg = Box::new(FacadeGlowDraw::new(dev));
                let age = cur_frame.wrapping_sub(capture_start_frame);
                let prepared = if CAPTURE_ACTIVE.load(Ordering::Relaxed) && (age == 15 || age == 90)
                {
                    with_state(|st| {
                        let diag = st.capture_file.as_mut().map(|f| f as &mut dyn Write);
                        fg.prepare(
                            shader.hash,
                            vs_hash,
                            cur_frame,
                            diag,
                            render_optimizations_enabled(),
                        )
                    })
                } else {
                    fg.prepare(
                        shader.hash,
                        vs_hash,
                        cur_frame,
                        None,
                        render_optimizations_enabled(),
                    )
                };
                if prepared {
                    self.facade_glow = Some(fg);
                }
            }
        }

        if enabled
            && world
            && route_window_glow
            && shader.rule_stage < 0
            && shader.rule_uv < 0
            && vertex.is_some()
            && is_window_glow_pair(shader.hash, vs_hash)
        {
            let samples_before = with_state(|st| st.total_samples);
            if CAPTURE_ACTIVE.load(Ordering::Relaxed) {
                let mut originals: [ComRef<IDirect3DBaseTexture9>; 16] = Default::default();
                for s in 0..16 {
                    dev_get_texture(dev, s as u32, originals[s].out_ptr());
                }
                with_state(|st| {
                    capture_draw(
                        st,
                        dev,
                        shader,
                        vertex,
                        &originals,
                        draw,
                        1,
                        world,
                        RasterPass::None,
                    );
                });
            }
            let mut wg = Box::new(WindowGlowDraw::new(dev));
            let converted = wg.apply();
            with_state(|st| {
                if st.total_samples != samples_before {
                    if let Some(ref mut f) = st.capture_file {
                        let _ = writeln!(
                            f,
                            "WINDOW_GLOW frame={} converted={}",
                            st.frame, converted as i32
                        );
                    }
                }
                if converted {
                    if let Some(p) = probe {
                        st.route_probes[p].completed += 1;
                    }
                }
            });
            if converted {
                if is_smart360_active() {
                    if let (Some(pos), Some((eye, fwd))) =
                        (world_pos, current_main_camera_eye_forward())
                    {
                        let dot_fwd = (pos[0] - eye[0]) * fwd[0]
                            + (pos[1] - eye[1]) * fwd[1]
                            + (pos[2] - eye[2]) * fwd[2];
                        if dot_fwd < 0.0 {
                            record_preserved_light();
                        }
                    }
                }
                self.query_replay_eligible = true;
                self.window_glow = Some(wg);
            }
            return;
        }

        if vertex.is_some() {
            observe_sky_sun(dev, shader.hash, vs_hash);
        }

        let backdrop_depth =
            vertex.is_some() && shader.hash == 0x479F_6E5E_0C29_C615 && vs_hash == 0xB407_56BF_74B0_9B61;
        let depth_prepass =
            world && rasterize_depth && (is_depth_color_prepass(shader.hash) || backdrop_depth);
        let mut solid_register = if enabled && world && fix_solid_vehicles && shader.rule_stage < 0 && vertex.is_some() {
            solid_vehicle_register(shader.hash, vs_hash)
        } else {
            -1
        };
        let mut glass = false;
        let mut glass_factor: DWORD = 0xffff_ffff;
        let mut solid_texture: *mut IDirect3DTexture9 = std::ptr::null_mut();
        let mut relocated_ps = shader.relocated_ps;

        if enabled
            && world
            && fix_vehicle_glass
            && shader.rule_stage < 0
            && vertex.is_some()
        {
            if let Some((color_reg, opacity_reg, lod_reg)) =
                vehicle_glass_registers(shader.hash, vs_hash)
            {
                let mut color = [0.0f32; 4];
                let mut opacity = [0.0f32; 4];
                let mut lod = [0.0f32; 4];
                let (mut packed, mut blend, mut src, mut dst, mut op) = (0u32, 0u32, 0u32, 0u32, 0u32);
                if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                    && blend != 0
                    && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                    && src == D3DBLEND_SRCALPHA
                    && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                    && dst == D3DBLEND_INVSRCALPHA
                    && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                    && op == D3DBLENDOP_ADD
                    && succeeded(dev_get_pixel_shader_constant_f(dev, color_reg, color.as_mut_ptr(), 1))
                    && succeeded(dev_get_pixel_shader_constant_f(dev, opacity_reg, opacity.as_mut_ptr(), 1))
                    && succeeded(dev_get_pixel_shader_constant_f(dev, lod_reg, lod.as_mut_ptr(), 1))
                    && pack_glass_material(&color, opacity[0], lod[0], &mut packed, &mut glass_factor)
                {
                    let (rps, stex) = with_state(|st| {
                        let rps = prepare_relocated_shader(st, dev, shader.key);
                        let stex = if !rps.is_null() {
                            prepare_solid_color_texture(st, dev, packed)
                        } else {
                            std::ptr::null_mut()
                        };
                        (rps, stex)
                    });
                    relocated_ps = rps;
                    if !stex.is_null() {
                        solid_texture = stex;
                        glass = true;
                        solid_register = color_reg as i32;
                    }
                }
            }
        }
        if solid_register >= 0 && !glass {
            let (rps, stex) = with_state(|st| {
                let rps = prepare_relocated_shader(st, dev, shader.key);
                let stex = if !rps.is_null() {
                    prepare_solid_texture(st, dev, solid_register)
                } else {
                    std::ptr::null_mut()
                };
                (rps, stex)
            });
            relocated_ps = rps;
            solid_texture = stex;
            if solid_texture.is_null() {
                solid_register = -1;
            }
        }

        let mut baked_paint: *mut IDirect3DTexture9 = std::ptr::null_mut();
        let mut paint_factor: DWORD = 0xffff_ffff;
        if enabled
            && world
            && approximate_vehicle_paint
            && vertex.is_some()
            && shader.rule_stage < 0
            && baked_vehicle_paint_register(shader.hash, vs_hash) >= 0
        {
            let rps = with_state(|st| prepare_relocated_shader(st, dev, shader.key));
            relocated_ps = rps;
            if !rps.is_null() {
                baked_paint = prepare_vehicle_paint(
                    dev,
                    shader.hash,
                    vs_hash,
                    cur_frame,
                    Some(&mut paint_factor),
                );
            }
        }
        if !baked_paint.is_null() {
            if let Some(p) = probe {
                with_state(|st| st.route_probes[p].paint += 1);
            }
        }

        let bus_body = shader.hash == 0xAD1D_07A9_D5D1_4821
            && vertex.is_some()
            && vs_hash == 0xC542_56E3_77F1_8198;
        if CAPTURE_ACTIVE.load(Ordering::Relaxed) && !baked_paint.is_null() {
            with_state(|st| {
                let generated_limit = if bus_body { 4 } else { 2 };
                let texture_limit = if bus_body {
                    st.max_managed_dumps
                } else {
                    st.max_managed_dumps.saturating_sub(10)
                };
                let baked_base = baked_paint as *mut IDirect3DBaseTexture9;
                if st.generated_dumps < generated_limit
                    && st.dump_attempts < texture_limit
                    && st.dumps_this_frame == 0
                    && !st.dumped_textures.contains(&baked_base)
                {
                    com_add_ref(baked_base);
                    st.dumped_textures.push(baked_base);
                    st.generated_dumps += 1;
                    st.dump_attempts += 1;
                    st.dumps_this_frame += 1;
                    let name = format!("baked_{}.dds", hex64(baked_paint as usize as u64));
                    let full = format!("{}\\{}", st.capture_dir, name);
                    let hr = CString::new(full.as_str())
                        .map(|c| {
                            D3DXSaveTextureToFileA(
                                c.as_ptr(),
                                D3DXIFF_DDS,
                                baked_base,
                                std::ptr::null(),
                            )
                        })
                        .unwrap_or(-1);
                    if let Some(ref mut f) = st.capture_file {
                        let _ = writeln!(
                            f,
                            "BAKED_MATERIAL ps={:016X} file={name} hr={:08X}",
                            shader.hash, hr as u32
                        );
                    }
                }
            });
        }

        let mut direct_sprite = false;
        let mut volume_smoke = false;
        if vertex.is_some()
            && shader.rule_stage < 0
            && ((route_direct_sprites && world && is_direct_sprite_pair(shader.hash, vs_hash))
                || ((rasterize_volume_smoke || capture_volume_smoke)
                    && is_volume_smoke_pair(shader.hash, vs_hash)))
        {
            let (mut blend, mut src, mut dst, mut op, mut zwrite) = (0u32, 0u32, 0u32, 0u32, 0u32);
            if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                && succeeded(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut zwrite))
                && blend != 0
                && zwrite == 0
                && op == D3DBLENDOP_ADD
                && (src == D3DBLEND_ONE || src == D3DBLEND_SRCALPHA)
                && (dst == D3DBLEND_ONE || dst == D3DBLEND_INVSRCALPHA)
            {
                direct_sprite =
                    enabled && world && route_direct_sprites && is_direct_sprite_pair(shader.hash, vs_hash);
                volume_smoke = is_volume_smoke_pair(shader.hash, vs_hash);
            }
        }

        // V57: In Smart 360° (mode=4), prohibit heavy translucent particle/smoke conversion
        // deep behind the camera (never culls front/side arcs, <=25 m bubble, or window glow).
        let is_rear_particle_culled = world
            && !CAPTURE_ACTIVE.load(Ordering::Relaxed)
            && smart360_cull_rear_particles_active()
            && world_pos
                .zip(current_main_camera_eye_forward())
                .is_some_and(|(pos, (eye, fwd))| {
                    should_cull_rear_particle(pos, eye, fwd, &smart360_config_snapshot())
                });
        if volume_smoke && is_rear_particle_culled {
            record_rear_smoke_culled();
            record_rear_particle_culled();
            self.skip_draw = true;
            return;
        }
        if direct_sprite && is_rear_particle_culled {
            record_rear_particle_culled();
            self.skip_draw = true;
            return;
        }

        let mut soft_sprite = false;
        let mut window_glow = false;
        let mut rgb_only_sprite = false;
        if enabled
            && world
            && route_soft_sprites
            && shader.rule_stage < 0
            && vertex.is_some()
            && (is_soft_sprite_pair(shader.hash, vs_hash)
                || (route_window_glow && is_window_glow_pair(shader.hash, vs_hash)))
        {
            let (mut blend, mut src, mut dst, mut op, mut zwrite) = (0u32, 0u32, 0u32, 0u32, 0u32);
            if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                && succeeded(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut zwrite))
                && is_soft_sprite_blend(blend, src, dst, op, zwrite)
            {
                if is_rear_particle_culled && is_soft_sprite_pair(shader.hash, vs_hash) {
                    record_rear_particle_culled();
                    self.skip_draw = true;
                    return;
                }
                let rps = with_state(|st| prepare_relocated_shader(st, dev, shader.key));
                relocated_ps = rps;
                soft_sprite = !rps.is_null();
            }
            window_glow =
                soft_sprite && route_window_glow && is_window_glow_pair(shader.hash, vs_hash) && dst == D3DBLEND_ONE;
            if is_window_glow_pair(shader.hash, vs_hash) && !window_glow {
                soft_sprite = false;
            }
            rgb_only_sprite = soft_sprite
                && fix_additive_opacity
                && dst == D3DBLEND_ONE
                && is_rgb_only_additive_pair(shader.hash, vs_hash);
        }

        let mut fire_vs: *mut IDirect3DVertexShader9 = std::ptr::null_mut();
        let mut captured_sprite = CapturedSprite::None;
        if capture_sprite_vertex_color
            && (soft_sprite || direct_sprite)
            && vertex.is_some()
            && shader.rule_uv < 0
        {
            let (mut blend, mut src, mut dst, mut op, mut zwrite) = (0u32, 0u32, 0u32, 0u32, 0u32);
            if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                && succeeded(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut zwrite))
            {
                captured_sprite =
                    vertex_captured_sprite(shader.hash, vs_hash, blend, src, dst, op, zwrite);
            }
            if captured_sprite == CapturedSprite::RgbAdditive && !fix_additive_opacity {
                captured_sprite = CapturedSprite::None;
            }
        }
        if soft_sprite
            && rgb_only_sprite
            && capture_fire_vertex_color
            && vertex.is_some()
            && shader.rule_uv < 0
        {
            let (mut blend, mut src, mut dst, mut op, mut zwrite) = (0u32, 0u32, 0u32, 0u32, 0u32);
            if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                && succeeded(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut zwrite))
                && is_vertex_captured_fire(shader.hash, vs_hash, blend, src, dst, op, zwrite)
            {
                fire_vs = with_state(|st| prepare_fire_vertex(st, dev, vertex.unwrap().key));
            }
        }
        let capture_fire = !fire_vs.is_null();

        if direct_sprite && fix_additive_opacity && is_rgb_only_additive_pair(shader.hash, vs_hash) {
            let (mut src, mut dst) = (0u32, 0u32);
            rgb_only_sprite = succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                && src == D3DBLEND_ONE
                && dst == D3DBLEND_ONE;
        }

        let mut raster_pass = if depth_prepass {
            RasterPass::Depth
        } else {
            RasterPass::None
        };
        if is_additive_pass_candidate(shader.hash)
            && (rasterize_light_passes || rasterize_soft_effects)
        {
            let v_snap = if let Some(v) = vertex {
                Some(v)
            } else {
                if vs.is_null() {
                    dev_get_vertex_shader(dev, vs.out_ptr());
                }
                with_state(|st| find_shader(st, vs.as_ptr() as *mut IUnknown, false))
            };
            let (mut blend, mut src, mut dst, mut op, mut zwrite) = (0u32, 0u32, 0u32, 0u32, 0u32);
            if let Some(v) = v_snap {
                if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                    && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                    && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                    && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                    && succeeded(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut zwrite))
                {
                    let candidate =
                        verified_additive_pass(shader.hash, v.hash, blend, src, dst, op, zwrite);
                    if (candidate == RasterPass::AdditiveLight && rasterize_light_passes)
                        || (candidate == RasterPass::SoftEffect && rasterize_soft_effects)
                    {
                        raster_pass = candidate;
                    }
                }
            }
        }

        if volume_smoke
            && enabled
            && world
            && capture_volume_smoke
            && shader.rule_stage < 0
            && shader.rule_uv < 0
        {
            let smoke_samples_before = with_state(|st| st.total_samples);
            if CAPTURE_ACTIVE.load(Ordering::Relaxed) {
                let mut originals: [ComRef<IDirect3DBaseTexture9>; 16] = Default::default();
                for s in 0..16 {
                    dev_get_texture(dev, s as u32, originals[s].out_ptr());
                }
                with_state(|st| {
                    capture_draw(
                        st,
                        dev,
                        shader,
                        vertex,
                        &originals,
                        draw,
                        -1,
                        world,
                        RasterPass::None,
                    );
                });
            }
            let mut sm = Box::new(SmokeDraw::new(dev));
            let applied = sm.apply();
            with_state(|st| {
                if st.total_samples != smoke_samples_before {
                    if let Some(ref mut f) = st.capture_file {
                        let _ = writeln!(
                            f,
                            "VOLUME_SMOKE frame={} applied={}",
                            st.frame, applied as i32
                        );
                    }
                }
                if applied {
                    if let Some(p) = probe {
                        st.route_probes[p].completed += 1;
                    }
                }
            });
            if applied {
                self.query_replay_eligible = true;
                if isolate_particle_textures {
                    self.single_texture.apply();
                }
                self.smoke = Some(sm);
                return;
            }
            drop(sm); // restore before forwarding to old raster path
        }

        if volume_smoke && rasterize_volume_smoke {
            raster_pass = RasterPass::SoftEffect;
        }
        if soft_sprite && raster_pass == RasterPass::SoftEffect {
            raster_pass = RasterPass::None;
        }
        let capturing = CAPTURE_ACTIVE.load(Ordering::Relaxed);
        if !capturing && raster_pass != RasterPass::None {
            if raster_pass == RasterPass::AdditiveLight && should_suppress_native_additive_light_pass()
            {
                self.skip_draw = true;
                record_suppressed_additive_pass();
                return;
            }
            if let Some(p) = probe {
                with_state(|st| st.route_probes[p].raster += 1);
            }
            self.begin_raster_prepass(raster_pass);
            return;
        }
        if !world && !capturing {
            return;
        }

        let verified_stage = verified_albedo_sampler(shader.hash);
        let water = water_material && vertex.is_some() && is_water_material_pair(shader.hash, vs_hash);
        let mut water_identity: *mut IDirect3DTexture9 = std::ptr::null_mut();
        if enabled && world && water && shader.rule_stage < 0 {
            let (rps, wk) = with_state(|st| {
                let rps = prepare_relocated_shader(st, dev, shader.key);
                if rps.is_null() {
                    return (std::ptr::null_mut(), std::ptr::null_mut());
                }
                if !st.water_key_attempted {
                    st.water_key_attempted = true;
                    let path = format!(
                        "{}rtx-remix\\mods\\prototype_rtx_water\\assets\\water_material_key.dds",
                        st.base_dir
                    );
                    let hr = CString::new(path.as_str())
                        .map(|c| {
                            D3DXCreateTextureFromFileExA(
                                dev,
                                c.as_ptr(),
                                D3DX_DEFAULT,
                                D3DX_DEFAULT,
                                D3DX_FROM_FILE,
                                0,
                                D3DFMT_FROM_FILE,
                                D3DPOOL_MANAGED,
                                D3DX_FILTER_NONE,
                                D3DX_FILTER_NONE,
                                0,
                                std::ptr::null_mut(),
                                std::ptr::null_mut(),
                                &mut st.water_key,
                            )
                        })
                        .unwrap_or(-1);
                    log_msg!(
                        "[V24-WATER] canonical material key hr={:08X} loaded={}\n",
                        hr as u32,
                        (!st.water_key.is_null()) as i32
                    );
                }
                (rps, st.water_key)
            });
            relocated_ps = rps;
            water_identity = wk;
        }

        let stage_rule = if shader.rule_stage >= 0 {
            shader.rule_stage
        } else if solid_register >= 0 || direct_sprite {
            0
        } else if soft_sprite {
            1
        } else if water {
            3
        } else if verified_stage >= 0 {
            verified_stage
        } else {
            shader.albedo_sampler
        };

        if !capturing && choose_material_sampler(enabled, stage_rule, false, 0, 0xffff) < 0 {
            HOT_FRAME_UNMAPPED.fetch_add(1, Ordering::Relaxed);
            return;
        }

        let mut textures: [ComRef<IDirect3DBaseTexture9>; 16] = Default::default();
        let mut eligible: u16 = 0;
        for stage in 0..16usize {
            if !capturing && stage_rule != stage as i32 {
                continue;
            }
            if succeeded(dev_get_texture(dev, stage as u32, textures[stage].out_ptr()))
                && color_texture(textures[stage].as_ptr())
            {
                eligible |= 1u16 << stage;
            }
        }
        if solid_register >= 0 {
            eligible |= 1;
        }
        let donor = choose_material_sampler(enabled && world, stage_rule, false, 0, eligible);
        let samples_before = if capturing {
            with_state(|st| st.total_samples)
        } else {
            0
        };
        if capturing {
            if vs.is_null() {
                dev_get_vertex_shader(dev, vs.out_ptr());
            }
            with_state(|st| {
                let v = find_shader(st, vs.as_ptr() as *mut IUnknown, false);
                capture_draw(st, dev, shader, v, &textures, draw, donor, world, raster_pass);
            });
        }
        if raster_pass != RasterPass::None {
            if raster_pass == RasterPass::AdditiveLight && should_suppress_native_additive_light_pass()
            {
                self.skip_draw = true;
                record_suppressed_additive_pass();
                return;
            }
            if let Some(p) = probe {
                with_state(|st| st.route_probes[p].raster += 1);
            }
            self.begin_raster_prepass(raster_pass);
            return;
        }
        if donor < 0 {
            if world {
                with_state(|st| st.frame_unmapped += 1);
            }
            return;
        }
        if (donor as usize) < textures.len() {
            self.albedo_texture = textures[donor as usize].as_ptr();
        }
        if let Some(p) = probe {
            with_state(|st| st.route_probes[p].donor += 1);
        }

        let mut uv_rule = shader.rule_uv;
        if vs.is_null() {
            dev_get_vertex_shader(dev, vs.out_ptr());
        }
        let (planar_vs, planar_ps) = if fix_planar_lod && shader.rule_uv < 0 {
            if let Some(v) = vertex {
                with_state(|st| prepare_planar_pair(st, dev, shader.key, v.key))
            } else {
                (std::ptr::null_mut(), std::ptr::null_mut())
            }
        } else {
            (std::ptr::null_mut(), std::ptr::null_mut())
        };
        let planar = !planar_vs.is_null() && !planar_ps.is_null();

        let split_atlas = split_particle_blend
            && captured_sprite == CapturedSprite::AtlasFirstFrame
            && shader.hash == 0xDC2F_77B9_2AA0_81C8
            && vertex.is_some()
            && vs_hash == 0x69EC_92AC_E408_E2FA
            && shader.rule_stage < 0
            && shader.rule_uv < 0;
        let residual_vs = if split_atlas {
            with_state(|st| prepare_residual_vs(st, dev, vertex.unwrap().key))
        } else {
            std::ptr::null_mut()
        };

        if vertex.is_some() && is_midground_pair(shader.hash, vs_hash) {
            with_state(|st| st.frame_midground += 1);
            let mut alpha = [0.0f32; 4];
            if succeeded(dev_get_pixel_shader_constant_f(dev, 13, alpha.as_mut_ptr(), 1)) {
                if !is_opaque_midground(shader.hash, vs_hash, alpha[0]) {
                    with_state(|st| st.frame_fading_midground += 1);
                } else if fix_midground_alpha
                    && succeeded(dev_get_render_state(
                        dev,
                        D3DRS_ALPHATESTENABLE,
                        &mut self.original_alpha_test,
                    ))
                    && succeeded(dev_get_render_state(
                        dev,
                        D3DRS_ALPHABLENDENABLE,
                        &mut self.original_alpha_blend,
                    ))
                {
                    self.opacity_changed = true;
                    let test = dev_set_render_state(dev, D3DRS_ALPHATESTENABLE, 0);
                    let blend = dev_set_render_state(dev, D3DRS_ALPHABLENDENABLE, 0);
                    if succeeded(test) && succeeded(blend) {
                        with_state(|st| st.frame_opaque_midground += 1);
                    } else {
                        dev_set_render_state(dev, D3DRS_ALPHATESTENABLE, self.original_alpha_test);
                        dev_set_render_state(
                            dev,
                            D3DRS_ALPHABLENDENABLE,
                            self.original_alpha_blend,
                        );
                        self.opacity_changed = false;
                    }
                }
            }
        }

        if uv_rule < 0 && vertex.is_some() {
            uv_rule = captured_texcoord_index(shader.hash, vs_hash);
        }
        if planar || direct_sprite || !baked_paint.is_null() {
            uv_rule = 0;
        }
        if solid_register >= 0 || soft_sprite || !baked_paint.is_null() || !water_identity.is_null() {
            if !self.relocate_sampler(relocated_ps, ps.as_ptr()) {
                return;
            }
            if soft_sprite {
                uv_rule = 0;
            }
        }

        let mut premultiplied_atlas: *mut IDirect3DTexture9 = std::ptr::null_mut();
        if capture_premultiplied_atlas && captured_sprite == CapturedSprite::AtlasFirstFrame {
            let mut srgb: DWORD = 0;
            if succeeded(dev_get_sampler_state(
                dev,
                donor as u32,
                D3DSAMP_SRGBTEXTURE,
                &mut srgb,
            )) {
                premultiplied_atlas = prepare_premultiplied_atlas(
                    dev,
                    textures[donor as usize].as_ptr(),
                    cur_frame,
                    srgb != 0,
                );
            }
        }

        let mut baked_backdrop: *mut IDirect3DTexture9 = std::ptr::null_mut();
        if fix_backdrop_color
            && vertex.is_some()
            && is_backdrop_material(shader.hash, vs_hash)
            && donor == 2
            && shader.rule_stage < 0
        {
            baked_backdrop = with_state(|st| {
                prepare_backdrop_texture(st, dev, textures[2].as_ptr())
            });
        }

        if donor > 0 || solid_register >= 0 || !premultiplied_atlas.is_null() {
            let mut source_values = [0u32; 11];
            if !self.relocated_sampler && failed(dev_get_texture(dev, 0, &mut self.original_texture))
            {
                return;
            }
            let sampler_count = if donor == 0 && render_optimizations_enabled() {
                0
            } else {
                SAMPLER_STATES.len()
            };
            for i in 0..sampler_count {
                if (!self.relocated_sampler
                    && failed(dev_get_sampler_state(
                        dev,
                        0,
                        SAMPLER_STATES[i],
                        &mut self.sampler_values[i],
                    )))
                    || failed(dev_get_sampler_state(
                        dev,
                        donor as u32,
                        SAMPLER_STATES[i],
                        &mut source_values[i],
                    ))
                {
                    return;
                }
            }
            let material: *mut IDirect3DBaseTexture9 = if !premultiplied_atlas.is_null() {
                premultiplied_atlas as *mut IDirect3DBaseTexture9
            } else if !water_identity.is_null() {
                water_identity as *mut IDirect3DBaseTexture9
            } else if !baked_paint.is_null() {
                baked_paint as *mut IDirect3DBaseTexture9
            } else if solid_register >= 0 {
                solid_texture as *mut IDirect3DBaseTexture9
            } else if !baked_backdrop.is_null() {
                baked_backdrop as *mut IDirect3DBaseTexture9
            } else {
                textures[donor as usize].as_ptr()
            };
            if failed(dev_set_texture(dev, 0, material)) {
                return;
            }
            self.texture_changed = true;
            let mut avoided: u64 = 0;
            for i in 0..sampler_count {
                if source_values[i] == self.sampler_values[i] {
                    avoided += 2;
                    continue;
                }
                self.sampler_changed[i] =
                    succeeded(dev_set_sampler_state(dev, 0, SAMPLER_STATES[i], source_values[i]));
            }
            HOT_FRAME_AVOIDED_STATE.fetch_add(avoided, Ordering::Relaxed);
            HOT_FRAME_OVERRIDES.fetch_add(1, Ordering::Relaxed);
            if probe.is_some()
                || (water && donor == 3)
                || (verified_albedo_sampler(shader.hash) == 5 && donor == 5)
            {
                with_state(|st| {
                    if let Some(p) = probe {
                        st.route_probes[p].bound += 1;
                    }
                    if water && donor == 3 {
                        st.frame_water += 1;
                    }
                    if verified_albedo_sampler(shader.hash) == 5 && donor == 5 {
                        st.frame_damaged_base += 1;
                    }
                });
            }
        }

        let mut uv_applied = false;
        if (0..8).contains(&uv_rule) {
            uv_applied = self.coordinates.apply(uv_rule as DWORD, render_optimizations_enabled());
            let avoided = self.coordinates.avoided as u64;
            if avoided != 0 {
                HOT_FRAME_AVOIDED_STATE.fetch_add(avoided, Ordering::Relaxed);
            }
            if uv_applied {
                HOT_FRAME_UV.fetch_add(1, Ordering::Relaxed);
                if let Some(p) = probe {
                    with_state(|st| st.route_probes[p].uv += 1);
                }
            }
        }

        if capturing {
            with_state(|st| {
                if st.total_samples != samples_before {
                    if let Some(ref mut f) = st.capture_file {
                        let _ = writeln!(
                            f,
                            " EFFECTIVE_MATERIAL donor={donor} baked={} solid={} waterKey={} uv={uv_rule} sampler0Declared={}",
                            (!baked_paint.is_null()) as i32,
                            (solid_register >= 0) as i32,
                            (!water_identity.is_null()) as i32,
                            self.relocated_sampler as i32
                        );
                    }
                }
                if shader.hash == 0xAD1D_07A9_D5D1_4821 && st.frame % 15 == 0 {
                    if st.bus_trace_frame != st.frame {
                        st.bus_trace_frame = st.frame;
                        st.bus_trace_count = 0;
                    }
                    let trace_n = st.bus_trace_count;
                    st.bus_trace_count += 1;
                    if trace_n < 2 {
                        let mut tint = [0.0f32; 4];
                        dev_get_pixel_shader_constant_f(dev, 47, tint.as_mut_ptr(), 1);
                        let (source_hash, generated_hash) =
                            vehicle_paint_hashes(baked_paint).unwrap_or((0, 0));
                        let mut vb: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
                        let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
                        let (mut offset, mut stride) = (0u32, 0u32);
                        dev_get_stream_source(dev, 0, vb.out_ptr(), &mut offset, &mut stride);
                        dev_get_indices(dev, ib.out_ptr());
                        if let Some(ref mut f) = st.capture_file {
                            let _ = writeln!(
                                f,
                                "BUS_TRACE frame={} prim={} status={} baked={:p} base={:p} mask={:p} palette={:p} rgb={},{},{} uv={uv_rule} uvApplied={}",
                                st.frame,
                                draw.primitive_count,
                                vehicle_paint_status(),
                                baked_paint,
                                textures[1].as_ptr(),
                                textures[2].as_ptr(),
                                textures[5].as_ptr(),
                                tint[0],
                                tint[1],
                                tint[2],
                                uv_applied as i32
                            );
                            let _ = writeln!(
                                f,
                                "BUS_GEOMETRY frame={} vb={:p} ib={:p} offset={offset} stride={stride} base={} min={} vertices={} start={} sourceFNV={source_hash:016X} bakedXXH3={generated_hash:016X}",
                                st.frame,
                                vb.as_ptr(),
                                ib.as_ptr(),
                                draw.base_vertex,
                                draw.min_vertex,
                                draw.vertex_count,
                                draw.start_element
                            );
                        }
                    }
                }
            });
        }

        if !baked_paint.is_null() {
            let factor_opt = if paint_factor != 0xffff_ffff {
                Some(paint_factor)
            } else {
                None
            };
            self.apply_sprite_stages(true, false, false, factor_opt, false);
            with_state(|st| st.frame_vehicle_paint += 1);
        } else if solid_register >= 0 {
            let factor_opt = if glass { Some(glass_factor) } else { None };
            self.apply_sprite_stages(true, false, false, factor_opt, false);
            with_state(|st| st.frame_solid_vehicles += 1);
        } else if fix_backdrop_color
            && vertex.is_some()
            && is_backdrop_material(shader.hash, vs_hash)
            && donor == 2
            && shader.rule_stage < 0
        {
            with_state(|st| st.frame_backdrop += 1);
        }
        let camo_lod_reg = if enabled && world && vertex.is_some() && shader.rule_stage < 0 {
            camo_vehicle_lod_register(shader.hash, vs_hash)
        } else {
            -1
        };
        if camo_lod_reg >= 0 && !self.sprite_stages_changed {
            let (mut blend, mut src, mut dst, mut op) = (0u32, 0u32, 0u32, 0u32);
            let mut lod = [0.0f32; 4];
            if succeeded(dev_get_render_state(dev, D3DRS_ALPHABLENDENABLE, &mut blend))
                && blend != 0
                && succeeded(dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src))
                && src == D3DBLEND_SRCALPHA
                && succeeded(dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst))
                && dst == D3DBLEND_INVSRCALPHA
                && succeeded(dev_get_render_state(dev, D3DRS_BLENDOP, &mut op))
                && op == D3DBLENDOP_ADD
                && succeeded(dev_get_pixel_shader_constant_f(
                    dev,
                    camo_lod_reg as u32,
                    lod.as_mut_ptr(),
                    1,
                ))
                && lod[0].is_finite()
                && (0.0..=1.0).contains(&lod[0])
            {
                let camo_factor = 0x00ff_ffff | (((lod[0] * 255.0 + 0.5) as DWORD) << 24);
                self.apply_sprite_stages(true, true, false, Some(camo_factor), false);
            }
        }
        if soft_sprite || direct_sprite {
            self.apply_sprite_stages(
                false,
                rgb_only_sprite,
                window_glow,
                None,
                captured_sprite == CapturedSprite::TextureAlphaAdditive,
            );
            with_state(|st| st.frame_soft_sprites += 1);
        }
        if baked_paint.is_null()
            && !self.sprite_stages_changed
            && vertex.is_some()
            && baked_vehicle_paint_register(shader.hash, vs_hash) >= 0
        {
            self.apply_sprite_stages(true, false, false, None, false);
        }

        let mut fire_applied = false;
        let mut sprite_applied = false;
        let mut bus_applied = false;
        if bus_body
            && capture_baked_bus
            && !baked_paint.is_null()
            && uv_applied
            && self.sprite_stages_changed
        {
            with_state(|st| st.bus_ffp_attempted += 1);
            bus_applied = self.capture_sprite_color(ps.as_ptr(), false, false);
            if bus_applied {
                with_state(|st| st.bus_ffp_applied += 1);
            }
        }
        if captured_sprite != CapturedSprite::None && uv_applied && self.sprite_stages_changed {
            let texture_alpha = captured_sprite == CapturedSprite::TextureAlphaAdditive;
            let straight = (captured_sprite == CapturedSprite::AtlasFirstFrame
                && premultiplied_atlas.is_null())
                || texture_alpha;
            sprite_applied = self.capture_sprite_color(ps.as_ptr(), straight, texture_alpha);
            if sprite_applied {
                with_state(|st| st.sprite_captures[captured_sprite as usize] += 1);
            }
        }
        if capture_fire
            && self.texture_changed
            && uv_applied
            && self.sprite_stages_changed
            && self.effect_factor_changed
        {
            let mut ready = true;
            for i in 0..6 {
                if failed(dev_get_texture_stage_state(
                    dev,
                    1,
                    STAGE_6_TYPES[i],
                    &mut self.effect_stage1[i],
                )) {
                    ready = false;
                }
            }
            if ready {
                self.effect_stage1_changed = true;
                let disabled = succeeded(dev_set_texture_stage_state(
                    dev,
                    1,
                    D3DTSS_COLOROP,
                    D3DTOP_DISABLE,
                )) && succeeded(dev_set_texture_stage_state(
                    dev,
                    1,
                    D3DTSS_ALPHAOP,
                    D3DTOP_DISABLE,
                ));
                if disabled && succeeded(dev_set_vertex_shader(dev, fire_vs)) {
                    if succeeded(dev_set_pixel_shader(dev, std::ptr::null_mut())) {
                        self.original_vs = vs.as_ptr();
                        com_add_ref(self.original_vs);
                        fire_applied = true;
                        with_state(|st| st.fire_captures += 1);
                    } else {
                        dev_set_vertex_shader(dev, vs.as_ptr());
                    }
                }
                if !fire_applied {
                    for i in 0..6 {
                        dev_set_texture_stage_state(dev, 1, STAGE_6_TYPES[i], self.effect_stage1[i]);
                    }
                    self.effect_stage1_changed = false;
                }
            }
        }
        if let Some(p) = probe {
            with_state(|st| {
                st.route_probes[p].stages += self.sprite_stages_changed as u64;
                st.route_probes[p].completed += 1;
            });
        }

        if split_atlas
            && sprite_applied
            && !premultiplied_atlas.is_null()
            && !residual_vs.is_null()
            && !draw.user_memory
        {
            let mut pb = Box::new(ParticleBlendDraw::new(dev));
            if pb.apply(
                textures[donor as usize].as_ptr() as *mut IDirect3DTexture9,
                premultiplied_atlas,
                residual_vs,
            ) {
                self.particle_blend = Some(pb);
            }
        }

        if isolate_particle_textures && (sprite_applied || fire_applied || bus_applied) {
            self.single_texture.apply();
        }
        self.query_replay_eligible = sprite_applied || fire_applied;

        if capturing {
            with_state(|st| {
                if st.total_samples != samples_before {
                    if let Some(ref mut f) = st.capture_file {
                        let _ = writeln!(
                            f,
                            " FFP_ISOLATION enabled={} clearedMask={:02X}",
                            isolate_particle_textures as i32,
                            self.single_texture.mask()
                        );
                        let paint_st = if vertex.is_some()
                            && baked_vehicle_paint_register(shader.hash, vs_hash) >= 0
                        {
                            vehicle_paint_status()
                        } else {
                            "not-paint"
                        };
                        let _ = writeln!(
                            f,
                            " COMPAT_PATH fireVertexCapture={} paintStatus={paint_st}",
                            fire_applied as i32
                        );
                        let _ = writeln!(
                            f,
                            " SPRITE_CAPTURE mode={} applied={}",
                            captured_sprite as u32, sprite_applied as i32
                        );
                        if captured_sprite == CapturedSprite::AtlasFirstFrame {
                            let (mut src, mut dst) = (0u32, 0u32);
                            dev_get_render_state(dev, D3DRS_SRCBLEND, &mut src);
                            dev_get_render_state(dev, D3DRS_DESTBLEND, &mut dst);
                            let _ = writeln!(
                                f,
                                " ATLAS_MATERIAL premultiplied={} src={src} dst={dst}",
                                (!premultiplied_atlas.is_null()) as i32
                            );
                            let _ = writeln!(
                                f,
                                " ATLAS_SPLIT active={}",
                                self.particle_blend.is_some() as i32
                            );
                        }
                        if bus_body {
                            let _ = writeln!(f, " BUS_CAPTURE applied={}", bus_applied as i32);
                        }
                        let _ = writeln!(
                            f,
                            " EFFECTIVE_STATE textureChanged={} uvApplied={} spriteStagesApplied={} factorChanged={} stage1Changed={}",
                            self.texture_changed as i32,
                            uv_applied as i32,
                            self.sprite_stages_changed as i32,
                            self.effect_factor_changed as i32,
                            self.effect_stage1_changed as i32
                        );
                        for stage in 0..2u32 {
                            for ts_type in STAGE_6_TYPES {
                                let mut value: DWORD = 0;
                                let hr = dev_get_texture_stage_state(dev, stage, ts_type, &mut value);
                                let _ = writeln!(
                                    f,
                                    " EFFECTIVE_TSS stage={stage} id={ts_type} hr={:08X} value={value:08X}",
                                    hr as u32
                                );
                            }
                        }
                    }
                }
            });
        }

        if planar && uv_applied {
            self.original_vs = vs.as_ptr();
            com_add_ref(self.original_vs);
            self.original_ps = ps.as_ptr();
            com_add_ref(self.original_ps);
            if succeeded(dev_set_vertex_shader(dev, planar_vs)) {
                if succeeded(dev_set_pixel_shader(dev, planar_ps)) {
                    self.shaders_changed = true;
                    with_state(|st| st.frame_planar += 1);
                } else {
                    dev_set_vertex_shader(dev, self.original_vs);
                }
            }
        }

        // V60 Stage 0: D3D9 FFP Static Bypass (`[RemixApi] StaticFfpBypass`).
        // Replaces programmable VS+PS with NULL on verified opaque static geometry (including
        // 2-stream Manhattan buildings whose primary pass precedes `FacadeGlowDraw`) while
        // pinning Stage 0 COLOROP/ALPHAOP to `SELECTARG1(TEXTURE)` so Stream 1 `COLOR0` never
        // darkens or tints buildings, and Stage 1 to `DISABLE`.
        //
        // V60.1 Sky Protection: Explicitly excludes Prototype's skydome (`1559FD7C/7213F080`),
        // horizon backdrop (`8F297D90/780059C2`), non-main-camera passes (sky/clouds/backdrop),
        // non-2D textures (cubemap/volume), and sky-like depth states (`ZENABLE==0` or
        // `ZWRITEENABLE==0` with non-opaque `ZFUNC`), while preserving Prototype's `zfill`-tested
        // opaque buildings (`ZENABLE==1, ZWRITEENABLE==0, ZFUNC==EQUAL`).
        let bypass_on = static_ffp_bypass_enabled();
        let dump_active = SFFP_DUMP_ACTIVE.load(Ordering::Relaxed);
        if (bypass_on || dump_active) && world && !capturing {
            let sky_or_backdrop = is_sky_or_backdrop_material(shader.hash, vs_hash);
            let special_pass = planar
                || direct_sprite
                || soft_sprite
                || window_glow
                || volume_smoke
                || capture_fire
                || sprite_applied
                || fire_applied
                || bus_applied
                || !baked_paint.is_null()
                || solid_register >= 0
                || water
                || self.shaders_changed
                || self.relocated_sampler
                || self.sprite_stages_changed
                || self.smoke.is_some()
                || self.window_glow.is_some()
                || self.particle_blend.is_some();

            let tex_type = if donor >= 0 && !textures[donor as usize].is_null() {
                res_get_type(textures[donor as usize].as_ptr())
            } else {
                0
            };
            let non_2d_texture = tex_type != 0 && tex_type != D3DRTYPE_TEXTURE;

            let has_world_and_wvp =
                vertex.is_some_and(|v| v.world_register >= 0 && v.wvp_register >= 0);

            let mut alpha_blend_val: DWORD = 0;
            let mut z_enable_val: DWORD = D3DZB_TRUE;
            let mut z_write_val: DWORD = 1;
            let mut z_func_val: DWORD = D3DCMP_LESSEQUAL;
            let mut cull_mode_val: DWORD = 0;

            let need_rs = dump_active
                || (!sky_or_backdrop
                    && !non_scene_camera
                    && !non_2d_texture
                    && !special_pass
                    && has_world_and_wvp
                    && !vs.is_null());

            let alpha_blend_enabled = if need_rs {
                if succeeded(dev_get_render_state(
                    dev,
                    D3DRS_ALPHABLENDENABLE,
                    &mut alpha_blend_val,
                )) {
                    alpha_blend_val != 0
                } else {
                    true
                }
            } else {
                false
            };

            let sky_depth_state = if need_rs && (dump_active || !alpha_blend_enabled) {
                let ok_z = succeeded(dev_get_render_state(dev, D3DRS_ZENABLE, &mut z_enable_val))
                    && succeeded(dev_get_render_state(dev, D3DRS_ZWRITEENABLE, &mut z_write_val))
                    && succeeded(dev_get_render_state(dev, D3DRS_ZFUNC, &mut z_func_val));
                if dump_active {
                    let _ = dev_get_render_state(dev, D3DRS_CULLMODE, &mut cull_mode_val);
                }
                if ok_z {
                    is_sky_like_depth_state(z_enable_val, z_write_val, z_func_val)
                } else {
                    true
                }
            } else {
                false
            };

            let in_cooldown = is_transition_cooldown_active();
            let eff_tci = if (0..8).contains(&uv_rule) {
                uv_rule as u8
            } else {
                0u8
            };
            let excluded = is_static_ffp_vs_excluded(vs_hash);

            let pre_geom_eligible = draw.indexed
                && !draw.user_memory
                && !in_cooldown
                && !sky_or_backdrop
                && !non_scene_camera
                && !sky_depth_state
                && !non_2d_texture
                && !special_pass
                && !excluded
                && has_world_and_wvp
                && !alpha_blend_enabled
                && !vs.is_null();

            if pre_geom_eligible {
                // Defer geometry inspection & FFP bypass application until AFTER
                // `VertexRangeGuard::prepare_indexed` returns the finalized `IndexedDrawPlan`
                // so bounds checks see the final plan and `vr_guard` never overlaps `clean_ffp_decl`.
                self.ffp_pending = Some(PendingStaticFfpEval {
                    bypass_on,
                    dump_active,
                    cur_frame,
                    ps_hash: shader.hash,
                    vs_hash,
                    donor,
                    tex_type,
                    z_enable_val,
                    z_write_val,
                    z_func_val,
                    cull_mode_val,
                    alpha_blend_enabled,
                    non_scene_camera,
                    sky_or_backdrop,
                    uv_applied,
                    eff_tci,
                    orig_vs: vs,
                    orig_ps: ps,
                });
            } else {
                let cand = StaticFfpCandidate {
                    bypass_enabled: bypass_on,
                    in_cooldown,
                    world,
                    capturing,
                    indexed: draw.indexed,
                    user_memory: draw.user_memory,
                    special_pass,
                    sky_or_backdrop,
                    non_scene_camera,
                    sky_depth_state,
                    non_2d_texture,
                    vs_hash,
                    has_world_and_wvp,
                    alpha_blend_enabled,
                    texcoord_index: eff_tci,
                    decl: None,
                    invalid_stream_layout: false,
                    prim_type: draw.prim_type,
                    base_vertex: draw.base_vertex,
                    any_stream_offset_nonzero: false,
                    ib_range_verified: false,
                    any_buffer_mutated: false,
                    any_buffer_dynamic: false,
                };
                let dummy_excl = [vs_hash];
                let excl_slice: &[u64] = if excluded { &dummy_excl } else { &[] };
                let decision = evaluate_static_ffp_candidate(&cand, excl_slice);

                if dump_active {
                    record_static_ffp_sky_dump_draw(
                        cur_frame,
                        shader.hash,
                        vs_hash,
                        donor,
                        tex_type,
                        z_enable_val,
                        z_write_val,
                        z_func_val,
                        cull_mode_val,
                        alpha_blend_enabled,
                        non_scene_camera,
                        sky_or_backdrop,
                        draw.primitive_count,
                        decision,
                    );
                }

                if bypass_on {
                    record_static_ffp_reject(decision);
                }
            }
        }
    }

    /// Evaluates geometry bounds against the FINAL `IndexedDrawPlan` returned by
    /// `VertexRangeGuard::prepare_indexed` and applies `StaticFfpBypass` (`SetVertexShader(NULL)`
    /// + `SetPixelShader(NULL)` + sanitized clean FFP `VertexDeclaration`) ONLY when:
    /// - `VertexRangeGuard` did NOT override buffers/decls, alter `plan`, or fall back to
    ///   sub-slice (`slicePass`) verification, AND
    /// - all bound FFP streams, strides, declared bounds, global IB bounds, and permanent
    ///   mutation checks pass on the finalized plan.
    pub unsafe fn finalize_static_ffp_bypass(
        &mut self,
        plan: &IndexedDrawPlan,
        vr_overrode: bool,
        plan_changed: bool,
        vr_exact_verified: bool,
        vr_slice_fallback: bool,
    ) {
        let Some(p) = self.ffp_pending.take() else {
            return;
        };
        let insp = if p.bypass_on {
            inspect_bound_geometry_for_static_ffp(
                self.device,
                plan.prim_type,
                plan.base_vertex,
                plan.min_vertex,
                plan.num_vertices,
                plan.start_index,
                plan.prim_count,
                p.eff_tci,
            )
        } else {
            StaticFfpGeometryInspection::default()
        };
        let vr_clean = !vr_overrode && !plan_changed && vr_exact_verified && !vr_slice_fallback;
        let cand = StaticFfpCandidate {
            bypass_enabled: p.bypass_on,
            in_cooldown: false,
            world: true,
            capturing: false,
            indexed: true,
            user_memory: false,
            special_pass: false,
            sky_or_backdrop: false,
            non_scene_camera: false,
            sky_depth_state: false,
            non_2d_texture: false,
            vs_hash: p.vs_hash,
            has_world_and_wvp: true,
            alpha_blend_enabled: false,
            texcoord_index: p.eff_tci,
            decl: insp.decl,
            invalid_stream_layout: insp.invalid_stream_layout,
            prim_type: plan.prim_type,
            base_vertex: plan.base_vertex,
            any_stream_offset_nonzero: insp.any_stream_offset_nonzero,
            ib_range_verified: vr_clean
                && !insp.unregistered_buffer
                && insp.pinned_for_static_ffp
                && insp.ib_range_verified
                && !insp.clean_ffp_decl.is_null(),
            any_buffer_mutated: insp.any_buffer_mutated,
            any_buffer_dynamic: insp.any_buffer_dynamic,
        };
        let decision = evaluate_static_ffp_candidate(&cand, &[]);

        if p.dump_active {
            record_static_ffp_sky_dump_draw(
                p.cur_frame,
                p.ps_hash,
                p.vs_hash,
                p.donor,
                p.tex_type,
                p.z_enable_val,
                p.z_write_val,
                p.z_func_val,
                p.cull_mode_val,
                p.alpha_blend_enabled,
                p.non_scene_camera,
                p.sky_or_backdrop,
                plan.prim_count,
                decision,
            );
        }

        if p.bypass_on {
            match decision {
                StaticFfpReject::None => {
                    if self.apply_static_ffp_bypass(
                        p.orig_vs.as_ptr(),
                        p.orig_ps.as_ptr(),
                        insp.clean_ffp_decl,
                        p.uv_applied,
                        p.eff_tci as DWORD,
                    ) {
                        SFFP_BYPASSED.fetch_add(1, Ordering::Relaxed);
                        record_static_ffp_vs_hit(p.vs_hash);
                    } else {
                        record_static_ffp_reject(StaticFfpReject::UnverifiedRange);
                    }
                }
                reject => {
                    record_static_ffp_reject(reject);
                }
            }
        }
    }

    unsafe fn apply_static_ffp_bypass(
        &mut self,
        orig_vs: *mut IDirect3DVertexShader9,
        orig_ps: *mut IDirect3DPixelShader9,
        clean_ffp_decl: *mut IDirect3DVertexDeclaration9,
        uv_already_applied: bool,
        texcoord_index: DWORD,
    ) -> bool {
        if orig_vs.is_null() || orig_ps.is_null() || clean_ffp_decl.is_null() {
            return false;
        }
        const S0_TYPES: [D3DTEXTURESTAGESTATETYPE; 6] = [
            D3DTSS_COLOROP,
            D3DTSS_COLORARG1,
            D3DTSS_COLORARG2,
            D3DTSS_ALPHAOP,
            D3DTSS_ALPHAARG1,
            D3DTSS_ALPHAARG2,
        ];
        const S0_DESIRED: [DWORD; 6] = [
            D3DTOP_SELECTARG1,
            D3DTA_TEXTURE,
            D3DTA_CURRENT,
            D3DTOP_SELECTARG1,
            D3DTA_TEXTURE,
            D3DTA_CURRENT,
        ];
        const S1_TYPES: [D3DTEXTURESTAGESTATETYPE; 2] = [D3DTSS_COLOROP, D3DTSS_ALPHAOP];

        for i in 0..6 {
            if failed(dev_get_texture_stage_state(
                self.device,
                0,
                S0_TYPES[i],
                &mut self.ffp_stage0_saved[i],
            )) {
                return false;
            }
        }
        for i in 0..2 {
            if failed(dev_get_texture_stage_state(
                self.device,
                1,
                S1_TYPES[i],
                &mut self.ffp_stage1_saved[i],
            )) {
                return false;
            }
        }
        if failed(dev_get_render_state(
            self.device,
            D3DRS_LIGHTING,
            &mut self.ffp_lighting_saved,
        )) || failed(dev_get_render_state(
            self.device,
            D3DRS_COLORVERTEX,
            &mut self.ffp_colorvertex_saved,
        )) {
            return false;
        }
        let mut orig_decl: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
        let mut orig_fvf: DWORD = 0;
        if failed(dev_get_vertex_declaration(self.device, &mut orig_decl)) {
            return false;
        }
        let _ = dev_get_fvf(self.device, &mut orig_fvf);

        // Ensure TEXCOORD[texcoord_index] (e.g. Stream 1 TEXCOORD0) feeds FFP Stage 0 cleanly.
        self.ffp_coords_applied_here = false;
        if !uv_already_applied {
            if !self
                .coordinates
                .apply(texcoord_index, render_optimizations_enabled())
            {
                self.coordinates.restore();
                com_release(orig_decl);
                return false;
            }
            self.ffp_coords_applied_here = true;
        }

        let optimize = render_optimizations_enabled();
        let mut ok = true;
        for i in 0..6 {
            if optimize && self.ffp_stage0_saved[i] == S0_DESIRED[i] {
                continue;
            }
            self.ffp_stage0_writes |= 1u8 << i;
            if failed(dev_set_texture_stage_state(
                self.device,
                0,
                S0_TYPES[i],
                S0_DESIRED[i],
            )) {
                ok = false;
                break;
            }
        }
        if ok {
            for i in 0..2 {
                if optimize && self.ffp_stage1_saved[i] == D3DTOP_DISABLE {
                    continue;
                }
                self.ffp_stage1_writes |= 1u8 << i;
                if failed(dev_set_texture_stage_state(
                    self.device,
                    1,
                    S1_TYPES[i],
                    D3DTOP_DISABLE,
                )) {
                    ok = false;
                    break;
                }
            }
        }
        if ok && (!optimize || self.ffp_lighting_saved != 0) {
            if succeeded(dev_set_render_state(self.device, D3DRS_LIGHTING, 0)) {
                self.ffp_lighting_changed = true;
            } else {
                ok = false;
            }
        }
        if ok && (!optimize || self.ffp_colorvertex_saved != 0) {
            if succeeded(dev_set_render_state(self.device, D3DRS_COLORVERTEX, 0)) {
                self.ffp_colorvertex_changed = true;
            } else {
                ok = false;
            }
        }
        // Bind the sanitized FFP-only VertexDeclaration (TANGENT/BINORMAL/COLOR1+/extra TEXCOORDs stripped).
        if ok {
            if orig_decl != clean_ffp_decl {
                if succeeded(dev_set_vertex_declaration(self.device, clean_ffp_decl)) {
                    self.ffp_orig_decl = orig_decl;
                    self.ffp_orig_fvf = orig_fvf;
                    self.ffp_decl_changed = true;
                    orig_decl = std::ptr::null_mut(); // ownership transferred to self.ffp_orig_decl
                } else {
                    ok = false;
                }
            } else {
                com_release(orig_decl);
                orig_decl = std::ptr::null_mut();
            }
        }
        if ok && succeeded(dev_set_vertex_shader(self.device, std::ptr::null_mut())) {
            if succeeded(dev_set_pixel_shader(self.device, std::ptr::null_mut())) {
                self.original_vs = orig_vs;
                com_add_ref(self.original_vs);
                self.original_ps = orig_ps;
                com_add_ref(self.original_ps);
                self.shaders_changed = true;
                self.ffp_bypass_applied = true;
                return true;
            } else {
                dev_set_vertex_shader(self.device, orig_vs);
            }
        }

        // Rollback partial state on failure
        com_release(orig_decl);
        if self.ffp_decl_changed {
            if !self.ffp_orig_decl.is_null() {
                dev_set_vertex_declaration(self.device, self.ffp_orig_decl);
            } else if self.ffp_orig_fvf != 0 {
                dev_set_fvf(self.device, self.ffp_orig_fvf);
            }
            com_release(self.ffp_orig_decl);
            self.ffp_orig_decl = std::ptr::null_mut();
            self.ffp_orig_fvf = 0;
            self.ffp_decl_changed = false;
        }
        if self.ffp_coords_applied_here {
            self.coordinates.restore();
            self.ffp_coords_applied_here = false;
        }
        if self.ffp_colorvertex_changed {
            dev_set_render_state(self.device, D3DRS_COLORVERTEX, self.ffp_colorvertex_saved);
            self.ffp_colorvertex_changed = false;
        }
        if self.ffp_lighting_changed {
            dev_set_render_state(self.device, D3DRS_LIGHTING, self.ffp_lighting_saved);
            self.ffp_lighting_changed = false;
        }
        for i in 0..2 {
            if (self.ffp_stage1_writes & (1u8 << i)) != 0 {
                dev_set_texture_stage_state(self.device, 1, S1_TYPES[i], self.ffp_stage1_saved[i]);
            }
        }
        for i in 0..6 {
            if (self.ffp_stage0_writes & (1u8 << i)) != 0 {
                dev_set_texture_stage_state(self.device, 0, S0_TYPES[i], self.ffp_stage0_saved[i]);
            }
        }
        self.ffp_stage0_writes = 0;
        self.ffp_stage1_writes = 0;
        false
    }

    /// Restores 100% of D3D9 state modified by `apply_static_ffp_bypass` (VS, PS, VertexDeclaration
    /// / FVF, TextureStageState 0..1, TextureCoordinatesScope, LIGHTING, COLORVERTEX).
    unsafe fn restore_static_ffp_state(&mut self) {
        if !self.ffp_bypass_applied {
            return;
        }
        const S0_TYPES: [D3DTEXTURESTAGESTATETYPE; 6] = [
            D3DTSS_COLOROP,
            D3DTSS_COLORARG1,
            D3DTSS_COLORARG2,
            D3DTSS_ALPHAOP,
            D3DTSS_ALPHAARG1,
            D3DTSS_ALPHAARG2,
        ];
        const S1_TYPES: [D3DTEXTURESTAGESTATETYPE; 2] = [D3DTSS_COLOROP, D3DTSS_ALPHAOP];
        if self.ffp_decl_changed {
            if !self.ffp_orig_decl.is_null() {
                dev_set_vertex_declaration(self.device, self.ffp_orig_decl);
            } else if self.ffp_orig_fvf != 0 {
                dev_set_fvf(self.device, self.ffp_orig_fvf);
            }
            com_release(self.ffp_orig_decl);
            self.ffp_orig_decl = std::ptr::null_mut();
            self.ffp_orig_fvf = 0;
            self.ffp_decl_changed = false;
        }
        if self.ffp_coords_applied_here {
            self.coordinates.restore();
            self.ffp_coords_applied_here = false;
        }
        if self.ffp_colorvertex_changed {
            dev_set_render_state(self.device, D3DRS_COLORVERTEX, self.ffp_colorvertex_saved);
            self.ffp_colorvertex_changed = false;
        }
        if self.ffp_lighting_changed {
            dev_set_render_state(self.device, D3DRS_LIGHTING, self.ffp_lighting_saved);
            self.ffp_lighting_changed = false;
        }
        for i in 0..2 {
            if (self.ffp_stage1_writes & (1u8 << i)) != 0 {
                dev_set_texture_stage_state(self.device, 1, S1_TYPES[i], self.ffp_stage1_saved[i]);
            }
        }
        for i in 0..6 {
            if (self.ffp_stage0_writes & (1u8 << i)) != 0 {
                dev_set_texture_stage_state(self.device, 0, S0_TYPES[i], self.ffp_stage0_saved[i]);
            }
        }
        self.ffp_stage0_writes = 0;
        self.ffp_stage1_writes = 0;
        self.ffp_bypass_applied = false;
        if self.shaders_changed {
            dev_set_pixel_shader(self.device, self.original_ps);
            if !self.original_vs.is_null() {
                dev_set_vertex_shader(self.device, self.original_vs);
            }
            com_release(self.original_ps);
            com_release(self.original_vs);
            self.original_ps = std::ptr::null_mut();
            self.original_vs = std::ptr::null_mut();
            self.shaders_changed = false;
        }
    }

    /// Reverts an already-applied `StaticFfpBypass` (`SetVertexShader(NULL)`) back to the draw's
    /// original VS/PS + VertexDeclaration/FVF + FFP stage state BEFORE submitting
    /// `DrawIndexedPrimitive`, e.g., if `VertexRangeGuard` altered draw bounds/buffers or could
    /// not CPU-verify exact IB indices.
    pub unsafe fn revert_static_ffp_bypass(&mut self) {
        if !self.ffp_bypass_applied {
            return;
        }
        self.restore_static_ffp_state();
        let mut cur = SFFP_BYPASSED.load(Ordering::Relaxed);
        while cur > 0 {
            match SFFP_BYPASSED.compare_exchange_weak(
                cur,
                cur - 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
        record_static_ffp_reject(StaticFfpReject::UnverifiedRange);
    }

    pub unsafe fn begin_facade_glow(&mut self) -> bool {
        if self.facade_glow.is_some() && self.ffp_bypass_applied {
            // Primary static draw has already completed; restore original VertexDeclaration and
            // shaders cleanly before FacadeGlowDraw binds its overlay shader/state.
            self.restore_static_ffp_state();
        }
        let applied = self.facade_glow.as_mut().is_some_and(|fg| fg.begin());
        if CAPTURE_ACTIVE.load(Ordering::Relaxed) && self.facade_glow.is_some() {
            with_state(|st| {
                let age = st.frame.wrapping_sub(st.capture_start_frame);
                if age == 15 || age == 90 {
                    if let Some(ref mut f) = st.capture_file {
                        let _ = writeln!(
                            f,
                            "FACADE_GLOW frame={} ps={:016X} applied={}",
                            st.frame, self.trace_ps, applied as i32
                        );
                    }
                }
            });
        }
        applied
    }

    pub unsafe fn begin_particle_residual(&mut self) -> bool {
        let ok = self
            .particle_blend
            .as_mut()
            .is_some_and(|pb| pb.begin_residual());
        if !ok {
            return false;
        }
        with_state(|st| st.residual_draws += 1);
        true
    }

    pub unsafe fn record_query_draw(&self, draw: &DrawCallInfo) {
        if self.query_replay_eligible && !draw.user_memory {
            queue_particle_query_replay(
                self.device,
                draw.prim_type,
                draw.indexed,
                draw.base_vertex,
                draw.min_vertex,
                draw.vertex_count,
                draw.start_element,
                draw.primitive_count,
            );
        }
    }

    unsafe fn capture_sprite_color(
        &mut self,
        original: *mut IDirect3DPixelShader9,
        straight_blend: bool,
        depth_test: bool,
    ) -> bool {
        let mut stage1 = [0u32; 6];
        let mut source: DWORD = 0;
        if self.effect_stage1_changed {
            return false;
        }
        for i in 0..6 {
            if failed(dev_get_texture_stage_state(
                self.device,
                1,
                STAGE_6_TYPES[i],
                &mut stage1[i],
            )) {
                return false;
            }
        }
        if straight_blend && failed(dev_get_render_state(self.device, D3DRS_SRCBLEND, &mut source))
        {
            return false;
        }
        if depth_test
            && (failed(dev_get_render_state(
                self.device,
                D3DRS_ZENABLE,
                &mut self.sprite_z_enable,
            )) || failed(dev_get_render_state(
                self.device,
                D3DRS_ZFUNC,
                &mut self.sprite_z_func,
            )))
        {
            return false;
        }
        let mut ready = succeeded(dev_set_texture_stage_state(
            self.device,
            1,
            D3DTSS_COLOROP,
            D3DTOP_DISABLE,
        )) && succeeded(dev_set_texture_stage_state(
            self.device,
            1,
            D3DTSS_ALPHAOP,
            D3DTOP_DISABLE,
        ));
        if ready && straight_blend {
            ready = succeeded(dev_set_render_state(
                self.device,
                D3DRS_SRCBLEND,
                D3DBLEND_SRCALPHA,
            ));
        }
        if ready && depth_test {
            ready = succeeded(dev_set_render_state(self.device, D3DRS_ZENABLE, D3DZB_TRUE))
                && succeeded(dev_set_render_state(
                    self.device,
                    D3DRS_ZFUNC,
                    D3DCMP_LESSEQUAL,
                ));
        }
        if ready {
            ready = succeeded(dev_set_pixel_shader(self.device, std::ptr::null_mut()));
        }
        if !ready {
            for i in 0..6 {
                dev_set_texture_stage_state(self.device, 1, STAGE_6_TYPES[i], stage1[i]);
            }
            if straight_blend {
                dev_set_render_state(self.device, D3DRS_SRCBLEND, source);
            }
            if depth_test {
                dev_set_render_state(self.device, D3DRS_ZENABLE, self.sprite_z_enable);
                dev_set_render_state(self.device, D3DRS_ZFUNC, self.sprite_z_func);
            }
            return false;
        }
        if self.original_ps.is_null() {
            self.original_ps = original;
            com_add_ref(self.original_ps);
        }
        self.shaders_changed = true;
        self.effect_stage1 = stage1;
        self.effect_stage1_changed = true;
        if straight_blend {
            self.sprite_source_blend = source;
            self.sprite_blend_changed = true;
        }
        self.sprite_depth_changed = depth_test;
        true
    }

    #[allow(dead_code)]
    unsafe fn apply_vehicle_paint(&mut self, constant_register: i32, flat: bool) {
        if constant_register < 0 {
            return;
        }
        let mut color = [0.0f32; 4];
        let mut packed: DWORD = 0;
        if failed(dev_get_pixel_shader_constant_f(
            self.device,
            constant_register as u32,
            color.as_mut_ptr(),
            1,
        )) || !pack_vehicle_paint(&color, &mut packed)
        {
            return;
        }
        const TYPES: [D3DTEXTURESTAGESTATETYPE; 3] =
            [D3DTSS_COLOROP, D3DTSS_COLORARG1, D3DTSS_COLORARG2];
        if failed(dev_get_render_state(
            self.device,
            D3DRS_TEXTUREFACTOR,
            &mut self.original_tint,
        )) {
            return;
        }
        for i in 0..3 {
            if failed(dev_get_texture_stage_state(
                self.device,
                0,
                TYPES[i],
                &mut self.original_tint_stages[i],
            )) {
                return;
            }
        }
        self.tint_changed = true;
        let factor = dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, packed);
        let op = dev_set_texture_stage_state(
            self.device,
            0,
            D3DTSS_COLOROP,
            if flat { D3DTOP_SELECTARG2 } else { D3DTOP_MODULATE },
        );
        let a = dev_set_texture_stage_state(self.device, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        let b = dev_set_texture_stage_state(self.device, 0, D3DTSS_COLORARG2, D3DTA_TFACTOR);
        if succeeded(factor) && succeeded(op) && succeeded(a) && succeeded(b) {
            with_state(|st| st.frame_vehicle_paint += 1);
        } else {
            dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, self.original_tint);
            for i in 0..3 {
                dev_set_texture_stage_state(self.device, 0, TYPES[i], self.original_tint_stages[i]);
            }
            self.tint_changed = false;
        }
    }

    unsafe fn relocate_sampler(
        &mut self,
        patched: *mut IDirect3DPixelShader9,
        original: *mut IDirect3DPixelShader9,
    ) -> bool {
        if patched.is_null()
            || failed(dev_get_texture(self.device, 0, &mut self.original_texture))
            || failed(dev_get_texture(self.device, 15, &mut self.original_texture15))
        {
            return false;
        }
        for i in 0..SAMPLER_STATES.len() {
            if failed(dev_get_sampler_state(
                self.device,
                0,
                SAMPLER_STATES[i],
                &mut self.sampler_values[i],
            )) || failed(dev_get_sampler_state(
                self.device,
                15,
                SAMPLER_STATES[i],
                &mut self.sampler15_values[i],
            )) {
                return false;
            }
        }
        self.relocated_sampler = true;
        let optimize = render_optimizations_enabled();
        self.texture15_changed = !optimize || self.original_texture15 != self.original_texture;
        if self.texture15_changed && failed(dev_set_texture(self.device, 15, self.original_texture))
        {
            return false;
        }
        let mut avoided: u64 = 0;
        for i in 0..SAMPLER_STATES.len() {
            if optimize && self.sampler15_values[i] == self.sampler_values[i] {
                avoided += 2;
                continue;
            }
            self.sampler15_writes |= 1u16 << i;
            if failed(dev_set_sampler_state(
                self.device,
                15,
                SAMPLER_STATES[i],
                self.sampler_values[i],
            )) {
                if avoided != 0 {
                    HOT_FRAME_AVOIDED_STATE.fetch_add(avoided, Ordering::Relaxed);
                }
                return false;
            }
        }
        if avoided != 0 {
            HOT_FRAME_AVOIDED_STATE.fetch_add(avoided, Ordering::Relaxed);
        }
        if failed(dev_set_pixel_shader(self.device, patched)) {
            return false;
        }
        self.original_ps = original;
        com_add_ref(self.original_ps);
        self.shaders_changed = true;
        true
    }

    unsafe fn apply_sprite_stages(
        &mut self,
        texture_only: bool,
        rgb_only: bool,
        window_alpha: bool,
        opacity_factor: Option<DWORD>,
        texture_alpha: bool,
    ) {
        let operation = if texture_only {
            D3DTOP_SELECTARG1
        } else {
            D3DTOP_MODULATE
        };
        let mut values: [DWORD; 6] = [
            operation,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            operation,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
        ];
        if texture_alpha {
            values[3] = D3DTOP_SELECTARG1;
        }
        let mut factor: DWORD = 0xffff_ffff;
        if window_alpha {
            let (mut enable, mut global, mut material) = ([0.0f32; 4], [0.0f32; 4], [0.0f32; 4]);
            if failed(dev_get_pixel_shader_constant_f(
                self.device,
                8,
                enable.as_mut_ptr(),
                1,
            )) || failed(dev_get_pixel_shader_constant_f(
                self.device,
                9,
                global.as_mut_ptr(),
                1,
            )) || failed(dev_get_pixel_shader_constant_f(
                self.device,
                11,
                material.as_mut_ptr(),
                1,
            )) || !window_glow_intensity(enable[0], global[0], material[0], &mut factor)
            {
                return;
            }
            values[1] = D3DTA_TEXTURE | D3DTA_ALPHAREPLICATE;
            for i in 0..6 {
                if failed(dev_get_texture_stage_state(
                    self.device,
                    1,
                    STAGE_6_TYPES[i],
                    &mut self.effect_stage1[i],
                )) {
                    return;
                }
            }
        }
        for i in 0..6 {
            if failed(dev_get_texture_stage_state(
                self.device,
                0,
                STAGE_6_TYPES[i],
                &mut self.original_sprite_stages[i],
            )) {
                return;
            }
        }
        if !texture_only
            && failed(dev_get_render_state(
                self.device,
                D3DRS_LIGHTING,
                &mut self.effect_lighting,
            ))
        {
            return;
        }
        if rgb_only || window_alpha || opacity_factor.is_some() {
            if let Some(f) = opacity_factor {
                factor = f;
            }
            if failed(dev_get_render_state(
                self.device,
                D3DRS_TEXTUREFACTOR,
                &mut self.effect_factor,
            )) {
                return;
            }
            self.effect_factor_changed = true;
            if failed(dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, factor)) {
                dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, self.effect_factor);
                self.effect_factor_changed = false;
                return;
            }
            if opacity_factor.is_some() && !rgb_only {
                values[3] = D3DTOP_MODULATE;
                values[4] = D3DTA_TEXTURE;
                values[5] = D3DTA_TFACTOR;
            } else {
                values[3] = D3DTOP_SELECTARG1;
                values[4] = D3DTA_TFACTOR;
            }
        }
        self.sprite_stages_changed = true;
        let mut ok = true;
        let optimize = render_optimizations_enabled();
        let mut avoided: u64 = 0;
        for i in 0..6 {
            if optimize && self.original_sprite_stages[i] == values[i] {
                avoided += 2;
                continue;
            }
            self.sprite_stage0_writes |= 1u32 << i;
            if failed(dev_set_texture_stage_state(
                self.device,
                0,
                STAGE_6_TYPES[i],
                values[i],
            )) {
                ok = false;
                break;
            }
        }
        if avoided != 0 {
            with_state(|st| st.frame_avoided_state_calls += avoided);
        }
        if ok && window_alpha {
            let stage1: [DWORD; 6] = [
                D3DTOP_MODULATE,
                D3DTA_CURRENT,
                D3DTA_TFACTOR,
                D3DTOP_SELECTARG1,
                D3DTA_CURRENT,
                D3DTA_CURRENT,
            ];
            self.effect_stage1_changed = true;
            for i in 0..6 {
                if failed(dev_set_texture_stage_state(
                    self.device,
                    1,
                    STAGE_6_TYPES[i],
                    stage1[i],
                )) {
                    ok = false;
                    break;
                }
            }
        }
        if ok && !texture_only && self.effect_lighting != 0 {
            if succeeded(dev_set_render_state(self.device, D3DRS_LIGHTING, 0)) {
                self.effect_lighting_changed = true;
            } else {
                dev_set_render_state(self.device, D3DRS_LIGHTING, self.effect_lighting);
                ok = false;
            }
        }
        if !ok {
            for i in 0..6 {
                if (self.sprite_stage0_writes & (1u32 << i)) != 0 {
                    dev_set_texture_stage_state(
                        self.device,
                        0,
                        STAGE_6_TYPES[i],
                        self.original_sprite_stages[i],
                    );
                }
            }
            self.sprite_stage0_writes = 0;
            self.sprite_stages_changed = false;
            if self.effect_stage1_changed {
                for i in 0..6 {
                    dev_set_texture_stage_state(self.device, 1, STAGE_6_TYPES[i], self.effect_stage1[i]);
                }
            }
            if self.effect_factor_changed {
                dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, self.effect_factor);
            }
            self.effect_stage1_changed = false;
            self.effect_factor_changed = false;
        }
    }

    unsafe fn begin_raster_prepass(&mut self, kind: RasterPass) {
        self.raster_query = open_raster_query(self.device);
        if !self.raster_query.is_null() {
            with_state(|st| match kind {
                RasterPass::AdditiveLight => st.frame_light_passes += 1,
                RasterPass::SoftEffect => st.frame_soft_effects += 1,
                RasterPass::Backdrop => st.frame_backdrop += 1,
                _ => st.frame_raster_depth += 1,
            });
        }
    }
}

impl Drop for MaterialDrawScope {
    fn drop(&mut self) {
        unsafe {
            // Two complete frames per F8, bounded independently of sampled material data.
            // Captured after temporary routing is applied, before restoring original state.
            if CAPTURE_ACTIVE.load(Ordering::Relaxed) {
                with_state(|st| {
                    let age = st.frame.wrapping_sub(st.capture_start_frame);
                    if (age == 15 || age == 90) && st.submission_count < 8192 {
                        let frame = st.frame;
                        let seq = st.submission_count;
                        if let Some(ref mut f) = st.submission_file {
                            st.submission_count += 1;
                            trace_submission(
                                f,
                                self.device,
                                frame,
                                seq,
                                self.trace_ps,
                                self.trace_vs,
                                self.trace_world,
                            );
                        }
                    }
                });
            }
            self.facade_glow = None;
            self.particle_blend = None;
            self.smoke = None;
            self.window_glow = None;
            self.restore_static_ffp_state();
            if self.sprite_depth_changed {
                dev_set_render_state(self.device, D3DRS_ZENABLE, self.sprite_z_enable);
                dev_set_render_state(self.device, D3DRS_ZFUNC, self.sprite_z_func);
            }
            if self.sprite_blend_changed {
                dev_set_render_state(self.device, D3DRS_SRCBLEND, self.sprite_source_blend);
            }
            if self.effect_lighting_changed {
                dev_set_render_state(self.device, D3DRS_LIGHTING, self.effect_lighting);
            }
            if self.effect_stage1_changed {
                for i in 0..6 {
                    dev_set_texture_stage_state(
                        self.device,
                        1,
                        STAGE_6_TYPES[i],
                        self.effect_stage1[i],
                    );
                }
            }
            if self.effect_factor_changed {
                dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, self.effect_factor);
            }
            if self.sprite_stages_changed {
                for i in 0..6 {
                    if (self.sprite_stage0_writes & (1u32 << i)) != 0 {
                        dev_set_texture_stage_state(
                            self.device,
                            0,
                            STAGE_6_TYPES[i],
                            self.original_sprite_stages[i],
                        );
                    }
                }
            }
            if self.tint_changed {
                dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, self.original_tint);
                const TYPES: [D3DTEXTURESTAGESTATETYPE; 3] =
                    [D3DTSS_COLOROP, D3DTSS_COLORARG1, D3DTSS_COLORARG2];
                for i in 0..3 {
                    dev_set_texture_stage_state(
                        self.device,
                        0,
                        TYPES[i],
                        self.original_tint_stages[i],
                    );
                }
            }
            if self.opacity_changed {
                dev_set_render_state(self.device, D3DRS_ALPHATESTENABLE, self.original_alpha_test);
                dev_set_render_state(
                    self.device,
                    D3DRS_ALPHABLENDENABLE,
                    self.original_alpha_blend,
                );
            }
            if !self.raster_query.is_null() {
                query_issue(self.raster_query, D3DISSUE_END);
                com_release(self.raster_query);
                self.raster_query = std::ptr::null_mut();
            }
            if self.shaders_changed {
                dev_set_pixel_shader(self.device, self.original_ps);
                if !self.original_vs.is_null() {
                    dev_set_vertex_shader(self.device, self.original_vs);
                }
            }
            if self.relocated_sampler {
                if self.texture15_changed {
                    dev_set_texture(self.device, 15, self.original_texture15);
                }
                for i in 0..SAMPLER_STATES.len() {
                    if (self.sampler15_writes & (1u16 << i)) != 0 {
                        dev_set_sampler_state(
                            self.device,
                            15,
                            SAMPLER_STATES[i],
                            self.sampler15_values[i],
                        );
                    }
                }
            }
            com_release(self.original_texture15);
            com_release(self.original_ps);
            com_release(self.original_vs);
            if self.texture_changed {
                dev_set_texture(self.device, 0, self.original_texture);
            }
            for i in 0..SAMPLER_STATES.len() {
                if self.sampler_changed[i] {
                    dev_set_sampler_state(
                        self.device,
                        0,
                        SAMPLER_STATES[i],
                        self.sampler_values[i],
                    );
                }
            }
            self.coordinates.restore();
            com_release(self.original_texture);
            self.single_texture.restore();
        }
    }
}
