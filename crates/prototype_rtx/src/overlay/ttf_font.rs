// V60 Crisp System TrueType Font Atlas (Win32 GDI -> D3D9 `D3DFMT_A8R8G8B8` `D3DPOOL_MANAGED`).
//
// - Loads system `Segoe UI` (fallback `Arial`) at ~18 px with grayscale `ANTIALIASED_QUALITY`
//   (no ClearType subpixel fringing) for clean readability on 1080p and 2K/4K displays.
// - Supports full printable ASCII (`0x20..=0x7E`), Cyrillic (`Ё`, `А..Я`, `а..я`, `ё`),
//   and common UI symbols (`°`, `×`, `–`, `—`, `•`, `→`, `↔`, `№`).
// - Releases all GDI handles immediately after rasterizing the CPU atlas buffer.
// - Releases the D3D9 texture cleanly in `invalidate()` (called on `Reset` and `shutdown`).
// - If GDI or texture creation ever fails, returns `None` so the overlay safely falls back
//   to the built-in 5x7 bitmap font.

use crate::ffi::d3d9::{
    com_release, dev_create_texture, failed, tex_lock_rect, tex_unlock_rect, D3DFMT_A8R8G8B8,
    D3DLOCKED_RECT, D3DPOOL_MANAGED, IDirect3DDevice9, IDirect3DTexture9,
};
use crate::log_msg;
use std::collections::HashMap;
use std::ffi::c_void;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, ExtTextOutW,
    GetCharABCWidthsW, GetTextExtentPoint32W, GetTextMetricsW, SelectObject, SetBkMode,
    SetTextColor, ABC, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, FF_SWISS, FW_NORMAL,
    OUT_TT_PRECIS, TEXTMETRICW, TRANSPARENT,
};
use windows_sys::Win32::Foundation::SIZE;

pub const FONT_ATLAS_WIDTH: u32 = 512;
pub const FONT_ATLAS_HEIGHT: u32 = 512;
pub const DEFAULT_FONT_PIXEL_HEIGHT: i32 = 18;

#[derive(Clone, Copy, Debug)]
pub struct GlyphMetric {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub x_off: f32,
    pub y_off: f32,
    pub w: f32,
    pub h: f32,
    pub advance: f32,
}

pub struct CpuFontAtlas {
    pub face_name: &'static str,
    pub width: u32,
    pub height: u32,
    pub line_height: f32,
    pub ascent: f32,
    pub glyphs: HashMap<char, GlyphMetric>,
    /// ARGB pixels (`0xAAFFFFFF`, white RGB with smooth grayscale alpha coverage).
    pub pixels_argb: Vec<u32>,
}

/// Complete character set baked into the overlay TTF atlas:
/// Printable ASCII + Russian Cyrillic (`Ё`, `А..Я`, `а..я`, `ё`) + UI punctuation.
pub fn overlay_font_charset() -> Vec<char> {
    let mut chars = Vec::with_capacity(180);
    for cp in 0x0020u32..=0x007Eu32 {
        if let Some(ch) = char::from_u32(cp) {
            chars.push(ch);
        }
    }
    chars.push('\u{0401}'); // Ё
    for cp in 0x0410u32..=0x044Fu32 {
        if let Some(ch) = char::from_u32(cp) {
            chars.push(ch);
        }
    }
    chars.push('\u{0451}'); // ё
    for ch in ['°', '×', '–', '—', '•', '→', '↔', '№', '«', '»'] {
        chars.push(ch);
    }
    chars
}

fn encode_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Rasterizes system TrueType font (`Segoe UI`, fallback `Arial`) via Win32 GDI into an
/// in-memory `512x512` ARGB alpha-coverage atlas with exact `GetCharABCWidthsW` glyph metrics.
pub fn bake_ttf_atlas_cpu(pixel_height: i32) -> Option<CpuFontAtlas> {
    let h_px = pixel_height.clamp(12, 28);
    let candidates: [&'static str; 3] = ["Segoe UI", "Arial", "Tahoma"];
    for &face in &candidates {
        if let Some(atlas) = unsafe { try_bake_face_gdi(face, h_px) } {
            return Some(atlas);
        }
    }
    None
}

unsafe fn try_bake_face_gdi(face: &'static str, pixel_height: i32) -> Option<CpuFontAtlas> {
    let hdc = CreateCompatibleDC(std::ptr::null_mut());
    if hdc.is_null() {
        return None;
    }

    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: FONT_ATLAS_WIDTH as i32,
        biHeight: -(FONT_ATLAS_HEIGHT as i32), // top-down DIB
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };

    let mut dib_bits: *mut c_void = std::ptr::null_mut();
    let hbmp = CreateDIBSection(
        hdc,
        &bmi,
        DIB_RGB_COLORS,
        &mut dib_bits,
        std::ptr::null_mut(),
        0,
    );
    if hbmp.is_null() || dib_bits.is_null() {
        DeleteDC(hdc);
        return None;
    }

    let old_bmp = SelectObject(hdc, hbmp);
    let total_pixels = (FONT_ATLAS_WIDTH as usize) * (FONT_ATLAS_HEIGHT as usize);
    std::ptr::write_bytes(dib_bits as *mut u8, 0, total_pixels * 4);

    let wide_face = encode_wide_nul(face);
    let hfont = CreateFontW(
        -pixel_height,
        0,
        0,
        0,
        FW_NORMAL as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_TT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        ANTIALIASED_QUALITY as u32,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        wide_face.as_ptr(),
    );
    if hfont.is_null() {
        SelectObject(hdc, old_bmp);
        DeleteObject(hbmp);
        DeleteDC(hdc);
        return None;
    }

    let old_font = SelectObject(hdc, hfont);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, 0x00FF_FFFF);

    let mut tm: TEXTMETRICW = std::mem::zeroed();
    if GetTextMetricsW(hdc, &mut tm) == 0 || tm.tmHeight <= 0 {
        SelectObject(hdc, old_font);
        SelectObject(hdc, old_bmp);
        DeleteObject(hfont);
        DeleteObject(hbmp);
        DeleteDC(hdc);
        return None;
    }

    let glyph_h = (tm.tmHeight + 2).max(1);
    let row_step = glyph_h + 2;
    let inv_w = 1.0f32 / (FONT_ATLAS_WIDTH as f32);
    let inv_h = 1.0f32 / (FONT_ATLAS_HEIGHT as f32);

    let charset = overlay_font_charset();
    let mut glyphs = HashMap::with_capacity(charset.len());
    let mut pen_x: i32 = 2;
    let mut pen_y: i32 = 2;

    for ch in charset {
        let code = ch as u32;
        let utf16 = [code as u16];
        let mut abc = ABC {
            abcA: 0,
            abcB: 0,
            abcC: 0,
        };
        let (a_bear, b_width, advance) = if GetCharABCWidthsW(hdc, code, code, &mut abc) != 0 {
            let adv = (abc.abcA + (abc.abcB as i32) + abc.abcC).max(1);
            (abc.abcA, (abc.abcB as i32).max(0), adv)
        } else {
            let mut sz = SIZE { cx: 0, cy: 0 };
            if GetTextExtentPoint32W(hdc, utf16.as_ptr(), 1, &mut sz) != 0 && sz.cx > 0 {
                (0, sz.cx, sz.cx)
            } else {
                (0, pixel_height / 2, pixel_height / 2)
            }
        };

        if ch == ' ' || b_width == 0 {
            glyphs.insert(
                ch,
                GlyphMetric {
                    u0: 0.0,
                    v0: 0.0,
                    u1: 0.0,
                    v1: 0.0,
                    x_off: 0.0,
                    y_off: 0.0,
                    w: 0.0,
                    h: 0.0,
                    advance: advance as f32,
                },
            );
            continue;
        }

        // 1px horizontal/vertical safety pad around glyph black box for smooth AA edges.
        let cell_w = b_width + 2;
        if pen_x + cell_w + 2 >= FONT_ATLAS_WIDTH as i32 {
            pen_x = 2;
            pen_y += row_step;
        }
        if pen_y + glyph_h + 2 >= FONT_ATLAS_HEIGHT as i32 {
            break;
        }

        let draw_x = pen_x - a_bear + 1;
        let draw_y = pen_y + 1;
        let _ = ExtTextOutW(
            hdc,
            draw_x,
            draw_y,
            0,
            std::ptr::null(),
            utf16.as_ptr(),
            1,
            std::ptr::null(),
        );

        glyphs.insert(
            ch,
            GlyphMetric {
                u0: (pen_x as f32) * inv_w,
                v0: (pen_y as f32) * inv_h,
                u1: ((pen_x + cell_w) as f32) * inv_w,
                v1: ((pen_y + glyph_h) as f32) * inv_h,
                x_off: (a_bear - 1) as f32,
                y_off: -1.0,
                w: cell_w as f32,
                h: glyph_h as f32,
                advance: advance as f32,
            },
        );
        pen_x += cell_w + 2;
    }

    let src = std::slice::from_raw_parts(dib_bits as *const u32, total_pixels);
    let mut pixels_argb = vec![0u32; total_pixels];
    let mut lit_pixels = 0usize;
    for (dst, &px) in pixels_argb.iter_mut().zip(src.iter()) {
        let r = (px >> 16) & 0xFF;
        let g = (px >> 8) & 0xFF;
        let b = px & 0xFF;
        let cov = r.max(g).max(b);
        if cov != 0 {
            lit_pixels += 1;
            *dst = (cov << 24) | 0x00FF_FFFF;
        } else {
            *dst = 0x00FF_FFFF;
        }
    }

    SelectObject(hdc, old_font);
    SelectObject(hdc, old_bmp);
    DeleteObject(hfont);
    DeleteObject(hbmp);
    DeleteDC(hdc);

    if lit_pixels == 0 || glyphs.len() < 90 {
        return None;
    }

    Some(CpuFontAtlas {
        face_name: face,
        width: FONT_ATLAS_WIDTH,
        height: FONT_ATLAS_HEIGHT,
        line_height: tm.tmHeight as f32,
        ascent: tm.tmAscent as f32,
        glyphs,
        pixels_argb,
    })
}

pub struct TtfFontAtlas {
    texture: *mut IDirect3DTexture9,
    line_height: f32,
    glyphs: HashMap<char, GlyphMetric>,
    face_name: &'static str,
}

unsafe impl Send for TtfFontAtlas {}

impl TtfFontAtlas {
    pub unsafe fn create(dev: *mut IDirect3DDevice9, pixel_height: i32) -> Option<Self> {
        if dev.is_null() {
            return None;
        }
        let cpu = bake_ttf_atlas_cpu(pixel_height)?;
        let mut tex: *mut IDirect3DTexture9 = std::ptr::null_mut();
        if failed(dev_create_texture(
            dev,
            cpu.width,
            cpu.height,
            1,
            0,
            D3DFMT_A8R8G8B8,
            D3DPOOL_MANAGED,
            &mut tex,
            std::ptr::null_mut(),
        )) || tex.is_null()
        {
            log_msg!("[V60-FONT] CreateTexture failed; falling back to 5x7 bitmap font\n");
            return None;
        }
        let mut locked = D3DLOCKED_RECT::default();
        if failed(tex_lock_rect(tex, 0, &mut locked, std::ptr::null(), 0))
            || locked.p_bits.is_null()
        {
            com_release(tex);
            log_msg!("[V60-FONT] LockRect failed; falling back to 5x7 bitmap font\n");
            return None;
        }
        for row in 0..cpu.height as usize {
            let src_row = &cpu.pixels_argb[row * (cpu.width as usize)..(row + 1) * (cpu.width as usize)];
            let dst_row = (locked.p_bits as *mut u8).add(row * (locked.pitch as usize)) as *mut u32;
            std::ptr::copy_nonoverlapping(src_row.as_ptr(), dst_row, cpu.width as usize);
        }
        let _ = tex_unlock_rect(tex, 0);
        log_msg!(
            "[V60-FONT] Baked system TTF '{}' {}px ({}x{}, {} glyphs Latin+Cyrillic)\n",
            cpu.face_name,
            pixel_height,
            cpu.width,
            cpu.height,
            cpu.glyphs.len()
        );
        Some(Self {
            texture: tex,
            line_height: cpu.line_height,
            glyphs: cpu.glyphs,
            face_name: cpu.face_name,
        })
    }

    #[inline]
    pub fn texture(&self) -> *mut IDirect3DTexture9 {
        self.texture
    }

    #[inline]
    pub fn line_height(&self) -> f32 {
        self.line_height
    }

    #[inline]
    pub fn face_name(&self) -> &'static str {
        self.face_name
    }

    #[inline]
    pub fn glyph(&self, ch: char) -> Option<&GlyphMetric> {
        self.glyphs.get(&ch).or_else(|| self.glyphs.get(&'?'))
    }

    pub fn measure_width(&self, s: &str, scale: f32) -> f32 {
        let mut w = 0.0f32;
        for ch in s.chars() {
            if let Some(g) = self.glyph(ch) {
                w += g.advance * scale;
            }
        }
        w
    }

    pub unsafe fn release(&mut self) {
        if !self.texture.is_null() {
            com_release(self.texture);
            self.texture = std::ptr::null_mut();
        }
    }
}

impl Drop for TtfFontAtlas {
    fn drop(&mut self) {
        unsafe { self.release() };
    }
}
