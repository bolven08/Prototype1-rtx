use crate::ffi::d3d9::D3DMATRIX;

#[inline]
pub const fn identity() -> D3DMATRIX {
    D3DMATRIX {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

#[inline]
pub fn is_finite(mat: &D3DMATRIX) -> bool {
    for row in &mat.m {
        for &v in row {
            if !v.is_finite() {
                return false;
            }
        }
    }
    true
}

#[inline]
pub fn is_matrix_safe(mat: &D3DMATRIX) -> bool {
    let mut sum = 0.0f32;
    for row in &mat.m {
        for &val in row {
            if val.is_nan() || val.is_infinite() {
                return false;
            }
            sum += val.abs();
        }
    }
    sum >= 0.01
}

/// Bitwise equality matching `memcmp(&a, &b, sizeof(D3DMATRIX)) == 0` (distinguishes `-0.0` vs `+0.0`).
#[inline]
pub fn bytes_eq(a: &D3DMATRIX, b: &D3DMATRIX) -> bool {
    for r in 0..4 {
        for c in 0..4 {
            if a.m[r][c].to_bits() != b.m[r][c].to_bits() {
                return false;
            }
        }
    }
    true
}

#[inline]
pub fn mul(a: &D3DMATRIX, b: &D3DMATRIX) -> D3DMATRIX {
    let mut out = D3DMATRIX::default();
    for r in 0..4 {
        for c in 0..4 {
            out.m[r][c] = a.m[r][0] * b.m[0][c]
                + a.m[r][1] * b.m[1][c]
                + a.m[r][2] * b.m[2][c]
                + a.m[r][3] * b.m[3][c];
        }
    }
    out
}

#[inline]
pub fn transpose(a: &D3DMATRIX) -> D3DMATRIX {
    let mut out = D3DMATRIX::default();
    for r in 0..4 {
        for c in 0..4 {
            out.m[r][c] = a.m[c][r];
        }
    }
    out
}

pub fn determinant(a: &D3DMATRIX) -> f32 {
    let m = &a.m;
    let s0 = m[0][0] * m[1][1] - m[1][0] * m[0][1];
    let s1 = m[0][0] * m[1][2] - m[1][0] * m[0][2];
    let s2 = m[0][0] * m[1][3] - m[1][0] * m[0][3];
    let s3 = m[0][1] * m[1][2] - m[1][1] * m[0][2];
    let s4 = m[0][1] * m[1][3] - m[1][1] * m[0][3];
    let s5 = m[0][2] * m[1][3] - m[1][2] * m[0][3];

    let c5 = m[2][2] * m[3][3] - m[3][2] * m[2][3];
    let c4 = m[2][1] * m[3][3] - m[3][1] * m[2][3];
    let c3 = m[2][1] * m[3][2] - m[3][1] * m[2][2];
    let c2 = m[2][0] * m[3][3] - m[3][0] * m[2][3];
    let c1 = m[2][0] * m[3][2] - m[3][0] * m[2][2];
    let c0 = m[2][0] * m[3][1] - m[3][0] * m[2][1];

    s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0
}

pub fn inverse(a: &D3DMATRIX) -> Option<D3DMATRIX> {
    let m = &a.m;
    let s0 = (m[0][0] as f64) * (m[1][1] as f64) - (m[1][0] as f64) * (m[0][1] as f64);
    let s1 = (m[0][0] as f64) * (m[1][2] as f64) - (m[1][0] as f64) * (m[0][2] as f64);
    let s2 = (m[0][0] as f64) * (m[1][3] as f64) - (m[1][0] as f64) * (m[0][3] as f64);
    let s3 = (m[0][1] as f64) * (m[1][2] as f64) - (m[1][1] as f64) * (m[0][2] as f64);
    let s4 = (m[0][1] as f64) * (m[1][3] as f64) - (m[1][1] as f64) * (m[0][3] as f64);
    let s5 = (m[0][2] as f64) * (m[1][3] as f64) - (m[1][2] as f64) * (m[0][3] as f64);

    let c5 = (m[2][2] as f64) * (m[3][3] as f64) - (m[3][2] as f64) * (m[2][3] as f64);
    let c4 = (m[2][1] as f64) * (m[3][3] as f64) - (m[3][1] as f64) * (m[2][3] as f64);
    let c3 = (m[2][1] as f64) * (m[3][2] as f64) - (m[3][1] as f64) * (m[2][2] as f64);
    let c2 = (m[2][0] as f64) * (m[3][3] as f64) - (m[3][0] as f64) * (m[2][3] as f64);
    let c1 = (m[2][0] as f64) * (m[3][2] as f64) - (m[3][0] as f64) * (m[2][2] as f64);
    let c0 = (m[2][0] as f64) * (m[3][1] as f64) - (m[3][0] as f64) * (m[2][1] as f64);

    let det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let f = |r: usize, c: usize| m[r][c] as f64;
    Some(D3DMATRIX {
        m: [
            [
                ((f(1, 1) * c5 - f(1, 2) * c4 + f(1, 3) * c3) * inv) as f32,
                ((-f(0, 1) * c5 + f(0, 2) * c4 - f(0, 3) * c3) * inv) as f32,
                ((f(3, 1) * s5 - f(3, 2) * s4 + f(3, 3) * s3) * inv) as f32,
                ((-f(2, 1) * s5 + f(2, 2) * s4 - f(2, 3) * s3) * inv) as f32,
            ],
            [
                ((-f(1, 0) * c5 + f(1, 2) * c2 - f(1, 3) * c1) * inv) as f32,
                ((f(0, 0) * c5 - f(0, 2) * c2 + f(0, 3) * c1) * inv) as f32,
                ((-f(3, 0) * s5 + f(3, 2) * s2 - f(3, 3) * s1) * inv) as f32,
                ((f(2, 0) * s5 - f(2, 2) * s2 + f(2, 3) * s1) * inv) as f32,
            ],
            [
                ((f(1, 0) * c4 - f(1, 1) * c2 + f(1, 3) * c0) * inv) as f32,
                ((-f(0, 0) * c4 + f(0, 1) * c2 - f(0, 3) * c0) * inv) as f32,
                ((f(3, 0) * s4 - f(3, 1) * s2 + f(3, 3) * s0) * inv) as f32,
                ((-f(2, 0) * s4 + f(2, 1) * s2 - f(2, 3) * s0) * inv) as f32,
            ],
            [
                ((-f(1, 0) * c3 + f(1, 1) * c1 - f(1, 2) * c0) * inv) as f32,
                ((f(0, 0) * c3 - f(0, 1) * c1 + f(0, 2) * c0) * inv) as f32,
                ((-f(3, 0) * s3 + f(3, 1) * s1 - f(3, 2) * s0) * inv) as f32,
                ((f(2, 0) * s3 - f(2, 1) * s1 + f(2, 2) * s0) * inv) as f32,
            ],
        ],
    })
}

pub fn ortho_lh(w: f32, h: f32, zn: f32, zf: f32) -> D3DMATRIX {
    let mut m = identity();
    m.m[0][0] = 2.0 / w;
    m.m[1][1] = 2.0 / h;
    m.m[2][2] = 1.0 / (zf - zn);
    m.m[3][2] = zn / (zn - zf);
    m
}

pub fn perspective_fov_lh(fovy: f32, aspect: f32, zn: f32, zf: f32) -> D3DMATRIX {
    let y_scale = 1.0 / (fovy * 0.5).tan();
    let x_scale = y_scale / aspect;
    D3DMATRIX {
        m: [
            [x_scale, 0.0, 0.0, 0.0],
            [0.0, y_scale, 0.0, 0.0],
            [0.0, 0.0, zf / (zf - zn), 1.0],
            [0.0, 0.0, -zn * zf / (zf - zn), 0.0],
        ],
    }
}

pub fn look_at_lh(eye: [f32; 3], at: [f32; 3], up: [f32; 3]) -> D3DMATRIX {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let norm = |v: [f32; 3]| {
        let len = dot(v, v).sqrt();
        [v[0] / len, v[1] / len, v[2] / len]
    };

    let zaxis = norm(sub(at, eye));
    let xaxis = norm(cross(up, zaxis));
    let yaxis = cross(zaxis, xaxis);

    D3DMATRIX {
        m: [
            [xaxis[0], yaxis[0], zaxis[0], 0.0],
            [xaxis[1], yaxis[1], zaxis[1], 0.0],
            [xaxis[2], yaxis[2], zaxis[2], 0.0],
            [-dot(xaxis, eye), -dot(yaxis, eye), -dot(zaxis, eye), 1.0],
        ],
    }
}

pub fn scaling(sx: f32, sy: f32, sz: f32) -> D3DMATRIX {
    let mut m = identity();
    m.m[0][0] = sx;
    m.m[1][1] = sy;
    m.m[2][2] = sz;
    m
}

pub fn translation(tx: f32, ty: f32, tz: f32) -> D3DMATRIX {
    let mut m = identity();
    m.m[3][0] = tx;
    m.m[3][1] = ty;
    m.m[3][2] = tz;
    m
}

pub fn rotation_yaw_pitch_roll(yaw: f32, pitch: f32, roll: f32) -> D3DMATRIX {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sr, cr) = roll.sin_cos();
    let rx = D3DMATRIX {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, cp, sp, 0.0],
            [0.0, -sp, cp, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let ry = D3DMATRIX {
        m: [
            [cy, 0.0, -sy, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [sy, 0.0, cy, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let rz = D3DMATRIX {
        m: [
            [cr, sr, 0.0, 0.0],
            [-sr, cr, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    mul(&mul(&rz, &rx), &ry)
}
