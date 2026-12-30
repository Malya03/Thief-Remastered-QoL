// SPDX-License-Identifier: MPL-2.0
//! Reading a PE image: the game's exe as Windows mapped it (the game DLL's view, see
//! thief-mousefix's ffi.rs) or as its file maps it ([`FileImage`], for the tests and mftest).

/// A mapped PE image, read by RVA.
pub trait Image {
    /// The address the image's absolute pointers are relative to: where it is loaded, or for a file its
    /// preferred base (the file's pointers are not relocated).
    fn base(&self) -> u64;
    /// Copies `out.len()` bytes from `rva`; false if they are not all inside the image.
    fn read(&self, rva: u32, out: &mut [u8]) -> bool;
    /// The bytes of a code section, for the signature scan; only code, which nothing writes meanwhile.
    fn code(&self, rva: u32, len: u32) -> Option<&[u8]>;
}

/// Reads a little-endian value of N bytes.
fn read_n<const N: usize>(img: &(impl Image + ?Sized), rva: u32) -> Option<[u8; N]> {
    let mut b = [0; N];
    img.read(rva, &mut b).then_some(b)
}

/// A byte at `rva`.
pub fn u8_at(img: &(impl Image + ?Sized), rva: u32) -> Option<u8> {
    read_n::<1>(img, rva).map(|[b]| b)
}
/// A u16 at `rva`.
pub fn u16_at(img: &(impl Image + ?Sized), rva: u32) -> Option<u16> {
    read_n(img, rva).map(u16::from_le_bytes)
}
/// A u32 at `rva`.
pub fn u32_at(img: &(impl Image + ?Sized), rva: u32) -> Option<u32> {
    read_n(img, rva).map(u32::from_le_bytes)
}
/// An i32 at `rva`.
pub fn i32_at(img: &(impl Image + ?Sized), rva: u32) -> Option<i32> {
    read_n(img, rva).map(i32::from_le_bytes)
}
/// An i8 at `rva`.
pub fn i8_at(img: &(impl Image + ?Sized), rva: u32) -> Option<i8> {
    read_n(img, rva).map(i8::from_le_bytes)
}
/// A u64 at `rva`.
pub fn u64_at(img: &(impl Image + ?Sized), rva: u32) -> Option<u64> {
    read_n(img, rva).map(u64::from_le_bytes)
}
/// A double at `rva`.
pub fn f64_at(img: &(impl Image + ?Sized), rva: u32) -> Option<f64> {
    read_n(img, rva).map(f64::from_le_bytes)
}
/// A pointer at `rva`, as the RVA it points to (may be outside the image).
pub fn ptr_rva(img: &(impl Image + ?Sized), rva: u32) -> Option<i64> {
    u64_at(img, rva).map(|p| i64::from_ne_bytes(p.wrapping_sub(img.base()).to_ne_bytes()))
}
/// The NUL-terminated string at `rva`, at most `max` bytes.
pub fn cstr_at(img: &(impl Image + ?Sized), rva: u32, max: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for i in 0..max {
        match u8_at(img, rva.checked_add(i)?)? {
            0 => return Some(out),
            c => out.push(c),
        }
    }
    None
}

/// Section flags.
pub const SCN_EXECUTE: u32 = 0x2000_0000;
/// Section flags.
pub const SCN_READ: u32 = 0x4000_0000;

/// A section header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Its name, NUL-padded.
    pub name: [u8; 8],
    /// Its RVA.
    pub va: u32,
    /// Its size in memory.
    pub vsize: u32,
    /// Where its bytes are in the file.
    pub raw_ptr: u32,
    /// How many bytes the file has of it.
    pub raw_size: u32,
    /// IMAGE_SCN_*.
    pub characteristics: u32,
}

/// What the mod reads of the PE headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Headers {
    /// The preferred base.
    pub image_base: u64,
    /// The size mapped.
    pub size_of_image: u32,
    /// The size of the headers.
    pub size_of_headers: u32,
    /// The link time stamp (identifies the build).
    pub time_stamp: u32,
    /// The import directory: RVA, size.
    pub imports: (u32, u32),
    /// The base relocation directory: RVA, size.
    pub relocs: (u32, u32),
    /// The sections.
    pub sections: Vec<Section>,
}

impl Headers {
    /// Reads the headers of a 64-bit PE image.
    pub fn read(img: &(impl Image + ?Sized)) -> Option<Headers> {
        let pe = u32_at(img, 0x3c)?;
        if u32_at(img, pe)? != 0x4550 {
            return None;
        }
        let count = u16_at(img, pe + 6)?;
        let opt = pe + 24;
        if u16_at(img, opt)? != 0x20b {
            return None;
        }
        let dir = |i: u32| Some((u32_at(img, opt + 112 + 8 * i)?, u32_at(img, opt + 116 + 8 * i)?));
        let first = opt + u32::from(u16_at(img, pe + 20)?);
        let sections = (0..u32::from(count))
            .map(|i| {
                let s = first + 40 * i;
                Some(Section {
                    name: read_n(img, s)?,
                    vsize: u32_at(img, s + 8)?,
                    va: u32_at(img, s + 12)?,
                    raw_size: u32_at(img, s + 16)?,
                    raw_ptr: u32_at(img, s + 20)?,
                    characteristics: u32_at(img, s + 36)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Headers {
            image_base: u64_at(img, opt + 24)?,
            size_of_image: u32_at(img, opt + 56)?,
            size_of_headers: u32_at(img, opt + 60)?,
            time_stamp: u32_at(img, pe + 8)?,
            imports: dir(1)?,
            relocs: dir(5)?,
            sections,
        })
    }

    /// The section `rva` is in.
    #[must_use]
    pub fn section_of(&self, rva: i64) -> Option<&Section> {
        self.sections.iter().find(|s| rva >= i64::from(s.va) && rva < i64::from(s.va) + i64::from(s.vsize))
    }

    /// Whether `rva` is in code.
    #[must_use]
    pub fn in_code(&self, rva: i64) -> bool {
        self.section_of(rva).is_some_and(|s| s.characteristics & SCN_EXECUTE != 0)
    }

    /// Whether `rva` is in data: readable, not code.
    #[must_use]
    pub fn in_data(&self, rva: i64) -> bool {
        self.section_of(rva).is_some_and(|s| s.characteristics & SCN_READ != 0 && s.characteristics & SCN_EXECUTE == 0)
    }

    /// The .text section.
    #[must_use]
    pub fn text(&self) -> Option<&Section> {
        self.sections.iter().find(|s| &s.name == b".text\0\0\0")
    }

    /// The data sections (readable, not code).
    pub fn data(&self) -> impl Iterator<Item = &Section> {
        self.sections.iter().filter(|s| self.in_data(i64::from(s.va)))
    }
}

/// The import address table slot of `dll`!`name` (the DLL name in any case), as an RVA.
#[must_use]
pub fn find_import(img: &(impl Image + ?Sized), hdr: &Headers, dll: &str, name: &str) -> Option<u32> {
    if hdr.imports.0 == 0 {
        return None;
    }
    for d in (0u32..).map(|i: u32| hdr.imports.0.checked_add(i.checked_mul(20)?)) {
        let d = d?;
        let dll_name = u32_at(img, d + 12)?;
        if dll_name == 0 {
            return None;
        }
        if !cstr_at(img, dll_name, 260)?.eq_ignore_ascii_case(dll.as_bytes()) {
            continue;
        }
        let first = u32_at(img, d + 16)?;
        let names = match u32_at(img, d)? {
            0 => first,
            n => n,
        };
        for i in 0u32.. {
            let thunk = u64_at(img, names.checked_add(i.checked_mul(8)?)?)?;
            if thunk == 0 {
                break;
            }
            let Ok(hint) = u32::try_from(thunk) else { continue }; // bit 63: imported by ordinal, no name
            if cstr_at(img, hint.checked_add(2)?, 512)? == name.as_bytes() {
                return first.checked_add(i.checked_mul(8)?);
            }
        }
    }
    None
}

/// A PE file mapped as Windows maps it (sections at their RVAs, the rest zero), with no relocation:
/// its pointers are relative to its preferred base.
#[derive(Debug)]
pub struct FileImage {
    mem: Vec<u8>,
    base: u64,
}

/// The file itself, read as an image where RVAs are file offsets (true of the headers).
pub(crate) struct RawFile<'a>(pub(crate) &'a [u8]);

impl Image for RawFile<'_> {
    fn base(&self) -> u64 {
        0
    }
    fn read(&self, rva: u32, out: &mut [u8]) -> bool {
        read_slice(self.0, rva, out)
    }
    fn code(&self, _: u32, _: u32) -> Option<&[u8]> {
        None
    }
}

fn read_slice(mem: &[u8], rva: u32, out: &mut [u8]) -> bool {
    let Ok(start) = usize::try_from(rva) else { return false };
    match start.checked_add(out.len()).and_then(|end| mem.get(start..end)) {
        Some(src) => {
            out.copy_from_slice(src);
            true
        }
        None => false,
    }
}

impl FileImage {
    /// Maps a PE file's bytes; `None` if it is not a 64-bit PE file.
    #[must_use]
    pub fn new(file: &[u8]) -> Option<FileImage> {
        let hdr = Headers::read(&RawFile(file))?;
        let mut mem = vec![0; usize::try_from(hdr.size_of_image).ok()?];
        let head = usize::try_from(hdr.size_of_headers).ok()?;
        mem.get_mut(..head)?.copy_from_slice(file.get(..head)?);
        for s in &hdr.sections {
            let n = usize::try_from(s.raw_size.min(hdr.size_of_image.saturating_sub(s.va))).ok()?;
            let (from, to) = (usize::try_from(s.raw_ptr).ok()?, usize::try_from(s.va).ok()?);
            let src = file.get(from..from.checked_add(n)?.min(file.len()))?;
            mem.get_mut(to..to.checked_add(src.len())?)?.copy_from_slice(src);
        }
        Some(FileImage { mem, base: hdr.image_base })
    }
}

impl Image for FileImage {
    fn base(&self) -> u64 {
        self.base
    }
    fn read(&self, rva: u32, out: &mut [u8]) -> bool {
        read_slice(&self.mem, rva, out)
    }
    fn code(&self, rva: u32, len: u32) -> Option<&[u8]> {
        let start = usize::try_from(rva).ok()?;
        self.mem.get(start..start.checked_add(usize::try_from(len).ok()?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_by_ordinal_hides_no_name() {
        let mut m = vec![0u8; 0x100];
        let mut put = |at: usize, b: &[u8]| m.get_mut(at..at + b.len()).unwrap().copy_from_slice(b);
        put(0x10, &0x40u32.to_le_bytes()); // names
        put(0x1c, &0x80u32.to_le_bytes()); // DLL name
        put(0x20, &0xc0u32.to_le_bytes()); // addresses
        put(0x40, &(1u64 << 63 | 7).to_le_bytes());
        put(0x48, &0x90u64.to_le_bytes());
        put(0x80, b"USER32.dll");
        put(0x92, b"GetRawInputBuffer");
        let hdr = Headers {
            image_base: 0, size_of_image: 0x100, size_of_headers: 0, time_stamp: 0, imports: (0x10, 40), relocs: (0, 0),
            sections: Vec::new(),
        };
        assert_eq!(find_import(&RawFile(&m), &hdr, "user32.DLL", "GetRawInputBuffer"), Some(0xc8));
        assert_eq!(find_import(&RawFile(&m), &hdr, "USER32.dll", "GetFocus"), None);
    }
}
