use crate::math::paint_math::decode_paint_texel;
use std::sync::OnceLock;

pub fn premultiplied_channel(c: u32, a: u32, srgb: bool) -> u8 {
    if !srgb {
        return ((c * a + 127) / 255) as u8;
    }
    static TABLE: OnceLock<Box<[u8; 65536]>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = Box::new([0u8; 65536]);
        for alpha in 0..256usize {
            for color in 0..256usize {
                let mut v = color as f64 / 255.0;
                v = if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                };
                v *= alpha as f64 / 255.0;
                v = if v <= 0.0031308 {
                    12.92 * v
                } else {
                    1.055 * v.powf(1.0 / 2.4) - 0.055
                };
                t[alpha * 256 + color] = ((v * 255.0 + 0.5) as i32).clamp(0, 255) as u8;
            }
        }
        t
    });
    table[(a as usize) * 256 + (c as usize)]
}

pub fn premultiply_particle_block(src: &[u8], dst: &mut [u8], bc: u32, srgb: bool) {
    let mut pixels = [0u32; 16];
    let mut opaque = true;
    for i in 0..16 {
        pixels[i] = decode_paint_texel(src, i as u32, bc);
        opaque &= (pixels[i] >> 24) == 255;
    }
    if opaque {
        dst[..16].copy_from_slice(&src[..16]);
        return;
    }
    dst[..8].copy_from_slice(&src[..8]);
    let mut rgb = [[0u32; 3]; 16];
    let mut lo = [255u32; 3];
    let mut hi = [0u32; 3];
    for i in 0..16 {
        for j in 0..3 {
            let v = premultiplied_channel(
                (pixels[i] >> (16 - 8 * j)) & 255,
                pixels[i] >> 24,
                srgb,
            ) as u32;
            rgb[i][j] = v;
            lo[j] = lo[j].min(v);
            hi[j] = hi[j].max(v);
        }
    }
    let pack = |v: [u32; 3]| {
        (((v[0] * 31 + 127) / 255) << 11)
            | (((v[1] * 63 + 127) / 255) << 5)
            | ((v[2] * 31 + 127) / 255)
    };
    let ends = [pack(hi), pack(lo)];
    let mut palette = [[0u32; 3]; 4];
    for i in 0..2 {
        dst[8 + 2 * i] = ends[i] as u8;
        dst[9 + 2 * i] = (ends[i] >> 8) as u8;
        palette[i][0] = ((ends[i] >> 11) * 255 + 15) / 31;
        palette[i][1] = (((ends[i] >> 5) & 63) * 255 + 31) / 63;
        palette[i][2] = ((ends[i] & 31) * 255 + 15) / 31;
    }
    for j in 0..3 {
        palette[2][j] = (2 * palette[0][j] + palette[1][j]) / 3;
        palette[3][j] = (palette[0][j] + 2 * palette[1][j]) / 3;
    }
    let mut selectors = 0u32;
    for i in 0..16 {
        let mut best = 0u32;
        let mut error = u32::MAX;
        for p in 0..4 {
            let mut e = 0u32;
            for j in 0..3 {
                let d = rgb[i][j] as i32 - palette[p][j] as i32;
                e += (d * d) as u32;
            }
            if e < error {
                error = e;
                best = p as u32;
            }
        }
        selectors |= best << (2 * i);
    }
    dst[12..16].copy_from_slice(&selectors.to_le_bytes());
}
