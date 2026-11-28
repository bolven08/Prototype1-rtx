#[inline]
pub fn paint_channel(
    base: f32,
    mask: f32,
    palette: f32,
    palette_alpha: f32,
    paint: f32,
    stripe: f32,
) -> f32 {
    let body = (1.0 - mask) * base + mask * mask * paint;
    let trim = palette * ((1.0 - palette_alpha) + palette_alpha * paint);
    (body + (trim - body) * stripe).clamp(0.0, 1.0)
}

#[inline]
pub fn decode_paint_texel(b: &[u8], index: u32, bc: u32) -> u32 {
    let color = &b[if bc == 1 { 0 } else { 8 }..];
    let u16_at = |p: &[u8]| (p[0] as u32) | ((p[1] as u32) << 8);
    let ends = [u16_at(&color[0..2]), u16_at(&color[2..4])];
    let mut rgb = [[0u32; 3]; 4];
    for i in 0..2 {
        rgb[i][0] = ((ends[i] >> 11) * 255 + 15) / 31;
        rgb[i][1] = (((ends[i] >> 5) & 63) * 255 + 31) / 63;
        rgb[i][2] = ((ends[i] & 31) * 255 + 15) / 31;
    }
    let four = bc != 1 || ends[0] > ends[1];
    for j in 0..3 {
        rgb[2][j] = if four {
            (2 * rgb[0][j] + rgb[1][j]) / 3
        } else {
            (rgb[0][j] + rgb[1][j]) / 2
        };
        rgb[3][j] = if four {
            (rgb[0][j] + 2 * rgb[1][j]) / 3
        } else {
            0
        };
    }
    let sel = ((color[4 + (index / 4) as usize] >> ((index % 4) * 2)) & 3) as usize;
    let mut alpha = if !four && sel == 3 { 0u32 } else { 255u32 };
    if bc == 2 {
        alpha = (((b[(index / 2) as usize] >> ((index % 2) * 4)) & 15) as u32) * 17;
    }
    if bc == 3 {
        let mut a = [0u32; 8];
        a[0] = b[0] as u32;
        a[1] = b[1] as u32;
        for i in 2..8 {
            a[i] = if b[0] > b[1] {
                ((8 - i as u32) * a[0] + (i as u32 - 1) * a[1]) / 7
            } else if i < 6 {
                ((6 - i as u32) * a[0] + (i as u32 - 1) * a[1]) / 5
            } else if i == 6 {
                0
            } else {
                255
            };
        }
        let mut bits = 0u64;
        for i in 0..6 {
            bits |= (b[i + 2] as u64) << (8 * i);
        }
        alpha = a[((bits >> (3 * index)) & 7) as usize];
    }
    (alpha << 24) | (rgb[sel][0] << 16) | (rgb[sel][1] << 8) | rgb[sel][2]
}
