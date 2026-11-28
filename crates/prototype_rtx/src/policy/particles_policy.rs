// V59 Particle Load Reduction Policy (`[Particles]` INI section + runtime switches).
// Pure logic module (no Win32 / D3D9 dependencies) for deterministic unit testing and ImGui control.

use crate::shaders::shader_fixes::{
    is_direct_sprite_pair, is_soft_sprite_pair, is_volume_smoke_pair, is_window_glow_pair,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticlesConfig {
    pub disable_smoke: bool,
    pub disable_fire: bool,
    pub disable_dust_and_sprites: bool,
    pub disable_particle_query_replay: bool,
    /// Maximum world-space distance (meters) for particle draws (`0.0` = unlimited).
    pub particle_max_distance: f32,
    /// Maximum particle draws allowed per frame (`0` = unlimited).
    pub particle_max_draws_per_frame: u32,
}

impl Default for ParticlesConfig {
    fn default() -> Self {
        // Balanced fast preset: preserves close smoke/fire/combat FX while trimming far/excess
        // translucent overdraw that bottlenecks D3D9 bridge & Remix path-tracing transparency.
        Self {
            disable_smoke: false,
            disable_fire: false,
            disable_dust_and_sprites: false,
            disable_particle_query_replay: false,
            particle_max_distance: 95.0,
            particle_max_draws_per_frame: 96,
        }
    }
}

impl ParticlesConfig {
    pub fn sanitized(mut self) -> Self {
        if !self.particle_max_distance.is_finite() || self.particle_max_distance < 0.0 {
            self.particle_max_distance = 0.0;
        } else if self.particle_max_distance > 2000.0 {
            self.particle_max_distance = 2000.0;
        }
        if self.particle_max_draws_per_frame > 4096 {
            self.particle_max_draws_per_frame = 4096;
        }
        self
    }

    pub fn set_disable_all_heavy(&mut self, disable: bool) {
        self.disable_smoke = disable;
        self.disable_fire = disable;
        self.disable_dust_and_sprites = disable;
        self.disable_particle_query_replay = disable;
    }

    pub fn all_heavy_disabled(&self) -> bool {
        self.disable_smoke
            && self.disable_fire
            && self.disable_dust_and_sprites
            && self.disable_particle_query_replay
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleCategory {
    None,
    Smoke,
    Fire,
    DustAndSprite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleSkipReason {
    Keep,
    DisabledCategory,
    OverDistance,
    OverFrameBudget,
}

/// Classifies a `(ps_hash, vs_hash)` pair into a heavy particle category.
/// Never classifies window glow or building facades as particles.
#[inline]
pub fn classify_particle_pair(ps_hash: u64, vs_hash: u64) -> ParticleCategory {
    if is_window_glow_pair(ps_hash, vs_hash) {
        return ParticleCategory::None;
    }
    if is_volume_smoke_pair(ps_hash, vs_hash) {
        return ParticleCategory::Smoke;
    }
    // Additive fire / explosion flames (`V24-FIRE` ps=2075EF9EC6AB975A)
    if ps_hash == 0x2075_EF9E_C6AB_975A {
        return ParticleCategory::Fire;
    }
    if is_direct_sprite_pair(ps_hash, vs_hash)
        || is_soft_sprite_pair(ps_hash, vs_hash)
        || ps_hash == 0x949E_8C98_528D_9AD4
    {
        return ParticleCategory::DustAndSprite;
    }
    ParticleCategory::None
}

/// Evaluates whether a classified particle draw should be skipped BEFORE `MaterialDrawScope`,
/// `VertexRangeGuard`, and `V33-QUERY` replay.
#[inline]
pub fn evaluate_particle_draw(
    category: ParticleCategory,
    world_pos: Option<[f32; 3]>,
    cam_eye: Option<[f32; 3]>,
    draws_kept_this_frame: u32,
    cfg: &ParticlesConfig,
) -> ParticleSkipReason {
    match category {
        ParticleCategory::None => return ParticleSkipReason::Keep,
        ParticleCategory::Smoke if cfg.disable_smoke => {
            return ParticleSkipReason::DisabledCategory;
        }
        ParticleCategory::Fire if cfg.disable_fire => {
            return ParticleSkipReason::DisabledCategory;
        }
        ParticleCategory::DustAndSprite if cfg.disable_dust_and_sprites => {
            return ParticleSkipReason::DisabledCategory;
        }
        _ => {}
    }

    if cfg.particle_max_distance > 0.0 {
        if let (Some(pos), Some(eye)) = (world_pos, cam_eye) {
            let dx = pos[0] - eye[0];
            let dy = pos[1] - eye[1];
            let dz = pos[2] - eye[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq.is_finite() && dist_sq > cfg.particle_max_distance * cfg.particle_max_distance
            {
                return ParticleSkipReason::OverDistance;
            }
        }
    }

    if cfg.particle_max_draws_per_frame > 0
        && draws_kept_this_frame >= cfg.particle_max_draws_per_frame
    {
        return ParticleSkipReason::OverFrameBudget;
    }

    ParticleSkipReason::Keep
}

/// Parses the `[Particles]` section of `prototype_rtx.ini`.
pub fn parse_particles_ini(ini_text: &str) -> ParticlesConfig {
    let mut cfg = ParticlesConfig::default();
    let mut in_section = false;
    for raw_line in ini_text.lines() {
        let line = raw_line.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim();
            in_section = sec.eq_ignore_ascii_case("Particles");
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        let parse_bool = |s: &str| -> Option<bool> {
            if let Ok(n) = s.parse::<i32>() {
                Some(n != 0)
            } else if s.eq_ignore_ascii_case("true") {
                Some(true)
            } else if s.eq_ignore_ascii_case("false") {
                Some(false)
            } else {
                None
            }
        };
        if key.eq_ignore_ascii_case("DisableSmoke") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_smoke = b;
            }
        } else if key.eq_ignore_ascii_case("DisableFire") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_fire = b;
            }
        } else if key.eq_ignore_ascii_case("DisableDustAndSprites") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_dust_and_sprites = b;
            }
        } else if key.eq_ignore_ascii_case("DisableParticleQueryReplay") {
            if let Some(b) = parse_bool(val) {
                cfg.disable_particle_query_replay = b;
            }
        } else if key.eq_ignore_ascii_case("ParticleMaxDistance") {
            if let Ok(f) = val.parse::<f32>() {
                cfg.particle_max_distance = f;
            }
        } else if key.eq_ignore_ascii_case("ParticleMaxDrawsPerFrame") {
            if let Ok(n) = val.parse::<u32>() {
                cfg.particle_max_draws_per_frame = n;
            }
        }
    }
    cfg.sanitized()
}
