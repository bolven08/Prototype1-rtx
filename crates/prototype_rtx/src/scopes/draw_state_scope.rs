use crate::ffi::d3d9::{
    dev_get_texture_stage_state, dev_get_transform, dev_set_texture_stage_state, dev_set_transform,
    succeeded, D3DMATRIX, D3DTEXTURESTAGESTATETYPE, D3DTRANSFORMSTATETYPE, D3DTSS_TEXCOORDINDEX,
    D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_DISABLE, D3DTS_PROJECTION, D3DTS_TEXTURE0, D3DTS_VIEW,
    D3DTS_WORLD, DWORD, HRESULT, IDirect3DDevice9,
};
use crate::math::matrix;

pub trait TransformDevice {
    fn get_transform(&mut self, state: D3DTRANSFORMSTATETYPE, out: &mut D3DMATRIX) -> HRESULT;
    fn set_transform(&mut self, state: D3DTRANSFORMSTATETYPE, value: &D3DMATRIX) -> HRESULT;
}

pub trait TexCoordDevice: TransformDevice {
    fn get_texture_stage_state(
        &mut self,
        stage: DWORD,
        ts_type: D3DTEXTURESTAGESTATETYPE,
        out: &mut DWORD,
    ) -> HRESULT;
    fn set_texture_stage_state(
        &mut self,
        stage: DWORD,
        ts_type: D3DTEXTURESTAGESTATETYPE,
        value: DWORD,
    ) -> HRESULT;
}

impl TransformDevice for *mut IDirect3DDevice9 {
    #[inline]
    fn get_transform(&mut self, state: D3DTRANSFORMSTATETYPE, out: &mut D3DMATRIX) -> HRESULT {
        unsafe { dev_get_transform(*self, state, out) }
    }

    #[inline]
    fn set_transform(&mut self, state: D3DTRANSFORMSTATETYPE, value: &D3DMATRIX) -> HRESULT {
        unsafe { dev_set_transform(*self, state, value) }
    }
}

impl TexCoordDevice for *mut IDirect3DDevice9 {
    #[inline]
    fn get_texture_stage_state(
        &mut self,
        stage: DWORD,
        ts_type: D3DTEXTURESTAGESTATETYPE,
        out: &mut DWORD,
    ) -> HRESULT {
        unsafe { dev_get_texture_stage_state(*self, stage, ts_type, out) }
    }

    #[inline]
    fn set_texture_stage_state(
        &mut self,
        stage: DWORD,
        ts_type: D3DTEXTURESTAGESTATETYPE,
        value: DWORD,
    ) -> HRESULT {
        unsafe { dev_set_texture_stage_state(*self, stage, ts_type, value) }
    }
}

const BIT_WORLD: u32 = 1;
const BIT_VIEW: u32 = 2;
const BIT_PROJECTION: u32 = 4;

pub struct CameraTransformScope<D: TransformDevice> {
    device: D,
    world: D3DMATRIX,
    view: D3DMATRIX,
    projection: D3DMATRIX,
    attempted: u32,
    pub avoided_writes: u32,
}

impl<D: TransformDevice> CameraTransformScope<D> {
    pub fn new(device: D) -> Self {
        Self {
            device,
            world: D3DMATRIX::default(),
            view: D3DMATRIX::default(),
            projection: D3DMATRIX::default(),
            attempted: 0,
            avoided_writes: 0,
        }
    }

    pub fn save(&mut self) -> bool {
        succeeded(self.device.get_transform(D3DTS_WORLD, &mut self.world))
            && succeeded(self.device.get_transform(D3DTS_VIEW, &mut self.view))
            && succeeded(
                self.device
                    .get_transform(D3DTS_PROJECTION, &mut self.projection),
            )
    }

    pub fn apply(
        &mut self,
        view: &D3DMATRIX,
        projection: &D3DMATRIX,
        world: &D3DMATRIX,
        skip_identical: bool,
    ) -> bool {
        let v = self.set_one(D3DTS_VIEW, self.view, view, BIT_VIEW, skip_identical);
        let p = self.set_one(
            D3DTS_PROJECTION,
            self.projection,
            projection,
            BIT_PROJECTION,
            skip_identical,
        );
        let w = self.set_one(D3DTS_WORLD, self.world, world, BIT_WORLD, skip_identical);
        v && p && w
    }

    pub fn restore(&mut self) {
        self.restore_one(D3DTS_WORLD, self.world, BIT_WORLD);
        self.restore_one(D3DTS_VIEW, self.view, BIT_VIEW);
        self.restore_one(D3DTS_PROJECTION, self.projection, BIT_PROJECTION);
    }

    fn set_one(
        &mut self,
        state: D3DTRANSFORMSTATETYPE,
        old: D3DMATRIX,
        desired: &D3DMATRIX,
        bit: u32,
        skip_identical: bool,
    ) -> bool {
        if skip_identical && matrix::bytes_eq(&old, desired) {
            self.avoided_writes += 2;
            return true;
        }
        self.attempted |= bit;
        succeeded(self.device.set_transform(state, desired))
    }

    fn restore_one(&mut self, state: D3DTRANSFORMSTATETYPE, old: D3DMATRIX, bit: u32) {
        if (self.attempted & bit) != 0 && succeeded(self.device.set_transform(state, &old)) {
            self.attempted &= !bit;
        }
    }
}

impl<D: TransformDevice> Drop for CameraTransformScope<D> {
    fn drop(&mut self) {
        self.restore();
    }
}

pub struct TextureCoordinatesScope<D: TexCoordDevice> {
    device: D,
    index: DWORD,
    flags: DWORD,
    matrix: D3DMATRIX,
    changed: u32,
    pub avoided: u32,
}

impl<D: TexCoordDevice> TextureCoordinatesScope<D> {
    pub fn new(device: D) -> Self {
        Self {
            device,
            index: 0,
            flags: 0,
            matrix: D3DMATRIX::default(),
            changed: 0,
            avoided: 0,
        }
    }

    pub fn apply(&mut self, index: DWORD, elide: bool) -> bool {
        if self
            .device
            .get_texture_stage_state(0, D3DTSS_TEXCOORDINDEX, &mut self.index)
            < 0
            || self
                .device
                .get_texture_stage_state(0, D3DTSS_TEXTURETRANSFORMFLAGS, &mut self.flags)
                < 0
            || self.device.get_transform(D3DTS_TEXTURE0, &mut self.matrix) < 0
        {
            return false;
        }
        let id = matrix::identity();
        let mut ok = true;
        if !elide || self.index != index {
            self.changed |= 1;
            ok = self
                .device
                .set_texture_stage_state(0, D3DTSS_TEXCOORDINDEX, index)
                >= 0
                && ok;
        } else {
            self.avoided += 2;
        }
        if !elide || self.flags != D3DTTFF_DISABLE {
            self.changed |= 2;
            ok = self.device.set_texture_stage_state(
                0,
                D3DTSS_TEXTURETRANSFORMFLAGS,
                D3DTTFF_DISABLE,
            ) >= 0
                && ok;
        } else {
            self.avoided += 2;
        }
        if !elide || !matrix::bytes_eq(&self.matrix, &id) {
            self.changed |= 4;
            ok = self.device.set_transform(D3DTS_TEXTURE0, &id) >= 0 && ok;
        } else {
            self.avoided += 2;
        }
        ok
    }

    pub fn restore(&mut self) {
        if (self.changed & 1) != 0 {
            self.device
                .set_texture_stage_state(0, D3DTSS_TEXCOORDINDEX, self.index);
        }
        if (self.changed & 2) != 0 {
            self.device
                .set_texture_stage_state(0, D3DTSS_TEXTURETRANSFORMFLAGS, self.flags);
        }
        if (self.changed & 4) != 0 {
            self.device.set_transform(D3DTS_TEXTURE0, &self.matrix);
        }
        self.changed = 0;
    }
}

impl<D: TexCoordDevice> Drop for TextureCoordinatesScope<D> {
    fn drop(&mut self) {
        self.restore();
    }
}
