use crate::ffi::d3d9::D3DMATRIX;
use crate::math::matrix;

type Matrix64 = [[f64; 4]; 4];

#[derive(Clone, Copy, Debug, Default)]
pub struct RecoveredCamera {
    pub view: D3DMATRIX,
    pub projection: D3DMATRIX,
    pub fov_y: f32,
    pub aspect: f32,
    pub near_z: f32,
    pub far_z: f32,
    pub reconstruction_error: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ViewInverseCache {
    pub view: D3DMATRIX,
    pub inverse: Matrix64,
    pub initialized: bool,
    pub valid: bool,
    pub hits: u32,
    pub misses: u32,
}

impl Default for ViewInverseCache {
    fn default() -> Self {
        Self {
            view: D3DMATRIX::default(),
            inverse: [[0.0; 4]; 4],
            initialized: false,
            valid: false,
            hits: 0,
            misses: 0,
        }
    }
}

fn read64(input: &D3DMATRIX, out: &mut Matrix64) -> bool {
    for r in 0..4 {
        for c in 0..4 {
            let v = input.m[r][c];
            if !v.is_finite() {
                return false;
            }
            out[r][c] = v as f64;
        }
    }
    true
}

fn multiply64(a: &Matrix64, b: &Matrix64) -> Matrix64 {
    let mut out = [[0.0f64; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[r][k] * b[k][c];
            }
            out[r][c] = sum;
        }
    }
    out
}

fn inverse64(a: &Matrix64, out: &mut Matrix64) -> bool {
    let mut aug = [[0.0f64; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            aug[r][c] = a[r][c];
            aug[r][c + 4] = if r == c { 1.0 } else { 0.0 };
        }
    }
    for c in 0..4 {
        let mut pivot = c;
        for r in (c + 1)..4 {
            if aug[r][c].abs() > aug[pivot][c].abs() {
                pivot = r;
            }
        }
        if aug[pivot][c].abs() < 1e-12 {
            return false;
        }
        aug.swap(c, pivot);
        let divisor = aug[c][c];
        for k in 0..8 {
            aug[c][k] /= divisor;
        }
        for r in 0..4 {
            if r != c {
                let f = aug[r][c];
                for k in 0..8 {
                    aug[r][k] -= f * aug[c][k];
                }
            }
        }
    }
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] = aug[r][c + 4];
        }
    }
    true
}

#[inline]
fn dot3(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn camera_matches_wvp(
    world: &D3DMATRIX,
    view: &D3DMATRIX,
    projection: &D3DMATRIX,
    wvp: &D3DMATRIX,
    error: Option<&mut f32>,
) -> bool {
    let (mut w, mut v, mut p, mut expected) = ([[0.0; 4]; 4], [[0.0; 4]; 4], [[0.0; 4]; 4], [[0.0; 4]; 4]);
    if !read64(world, &mut w)
        || !read64(view, &mut v)
        || !read64(projection, &mut p)
        || !read64(wvp, &mut expected)
    {
        return false;
    }
    let wv = multiply64(&w, &v);
    let actual = multiply64(&wv, &p);
    let mut worst = 0.0f64;
    for r in 0..4 {
        let mut scale = 1.0f64;
        let mut delta = 0.0f64;
        for c in 0..4 {
            scale = scale.max(expected[r][c].abs());
            delta = delta.max((actual[r][c] - expected[r][c]).abs());
        }
        worst = worst.max(delta / scale);
    }
    if let Some(err) = error {
        *err = worst as f32;
    }
    worst.is_finite() && worst < 2e-4
}

pub fn recover_camera(
    world: &D3DMATRIX,
    wvp: &D3DMATRIX,
    result: &mut RecoveredCamera,
) -> bool {
    let (mut w, mut combined, mut iw) = ([[0.0; 4]; 4], [[0.0; 4]; 4], [[0.0; 4]; 4]);
    if !read64(world, &mut w) || !read64(wvp, &mut combined) {
        return false;
    }
    if w[0][3].abs() > 1e-5 || w[1][3].abs() > 1e-5 || w[2][3].abs() > 1e-5 || (w[3][3] - 1.0).abs() > 1e-5 {
        return false;
    }
    if !inverse64(&w, &mut iw) {
        return false;
    }
    let vp = multiply64(&iw, &combined);
    let mut axes = [[0.0f64; 3]; 3];
    for r in 0..3 {
        axes[0][r] = vp[r][0];
        axes[1][r] = vp[r][1];
        axes[2][r] = vp[r][3];
    }
    let sx = dot3(&axes[0], &axes[0]).sqrt();
    let sy = dot3(&axes[1], &axes[1]).sqrt();
    let f_length = dot3(&axes[2], &axes[2]).sqrt();
    if sx < 0.01 || sx > 100.0 || sy < 0.01 || sy > 100.0 || (f_length - 1.0).abs() > 2e-4 {
        return false;
    }
    for i in 0..3 {
        axes[0][i] /= sx;
        axes[1][i] /= sy;
    }
    if dot3(&axes[0], &axes[1]).abs() > 2e-4
        || dot3(&axes[0], &axes[2]).abs() > 2e-4
        || dot3(&axes[1], &axes[2]).abs() > 2e-4
    {
        return false;
    }
    let cross = [
        axes[0][1] * axes[1][2] - axes[0][2] * axes[1][1],
        axes[0][2] * axes[1][0] - axes[0][0] * axes[1][2],
        axes[0][0] * axes[1][1] - axes[0][1] * axes[1][0],
    ];
    if (dot3(&cross, &axes[2]) - 1.0).abs() > 4e-4 {
        return false;
    }
    let depth = [vp[0][2], vp[1][2], vp[2][2]];
    let q = dot3(&depth, &axes[2]) / dot3(&axes[2], &axes[2]);
    for i in 0..3 {
        if (depth[i] - q * axes[2][i]).abs() > 2e-4 {
            return false;
        }
    }
    let d = vp[3][2] - q * vp[3][3];
    if q <= 1.0 || d >= 0.0 {
        return false;
    }
    let near_z = -d / q;
    let far_z = -d / (q - 1.0);
    let fov_y = 2.0 * (1.0 / sy).atan();
    let aspect = sy / sx;
    if !far_z.is_finite()
        || near_z < 0.001
        || far_z <= near_z
        || far_z > 1e8
        || fov_y < 0.02
        || fov_y > 3.10
        || aspect < 0.1
        || aspect > 16.0
    {
        return false;
    }
    let mut camera = RecoveredCamera {
        view: matrix::identity(),
        projection: matrix::identity(),
        fov_y: fov_y as f32,
        aspect: aspect as f32,
        near_z: near_z as f32,
        far_z: far_z as f32,
        reconstruction_error: 0.0,
    };
    for r in 0..3 {
        for c in 0..3 {
            camera.view.m[r][c] = axes[c][r] as f32;
        }
    }
    camera.view.m[3][0] = (vp[3][0] / sx) as f32;
    camera.view.m[3][1] = (vp[3][1] / sy) as f32;
    camera.view.m[3][2] = vp[3][3] as f32;
    camera.projection.m[0][0] = sx as f32;
    camera.projection.m[1][1] = sy as f32;
    camera.projection.m[2][2] = q as f32;
    camera.projection.m[2][3] = 1.0;
    camera.projection.m[3][2] = d as f32;
    camera.projection.m[3][3] = 0.0;
    if !camera_matches_wvp(
        world,
        &camera.view,
        &camera.projection,
        wvp,
        Some(&mut camera.reconstruction_error),
    ) {
        return false;
    }
    *result = camera;
    true
}

pub fn matches_main_renderer_camera(
    w: &D3DMATRIX,
    wvp: &D3DMATRIX,
    camera: &RecoveredCamera,
    error: Option<&mut f32>,
) -> bool {
    if w.m[0][3] != 0.0 || w.m[1][3] != 0.0 || w.m[2][3] != 0.0 || w.m[3][3] != 1.0 {
        return false;
    }
    let det = (w.m[0][0] as f64)
        * ((w.m[1][1] as f64) * (w.m[2][2] as f64) - (w.m[1][2] as f64) * (w.m[2][1] as f64))
        - (w.m[0][1] as f64)
            * ((w.m[1][0] as f64) * (w.m[2][2] as f64) - (w.m[1][2] as f64) * (w.m[2][0] as f64))
        + (w.m[0][2] as f64)
            * ((w.m[1][0] as f64) * (w.m[2][1] as f64) - (w.m[1][1] as f64) * (w.m[2][0] as f64));
    if !det.is_finite() || det.abs() < 1e-12 {
        return false;
    }
    let v = &camera.view.m;
    let p = &camera.projection.m;
    let mut worst = 0.0f64;
    for r in 0..4 {
        let x = w.m[r][0] as f64;
        let y = w.m[r][1] as f64;
        let z = w.m[r][2] as f64;
        let vx = x * (v[0][0] as f64)
            + y * (v[1][0] as f64)
            + z * (v[2][0] as f64)
            + if r == 3 { v[3][0] as f64 } else { 0.0 };
        let vy = x * (v[0][1] as f64)
            + y * (v[1][1] as f64)
            + z * (v[2][1] as f64)
            + if r == 3 { v[3][1] as f64 } else { 0.0 };
        let vz = x * (v[0][2] as f64)
            + y * (v[1][2] as f64)
            + z * (v[2][2] as f64)
            + if r == 3 { v[3][2] as f64 } else { 0.0 };
        let projected = [
            vx * (p[0][0] as f64),
            vy * (p[1][1] as f64),
            vz * (p[2][2] as f64) + if r == 3 { p[3][2] as f64 } else { 0.0 },
            vz,
        ];
        let mut scale = 1.0f64;
        let mut delta = 0.0f64;
        for c in 0..4 {
            let observed = wvp.m[r][c] as f64;
            if !observed.is_finite() || !projected[c].is_finite() {
                return false;
            }
            scale = scale.max(observed.abs());
            delta = delta.max((observed - projected[c]).abs());
        }
        worst = worst.max(delta / scale);
        if worst >= 2e-4 {
            return false;
        }
    }
    if let Some(err) = error {
        *err = worst as f32;
    }
    true
}

pub fn recover_world_for_camera(
    wvp: &D3DMATRIX,
    camera: &RecoveredCamera,
    world: &mut D3DMATRIX,
    cache: Option<&mut ViewInverseCache>,
) -> bool {
    let (mut combined, mut p) = ([[0.0; 4]; 4], [[0.0; 4]; 4]);
    if !read64(wvp, &mut combined) || !read64(&camera.projection, &mut p) {
        return false;
    }
    if p[0][0] < 0.01 || p[1][1] < 0.01 || (p[2][3] - 1.0).abs() > 1e-6 || p[3][3].abs() > 1e-6 {
        return false;
    }
    let mut local_inverse = [[0.0; 4]; 4];
    let iv: &Matrix64 = match cache {
        Some(c) => {
            if c.initialized && matrix::bytes_eq(&camera.view, &c.view) {
                c.hits += 1;
                if !c.valid {
                    return false;
                }
            } else {
                let mut view = [[0.0; 4]; 4];
                let valid = read64(&camera.view, &mut view) && inverse64(&view, &mut c.inverse);
                c.view = camera.view;
                c.valid = valid;
                c.initialized = true;
                c.misses += 1;
                if !valid {
                    return false;
                }
            }
            &c.inverse
        }
        None => {
            let mut view = [[0.0; 4]; 4];
            if !read64(&camera.view, &mut view) || !inverse64(&view, &mut local_inverse) {
                return false;
            }
            &local_inverse
        }
    };
    let mut wv = [[0.0f64; 4]; 4];
    for r in 0..4 {
        wv[r][0] = combined[r][0] / p[0][0];
        wv[r][1] = combined[r][1] / p[1][1];
        wv[r][2] = combined[r][3];
        wv[r][3] = if r == 3 { 1.0 } else { 0.0 };
    }
    let w = multiply64(&wv, iv);
    let mut result = D3DMATRIX::default();
    for r in 0..4 {
        for c in 0..4 {
            result.m[r][c] = w[r][c] as f32;
        }
    }
    let det = matrix::determinant(&result);
    if !det.is_finite() || det.abs() < 1e-8 {
        return false;
    }
    if !camera_matches_wvp(&result, &camera.view, &camera.projection, wvp, None) {
        return false;
    }
    *world = result;
    true
}

pub fn recover_world_with_draw_depth(
    wvp: &D3DMATRIX,
    scene: &RecoveredCamera,
    draw_camera: &mut RecoveredCamera,
    world: &mut D3DMATRIX,
) -> bool {
    let mut combined = [[0.0; 4]; 4];
    if !read64(wvp, &mut combined) {
        return false;
    }
    let mut numerator = 0.0f64;
    let mut denominator = 0.0f64;
    for i in 0..3 {
        numerator += combined[i][2] * combined[i][3];
        denominator += combined[i][3] * combined[i][3];
    }
    if denominator < 1e-12 {
        return false;
    }
    let q = numerator / denominator;
    let d = combined[3][2] - q * combined[3][3];
    if !q.is_finite() || !d.is_finite() || q <= 1.0 || d >= 0.0 {
        return false;
    }
    let near_z = -d / q;
    let far_z = -d / (q - 1.0);
    if near_z < 0.001 || far_z <= near_z || far_z > 1e8 {
        return false;
    }
    for i in 0..3 {
        if (combined[i][2] - q * combined[i][3]).abs() > 2e-4 * 1.0f64.max(combined[i][3].abs()) {
            return false;
        }
    }
    let mut adjusted = *scene;
    adjusted.projection.m[2][2] = q as f32;
    adjusted.projection.m[3][2] = d as f32;
    adjusted.near_z = near_z as f32;
    adjusted.far_z = far_z as f32;
    let mut recovered = D3DMATRIX::default();
    if !recover_world_for_camera(wvp, &adjusted, &mut recovered, None) {
        return false;
    }
    *draw_camera = adjusted;
    *world = recovered;
    true
}
