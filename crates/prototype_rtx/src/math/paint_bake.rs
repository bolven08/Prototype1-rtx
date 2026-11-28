use crate::math::paint_math::paint_channel;

#[derive(Clone, Debug, Default)]
pub struct PaintImage {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u32>,
}

#[inline]
pub fn paint_sample_index(i: u32, source: u32, destination: u32) -> u32 {
    ((2 * i + 1) * source) / (2 * destination)
}

pub fn bake_vehicle_base(
    inputs: &[PaintImage; 3],
    w: u32,
    h: u32,
    paint: &[f32; 3],
    stripe_start: f32,
    mip: &mut Vec<u32>,
) {
    #[derive(Clone, Copy)]
    struct Column {
        x: [usize; 3],
        stripe: f32,
    }
    let mut columns = Vec::with_capacity(w as usize);
    for x in 0..w {
        let xs = [
            paint_sample_index(x, inputs[0].w, w) as usize,
            paint_sample_index(x, inputs[1].w, w) as usize,
            paint_sample_index(x, inputs[2].w, w) as usize,
        ];
        let stripe = (((x as f32 + 0.5) / (w as f32) - stripe_start) / (1.0 - stripe_start))
            .clamp(0.0, 1.0);
        columns.push(Column { x: xs, stripe });
    }
    mip.resize((w as usize) * (h as usize), 0);
    for y in 0..h {
        let r0 = (paint_sample_index(y, inputs[0].h, h) * inputs[0].w) as usize;
        let r1 = (paint_sample_index(y, inputs[1].h, h) * inputs[1].w) as usize;
        let r2 = (paint_sample_index(y, inputs[2].h, h) * inputs[2].w) as usize;
        let row0 = &inputs[0].pixels[r0..r0 + inputs[0].w as usize];
        let row1 = &inputs[1].pixels[r1..r1 + inputs[1].w as usize];
        let row2 = &inputs[2].pixels[r2..r2 + inputs[2].w as usize];
        let dst_row = (y as usize) * (w as usize);
        for x in 0..(w as usize) {
            let sample = columns[x];
            let base = row0[sample.x[0]];
            let mask = row1[sample.x[1]];
            let pal = row2[sample.x[2]];
            let m = ((mask >> 16) & 255) as f32 / 255.0;
            let pa = (pal >> 24) as f32 / 255.0;
            let mut pixel = 0xff00_0000u32;
            for c in 0..3 {
                let shift = 16 - 8 * c;
                let value = paint_channel(
                    ((base >> shift) & 255) as f32 / 255.0,
                    m,
                    ((pal >> shift) & 255) as f32 / 255.0,
                    pa,
                    paint[c],
                    sample.stripe,
                );
                pixel |= ((value * 255.0 + 0.5) as u32) << shift;
            }
            mip[dst_row + x] = pixel;
        }
    }
}
