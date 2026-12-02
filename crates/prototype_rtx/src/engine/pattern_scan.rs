use std::ffi::c_void;
use std::mem::{size_of, MaybeUninit};
use std::ops::Range;

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_IMAGE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY,
};

use crate::log_msg;

const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

unsafe extern "C" {
    fn memchr(buffer: *const c_void, byte: std::ffi::c_int, len: usize) -> *const c_void;
}

fn find_byte(bytes: &[u8], byte: u8) -> Option<usize> {
    // memchr returns null or a pointer into the supplied slice.
    let ptr = unsafe { memchr(bytes.as_ptr().cast(), byte.into(), bytes.len()) };
    (!ptr.is_null()).then(|| ptr.addr() - bytes.as_ptr().addr())
}

struct Pattern {
    bytes: Vec<Option<u8>>,
    anchor: Vec<u8>,
    anchor_offset: usize,
}

impl Pattern {
    fn parse(signature: &str) -> Option<Self> {
        let bytes = signature
            .split_ascii_whitespace()
            .map(|token| match token {
                "?" | "??" => Some(None),
                token if token.len() == 2 => u8::from_str_radix(token, 16).ok().map(Some),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let (anchor_offset, fixed) = bytes
            .split(|byte| byte.is_none())
            .scan(0, |offset, fixed| {
                let start = *offset;
                *offset += fixed.len() + 1;
                Some((start, fixed))
            })
            .max_by_key(|(_, fixed)| fixed.len())?;
        if fixed.is_empty() {
            return None;
        }
        let anchor = fixed.iter().copied().flatten().collect();
        Some(Self {
            bytes,
            anchor,
            anchor_offset,
        })
    }

    fn matching_offsets<'a>(&'a self, text: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
        let candidate_count = text
            .len()
            .checked_sub(self.bytes.len())
            .map_or(0, |last| last + 1);
        let end = self.anchor_offset + candidate_count;
        let mut cursor = self.anchor_offset;
        std::iter::from_fn(move || loop {
            // Skip directly to the next anchor candidate rather than comparing
            // slices at every byte of the executable section.
            let anchor_at = cursor + find_byte(text.get(cursor..end)?, self.anchor[0])?;
            cursor = anchor_at + 1;
            let start = anchor_at - self.anchor_offset;
            if text[anchor_at..anchor_at + self.anchor.len()] != self.anchor {
                continue;
            }
            let window = &text[start..start + self.bytes.len()];
            if self
                .bytes
                .iter()
                .zip(window)
                .all(|(expected, actual)| expected.is_none_or(|expected| expected == *actual))
            {
                return Some(start);
            }
        })
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

struct Image {
    base: usize,
}

impl Image {
    fn query(&self, offset: usize) -> Option<(usize, u32)> {
        let address = self.base.checked_add(offset)?;
        let mut info = MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
        let size = size_of::<MEMORY_BASIC_INFORMATION>();
        if unsafe { VirtualQuery(address as *const c_void, info.as_mut_ptr(), size) } != size {
            return None;
        }
        let info = unsafe { info.assume_init() };
        if info.AllocationBase as usize != self.base || info.Type != MEM_IMAGE {
            return None;
        }
        let end = (info.BaseAddress as usize).checked_add(info.RegionSize)?;
        if end <= address {
            return None;
        }
        let protection = if info.State == MEM_COMMIT && info.Protect & PAGE_GUARD == 0 {
            info.Protect & 0xff
        } else {
            0
        };
        Some((end.checked_sub(self.base)?, protection))
    }

    fn readable(&self, offset: usize, len: usize) -> Option<&[u8]> {
        let end = offset.checked_add(len)?;
        let mut cursor = offset;
        while cursor < end {
            let (next, protection) = self.query(cursor)?;
            if !matches!(
                protection,
                PAGE_READONLY
                    | PAGE_READWRITE
                    | PAGE_WRITECOPY
                    | PAGE_EXECUTE_READ
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY
            ) {
                return None;
            }
            cursor = next;
        }
        Some(unsafe { self.bytes(offset..end) })
    }

    // The caller has checked every page of this span belongs to the image and is readable.
    unsafe fn bytes(&self, range: Range<usize>) -> &[u8] {
        unsafe { std::slice::from_raw_parts((self.base + range.start) as *const u8, range.len()) }
    }

    fn executable_ranges(&self) -> Option<Vec<Range<usize>>> {
        let dos = self.readable(0, 0x40)?;
        if dos.get(..2)? != b"MZ" {
            return None;
        }
        let pe_offset = read_u32(dos, 0x3c)? as usize;
        let pe = self.readable(pe_offset, 24)?;
        if pe.get(..4)? != b"PE\0\0" || read_u16(pe, 4)? != 0x14c {
            return None;
        }
        let sections = usize::from(read_u16(pe, 6)?);
        let optional_size = usize::from(read_u16(pe, 20)?);
        if !(1..=96).contains(&sections) || optional_size < 64 {
            return None;
        }
        let optional_offset = pe_offset.checked_add(24)?;
        let optional = self.readable(optional_offset, optional_size)?;
        if read_u16(optional, 0)? != 0x10b {
            return None;
        }
        let image_size = read_u32(optional, 56)? as usize;
        let header_size = read_u32(optional, 60)? as usize;
        let table_offset = optional_offset.checked_add(optional_size)?;
        let table_size = sections * 40;
        if table_offset.checked_add(table_size)? > header_size
            || header_size > image_size
            || image_size > isize::MAX as usize
        {
            return None;
        }
        let table = self.readable(table_offset, table_size)?;
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for section in table.chunks_exact(40) {
            if read_u32(section, 36)? & IMAGE_SCN_MEM_EXECUTE == 0 {
                continue;
            }
            let virtual_size = read_u32(section, 8)? as usize;
            let size = if virtual_size == 0 {
                read_u32(section, 16)? as usize
            } else {
                virtual_size
            };
            let start = read_u32(section, 12)? as usize;
            let end = start.checked_add(size)?;
            if start < header_size || end > image_size {
                return None;
            }
            let mut cursor = start;
            let mut span_start = None;
            while cursor < end {
                let (next, protection) = self.query(cursor)?;
                if matches!(
                    protection,
                    PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
                ) {
                    span_start.get_or_insert(cursor);
                } else if let Some(start) = span_start.take() {
                    ranges.push(start..cursor);
                }
                cursor = next.min(end);
            }
            if let Some(start) = span_start {
                ranges.push(start..end);
            }
        }
        (!ranges.is_empty()).then_some(ranges)
    }
}

// The absolute operand decoded from the matched instruction must point to a
// writable data cell in this image, even when the DLL was rebased.
pub(super) fn writable_image_cell(module: HMODULE, address: usize) -> bool {
    let image = Image { base: module as usize };
    let Some(offset) = address.checked_sub(image.base) else { return false };
    let Some((end, protection)) = image.query(offset) else { return false };
    address % size_of::<usize>() == 0
        && end - offset >= size_of::<usize>()
        && matches!(protection, PAGE_READWRITE | PAGE_WRITECOPY)
}

fn unique_match(regions: &[(usize, &[u8])], alternatives: &[Pattern]) -> Result<Option<usize>, ()> {
    let mut unique = None;
    for &(rva, text) in regions {
        for pattern in alternatives {
            for offset in pattern.matching_offsets(text) {
                let matched = rva + offset;
                if unique.is_some_and(|previous| previous != matched) {
                    return Err(());
                }
                unique = Some(matched);
            }
        }
    }
    Ok(unique)
}

pub(super) fn scan(module: HMODULE, patterns: &[(&str, &[&str])]) -> Option<Vec<Option<usize>>> {
    if module.is_null() {
        return None;
    }
    let image = Image {
        base: module as usize,
    };
    let ranges = image.executable_ranges()?;
    let regions: Vec<_> = ranges
        .into_iter()
        .map(|range| (range.start, unsafe { image.bytes(range) }))
        .collect();
    Some(
        patterns
            .iter()
            .map(|&(name, signatures)| {
                let Some(alternatives) = signatures
                    .iter()
                    .map(|sig| Pattern::parse(sig))
                    .collect::<Option<Vec<_>>>()
                else {
                    log_msg!("[ENGINE-SCAN] {} has an invalid signature\n", name);
                    return None;
                };
                match unique_match(&regions, &alternatives) {
                    Ok(Some(rva)) => {
                        log_msg!("[ENGINE-SCAN] {} resolved at RVA {:#X}\n", name, rva);
                        Some(rva)
                    }
                    Ok(None) => {
                        log_msg!("[ENGINE-SCAN] {} signature not found\n", name);
                        None
                    }
                    Err(()) => {
                        log_msg!("[ENGINE-SCAN] {} signatures matched multiple sites\n", name);
                        None
                    }
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_only_full_windows() {
        let pattern = Pattern::parse("?? AA BB ? CC").unwrap();
        let bytes = [0xaa, 0xbb, 0, 0xcc, 0xaa, 0xbb, 1, 0xcc, 0xaa, 0xbb];
        assert_eq!(pattern.matching_offsets(&bytes).collect::<Vec<_>>(), [3]);
        assert!(Pattern::parse("? ??").is_none());
        assert!(Pattern::parse("AB Z0").is_none());
    }

    #[test]
    fn overlapping_alternatives_count_once_but_distinct_sites_are_ambiguous() {
        let alternatives = [
            Pattern::parse("AA ?? CC").unwrap(),
            Pattern::parse("AA BB CC").unwrap(),
        ];
        let first = &[0xaa, 0xbb, 0xcc];
        let second = &[0xaa, 0x10, 0xcc];
        assert_eq!(
            unique_match(&[(0x1000, first)], &alternatives),
            Ok(Some(0x1000))
        );
        assert_eq!(
            unique_match(&[(0x1000, first), (0x2000, second)], &alternatives),
            Err(())
        );
        assert_eq!(
            unique_match(
                &[(0x1000, &first[..2]), (0x1002, &first[2..])],
                &alternatives
            ),
            Ok(None)
        );
    }
}
