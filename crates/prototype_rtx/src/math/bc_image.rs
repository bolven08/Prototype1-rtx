pub fn decode_bc_image(
    data: &[u8],
    pitch: usize,
    bc: u32,
    width: u32,
    height: u32,
    output: &mut [u32],
) {
    let block_bytes: usize = if bc == 1 { 8 } else { 16 };
    let mut y = 0u32;
    while y < height {
        let row_offset = (y as usize / 4) * pitch;
        let mut x = 0u32;
        let mut block_off = row_offset;
        while x < width {
            let block = &data[block_off..block_off + block_bytes];
            let colors = &block[block_bytes - 8..];
            let first = (colors[0] as u32) | ((colors[1] as u32) << 8);
            let second = (colors[2] as u32) | ((colors[3] as u32) << 8);
            let four_colors = bc != 1 || first > second;
            let mut palette = [0u32; 4];
            let mut channel = |mut a: u32, mut b: u32, maximum: u32, shift: u32| {
                a = (a * 255 + maximum / 2) / maximum;
                b = (b * 255 + maximum / 2) / maximum;
                palette[0] |= a << shift;
                palette[1] |= b << shift;
                palette[2] |= (if four_colors { (2 * a + b) / 3 } else { (a + b) / 2 }) << shift;
                if four_colors {
                    palette[3] |= ((a + 2 * b) / 3) << shift;
                }
            };
            channel(first >> 11, second >> 11, 31, 16);
            channel((first >> 5) & 63, (second >> 5) & 63, 63, 8);
            channel(first & 31, second & 31, 31, 0);

            let mut alpha = [block[0] as u32, block[1] as u32, 0, 0, 0, 0, 0, 255];
            let mut selectors = 0u64;
            if bc == 3 {
                let steps: u32 = if alpha[0] > alpha[1] { 7 } else { 5 };
                for i in 1..steps {
                    alpha[(i + 1) as usize] = ((steps - i) * alpha[0] + i * alpha[1]) / steps;
                }
                for i in 0..6 {
                    selectors |= (block[2 + i] as u64) << (8 * i);
                }
            }

            let dy_max = 4u32.min(height - y);
            let dx_max = 4u32.min(width - x);
            for dy in 0..dy_max {
                let mut indices = colors[4 + dy as usize] as u32;
                let mut alpha_indices = if bc == 3 {
                    (selectors >> (12 * dy)) as u32
                } else if bc == 2 {
                    (block[2 * dy as usize] as u32) | ((block[2 * dy as usize + 1] as u32) << 8)
                } else {
                    0
                };
                let dst_row = (y + dy) as usize * width as usize + x as usize;
                for dx in 0..dx_max {
                    let index = (indices & 3) as usize;
                    let mut opacity = if four_colors || index != 3 { 255 } else { 0 };
                    if bc == 2 {
                        opacity = (alpha_indices & 15) * 17;
                        alpha_indices >>= 4;
                    }
                    if bc == 3 {
                        opacity = alpha[(alpha_indices & 7) as usize];
                        alpha_indices >>= 3;
                    }
                    output[dst_row + dx as usize] = palette[index] | (opacity << 24);
                    indices >>= 2;
                }
            }

            x += 4;
            block_off += block_bytes;
        }
        y += 4;
    }
}
