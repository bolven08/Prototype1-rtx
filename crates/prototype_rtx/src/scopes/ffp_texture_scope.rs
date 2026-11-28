use crate::ffi::d3d9::{
    com_release, dev_get_texture, dev_set_texture, IDirect3DBaseTexture9, IDirect3DDevice9,
};

pub trait TextureHandle: Copy {
    fn null() -> Self;
    fn is_null(self) -> bool;
    unsafe fn release(self);
}

impl TextureHandle for *mut IDirect3DBaseTexture9 {
    #[inline]
    fn null() -> Self {
        std::ptr::null_mut()
    }
    #[inline]
    fn is_null(self) -> bool {
        self.is_null()
    }
    #[inline]
    unsafe fn release(self) {
        com_release(self);
    }
}

pub trait TextureSlotDevice {
    type Tex: TextureHandle;
    fn get_texture(&mut self, stage: u32, out: &mut Self::Tex) -> i32;
    fn set_texture(&mut self, stage: u32, tex: Self::Tex) -> i32;
}

impl TextureSlotDevice for *mut IDirect3DDevice9 {
    type Tex = *mut IDirect3DBaseTexture9;
    #[inline]
    fn get_texture(&mut self, stage: u32, out: &mut Self::Tex) -> i32 {
        unsafe { dev_get_texture(*self, stage, out) }
    }
    #[inline]
    fn set_texture(&mut self, stage: u32, tex: Self::Tex) -> i32 {
        unsafe { dev_set_texture(*self, stage, tex) }
    }
}

pub struct SingleTextureScope<D: TextureSlotDevice> {
    device: D,
    textures: [D::Tex; 7],
    mask: u32,
    active: bool,
}

impl<D: TextureSlotDevice> SingleTextureScope<D> {
    pub fn new(device: D) -> Self {
        Self {
            device,
            textures: [D::Tex::null(); 7],
            mask: 0,
            active: false,
        }
    }

    pub fn apply(&mut self) -> bool {
        if self.active {
            return true;
        }
        for i in 1..8u32 {
            if self.device.get_texture(i, &mut self.textures[(i - 1) as usize]) < 0 {
                self.restore();
                return false;
            }
        }
        for i in 1..8u32 {
            if !self.textures[(i - 1) as usize].is_null() {
                self.mask |= 1u32 << i;
                if self.device.set_texture(i, D::Tex::null()) < 0 {
                    self.restore();
                    return false;
                }
            }
        }
        self.active = true;
        true
    }

    pub fn restore(&mut self) {
        for i in 1..8u32 {
            let idx = (i - 1) as usize;
            if (self.mask & (1u32 << i)) != 0 {
                self.device.set_texture(i, self.textures[idx]);
            }
            if !self.textures[idx].is_null() {
                unsafe { self.textures[idx].release() };
            }
            self.textures[idx] = D::Tex::null();
        }
        self.mask = 0;
        self.active = false;
    }

    #[inline]
    pub fn mask(&self) -> u32 {
        self.mask
    }
}

impl<D: TextureSlotDevice> Drop for SingleTextureScope<D> {
    fn drop(&mut self) {
        self.restore();
    }
}
