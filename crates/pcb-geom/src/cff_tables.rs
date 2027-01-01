//! The parts of a CFF (version 1) table a glyph's charstring walk reads
//! (#4497): the glyphs' charstrings, the global subroutines and each
//! glyph's local subroutines. They are found here from the same table
//! bytes the face reader uses and read the way it reads them (ttf-parser
//! 0.25.1, `tables/cff`), so [`crate::cff_cost`] walks exactly the bytes
//! the reader will. A table the reader could not read gives no outlines
//! to draw, so only the reads it makes for the parts named here are
//! mirrored; the charset and the encoding are not read.
//!
//! Where the parts are is read once per face ([`CffLayout`]), every DICT
//! then and never again; the DICTs and FDSelect ranges the reader reads
//! again per string or per glyph are bounded ([`MAX_DICT_BYTES`],
//! [`MAX_FD_RANGES`]), and what it reads per glyph is charged to the
//! glyph. Rules: `docs/PCB_TOOLS.md`, "Fonts and inverted strings".

use ttf_parser::GlyphId;

use crate::truetype_glyphs::GlyphFault;

/// The most bytes a Top, Font or Private DICT may have. The reader reads
/// the Top DICT and a name-keyed face's Private DICT each time the face
/// is read (once per string), and a CID-keyed glyph's Font and Private
/// DICTs each time the glyph calls a local subroutine; real ones are a
/// few hundred bytes.
pub(crate) const MAX_DICT_BYTES: usize = 1024;

/// The most ranges a format 3 FDSelect may have: the reader scans them
/// for each CID-keyed glyph that calls a local subroutine.
pub(crate) const MAX_FD_RANGES: u16 = 4096;

/// The Font DICTs a glyph can name: FDSelect gives one byte.
const MAX_FONT_DICTS: u32 = 256;

/// The fault for a table the reader would not read, or this one cannot
/// follow: no outlines to draw.
const UNREAD: GlyphFault = GlyphFault::NoOutlines;

/// A byte reader under the face reader's rules: reads are checked against
/// the end, skips are not (a read past a skip then fails).
#[derive(Clone, Copy)]
pub(crate) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Bytes { data, at: 0 }
    }

    fn new_at(data: &'a [u8], at: usize) -> Option<Self> {
        (at <= data.len()).then_some(Bytes { data, at })
    }

    pub(crate) fn at_end(&self) -> bool {
        self.at >= self.data.len()
    }

    pub(crate) fn skip(&mut self, len: usize) {
        self.at = self.at.saturating_add(len);
    }

    pub(crate) fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(bytes)
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        Some(self.read_bytes(1)?[0])
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        let b = self.read_bytes(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    pub(crate) fn i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// A CFF INDEX: `count + 1` offsets of `size` bytes, then the data.
#[derive(Clone, Copy, Default)]
pub(crate) struct Index<'a> {
    data: &'a [u8],
    offsets: &'a [u8],
    size: usize,
}

impl<'a> Index<'a> {
    /// The INDEX at `s`, which is left after it.
    fn parse(s: &mut Bytes<'a>) -> Option<Self> {
        let count = u32::from(s.u16()?);
        if count == 0 {
            return Some(Index::default());
        }
        let size = usize::from(s.u8()?);
        if !(1..=4).contains(&size) {
            return None;
        }
        let offsets_len = (count + 1).checked_mul(size as u32)?;
        let offsets = s.read_bytes(offsets_len as usize)?;
        let mut index = Index {
            data: &[],
            offsets,
            size,
        };
        match index.offset(index.offsets_len().checked_sub(1)?) {
            Some(last) => index.data = s.read_bytes(last as usize)?,
            None => return Some(Index::default()),
        }
        Some(index)
    }

    /// The INDEX at byte `at` of `data`.
    fn at(data: &'a [u8], at: usize) -> Option<Self> {
        Index::parse(&mut Bytes::new_at(data, at)?)
    }

    /// Skips the INDEX at `s`.
    fn skip(s: &mut Bytes<'a>) -> Option<()> {
        let count = u32::from(s.u16()?);
        if count == 0 {
            return Some(());
        }
        let size = usize::from(s.u8()?);
        if !(1..=4).contains(&size) {
            return None;
        }
        let offsets_len = (count + 1).checked_mul(size as u32)?;
        let offsets = s.read_bytes(offsets_len as usize)?;
        let index = Index {
            data: &[],
            offsets,
            size,
        };
        if let Some(last) = index
            .offsets_len()
            .checked_sub(1)
            .and_then(|i| index.offset(i))
        {
            s.skip(last as usize);
        }
        Some(())
    }

    fn offsets_len(&self) -> u32 {
        if self.size == 0 {
            return 0;
        }
        (self.offsets.len() / self.size) as u32
    }

    /// Offset `i`, counted from 0 (the stored value is counted from 1).
    fn offset(&self, i: u32) -> Option<u32> {
        if i >= self.offsets_len() {
            return None;
        }
        let start = i as usize * self.size;
        let bytes = self.offsets.get(start..start + self.size)?;
        let n = bytes.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b));
        n.checked_sub(1)
    }

    /// How many items it holds.
    pub(crate) fn len(&self) -> u32 {
        self.offsets_len().saturating_sub(1)
    }

    pub(crate) fn get(&self, i: u32) -> Option<&'a [u8]> {
        let start = self.offset(i)? as usize;
        let end = self.offset(i.checked_add(1)?)? as usize;
        self.data.get(start..end)
    }
}

/// A DICT's operators and operands, read as the face reader reads them.
struct Dict<'a> {
    data: &'a [u8],
    at: usize,
    operands_at: usize,
    operands: Vec<f64>,
}

/// The most operands a DICT operator is read with.
const MAX_DICT_OPERANDS: usize = 48;

impl<'a> Dict<'a> {
    fn new(data: &'a [u8]) -> Self {
        Dict {
            data,
            at: 0,
            operands_at: 0,
            operands: Vec::new(),
        }
    }

    /// The next operator (two-byte ones as 1200 + the second byte).
    fn next_operator(&mut self) -> Option<u16> {
        let mut s = Bytes::new_at(self.data, self.at)?;
        self.operands_at = self.at;
        while !s.at_end() {
            let b = s.u8()?;
            if is_dict_operator(b) {
                let mut operator = u16::from(b);
                if b == 12 {
                    operator = 1200 + u16::from(s.u8()?);
                }
                self.at = s.at;
                return Some(operator);
            }
            skip_number(b, &mut s)?;
        }
        None
    }

    fn read_operands(&mut self) -> Option<()> {
        let mut s = Bytes::new_at(self.data, self.operands_at)?;
        self.operands.clear();
        while !s.at_end() {
            let b = s.u8()?;
            if is_dict_operator(b) {
                break;
            }
            self.operands.push(dict_number(b, &mut s)?);
            if self.operands.len() >= MAX_DICT_OPERANDS {
                break;
            }
        }
        Some(())
    }

    fn offset(&mut self) -> Option<usize> {
        self.read_operands()?;
        match self.operands[..] {
            [n] => usize::try_from(n as i32).ok(),
            _ => None,
        }
    }

    fn range(&mut self) -> Option<std::ops::Range<usize>> {
        self.read_operands()?;
        match self.operands[..] {
            [len, start] => {
                let len = usize::try_from(len as i32).ok()?;
                let start = usize::try_from(start as i32).ok()?;
                Some(start..start.checked_add(len)?)
            }
            _ => None,
        }
    }
}

fn is_dict_operator(b: u8) -> bool {
    matches!(b, 0..=27 | 31 | 255)
}

fn skip_number(b: u8, s: &mut Bytes<'_>) -> Option<()> {
    match b {
        28 => s.skip(2),
        29 => s.skip(4),
        30 => {
            while !s.at_end() {
                let b = s.u8()?;
                if b >> 4 == 0xF || b & 0xF == 0xF {
                    break;
                }
            }
        }
        32..=246 => {}
        247..=254 => s.skip(1),
        _ => return None,
    }
    Some(())
}

fn dict_number(b: u8, s: &mut Bytes<'_>) -> Option<f64> {
    let n = match b {
        28 => f64::from(s.u16()? as i16),
        29 => f64::from(s.i32()?),
        30 => return dict_real(s),
        32..=246 => f64::from(i32::from(b) - 139),
        247..=250 => f64::from((i32::from(b) - 247) * 256 + i32::from(s.u8()?) + 108),
        251..=254 => f64::from(-(i32::from(b) - 251) * 256 - i32::from(s.u8()?) - 108),
        _ => return None,
    };
    Some(n)
}

/// A DICT real number: nibbles to text, at most 64 characters.
fn dict_real(s: &mut Bytes<'_>) -> Option<f64> {
    let mut text = String::new();
    loop {
        let b = s.u8()?;
        for nibble in [b >> 4, b & 0xF] {
            if nibble == 0xF {
                return text.parse().ok();
            }
            if text.len() == 64 {
                return None;
            }
            match nibble {
                0..=9 => text.push(char::from(b'0' + nibble)),
                10 => text.push('.'),
                11 => text.push('E'),
                12 if text.len() + 1 < 64 => text.push_str("E-"),
                14 => text.push('-'),
                _ => return None,
            }
        }
    }
}

/// `dict` when it is within [`MAX_DICT_BYTES`].
fn within(dict: &[u8]) -> Result<&[u8], GlyphFault> {
    if dict.len() > MAX_DICT_BYTES {
        return Err(GlyphFault::CffTooLarge);
    }
    Ok(dict)
}

/// Where a CFF table's parts are, as byte offsets into it: read once per
/// face, so a string's or a glyph's walk reads no DICT.
#[derive(Debug, Clone)]
pub(crate) struct CffLayout {
    global_subrs: usize,
    char_strings: usize,
    kind: LayoutKind,
}

#[derive(Debug, Clone)]
enum LayoutKind {
    /// A name-keyed font: one set of local subroutines for every glyph,
    /// the INDEX at this offset (none: an empty set).
    Names(Option<usize>),
    /// A CID-keyed font: each glyph's Font DICT names its own.
    Cids {
        fd_select: FdSelect,
        font_dicts: Vec<FontDict>,
    },
}

/// Which Font DICT a glyph of a CID-keyed font uses.
#[derive(Debug, Clone, Copy)]
enum FdSelect {
    /// One byte per glyph, from this offset.
    Format0 { at: usize, glyphs: u16 },
    /// Ranges of glyphs from this offset, read in place as the reader does.
    Format3 { at: usize },
}

/// One Font DICT's local subroutines, as the reader finds them.
#[derive(Debug, Clone, Copy)]
struct FontDict {
    /// Their INDEX's offset; none when the reader finds none.
    subrs: Option<usize>,
    /// The DICT bytes the reader reads to find them, each time.
    scanned: usize,
}

/// Top DICT operators read here.
const CHARSET: u16 = 15;
const CHAR_STRINGS: u16 = 17;
const PRIVATE: u16 = 18;
const ROS: u16 = 1230;
const FD_ARRAY: u16 = 1236;
const FD_SELECT: u16 = 1237;
/// The Private DICT's local subroutines operator.
const SUBRS: u16 = 19;

impl CffLayout {
    /// Where the parts of the CFF table `data` are. [`GlyphFault::NoOutlines`]
    /// where the face reader would find none (or this reader cannot follow
    /// it), [`GlyphFault::CffTooLarge`] past the bounds on what it reads
    /// again.
    pub(crate) fn parse(data: &[u8]) -> Result<Self, GlyphFault> {
        let mut s = Bytes::new(data);
        let major = s.u8().ok_or(UNREAD)?;
        s.skip(1);
        let header_size = s.u8().ok_or(UNREAD)?;
        s.skip(1);
        if major != 1 {
            return Err(UNREAD);
        }
        if header_size > 4 {
            s.skip(usize::from(header_size) - 4);
        }
        Index::skip(&mut s).ok_or(UNREAD)?;
        let top = Index::parse(&mut s).and_then(|i| i.get(0)).ok_or(UNREAD)?;
        let top = TopDict::parse(within(top)?).ok_or(UNREAD)?;
        if top.char_strings == 0 {
            return Err(UNREAD);
        }
        Index::parse(&mut s).ok_or(UNREAD)?; // the strings
        let global_subrs = s.at;
        Index::parse(&mut s).ok_or(UNREAD)?;
        let char_strings = Index::at(data, top.char_strings).ok_or(UNREAD)?;
        let glyphs = (u16::try_from(char_strings.len()).ok())
            .filter(|n| *n > 0)
            .ok_or(UNREAD)?;
        let kind = if top.has_ros {
            cid_kind(data, &top, glyphs)?
        } else {
            LayoutKind::Names(name_keyed_subrs(data, &top)?)
        };
        Ok(CffLayout {
            global_subrs,
            char_strings: top.char_strings,
            kind,
        })
    }
}

/// What a CFF table's charstring walk reads: the table and its layout.
#[derive(Clone, Copy)]
pub(crate) struct Cff<'a> {
    data: &'a [u8],
    layout: &'a CffLayout,
    pub(crate) global_subrs: Index<'a>,
    pub(crate) char_strings: Index<'a>,
}

impl<'a> Cff<'a> {
    /// The parts of `data` where `layout`, read from the same bytes, has
    /// them: no DICT is read.
    pub(crate) fn view(data: &'a [u8], layout: &'a CffLayout) -> Option<Self> {
        Some(Cff {
            data,
            layout,
            global_subrs: Index::at(data, layout.global_subrs)?,
            char_strings: Index::at(data, layout.char_strings)?,
        })
    }

    /// The local subroutines `glyph` calls (`None` when the reader finds
    /// none), and what the reader reads to find them on the glyph's first
    /// call: a CID-keyed glyph's FDSelect ranges and its Font and Private
    /// DICTs, nothing for a name-keyed one.
    pub(crate) fn local_subrs(&self, glyph: GlyphId) -> (Option<Index<'a>>, usize) {
        match &self.layout.kind {
            LayoutKind::Names(None) => (Some(Index::default()), 0),
            LayoutKind::Names(Some(at)) => (Index::at(self.data, *at), 0),
            LayoutKind::Cids {
                fd_select,
                font_dicts,
            } => {
                let (index, read) = fd_select.font_dict(self.data, glyph);
                let Some(dict) = index.and_then(|i| font_dicts.get(usize::from(i))) else {
                    return (None, read);
                };
                let subrs = dict.subrs.and_then(|at| Index::at(self.data, at));
                (subrs, read + dict.scanned)
            }
        }
    }
}

impl FdSelect {
    /// The Font DICT `glyph` uses, and the entries read to find it.
    fn font_dict(&self, data: &[u8], glyph: GlyphId) -> (Option<u8>, usize) {
        match *self {
            FdSelect::Format0 { at, glyphs } => {
                let index = (glyph.0 < glyphs).then(|| data.get(at + usize::from(glyph.0)));
                (index.flatten().copied(), 1)
            }
            FdSelect::Format3 { at } => {
                let mut read = 1;
                let index = data.get(at..).and_then(|d| in_ranges(d, glyph, &mut read));
                (index, read)
            }
        }
    }
}

/// `glyph`'s Font DICT in the format 3 ranges `data`, counting in `read`
/// the ranges read past the first.
fn in_ranges(data: &[u8], glyph: GlyphId, read: &mut usize) -> Option<u8> {
    let mut s = Bytes::new(data);
    let ranges = s.u16()?;
    if ranges == 0 {
        return None;
    }
    let (mut first, mut index) = (s.u16()?, s.u8()?);
    for _ in 1..ranges.checked_add(1)? {
        *read += 1;
        let next = s.u16()?;
        if (first..next).contains(&glyph.0) {
            return Some(index);
        }
        index = s.u8()?;
        first = next;
    }
    None
}

#[derive(Default)]
struct TopDict {
    charset: Option<usize>,
    char_strings: usize,
    private: Option<std::ops::Range<usize>>,
    has_ros: bool,
    fd_array: Option<usize>,
    fd_select: Option<usize>,
}

impl TopDict {
    fn parse(data: &[u8]) -> Option<Self> {
        let mut top = TopDict::default();
        let mut dict = Dict::new(data);
        while let Some(operator) = dict.next_operator() {
            match operator {
                CHARSET => top.charset = dict.offset(),
                CHAR_STRINGS => top.char_strings = dict.offset()?,
                PRIVATE => top.private = dict.range(),
                ROS => top.has_ros = true,
                FD_ARRAY => top.fd_array = dict.offset(),
                FD_SELECT => top.fd_select = dict.offset(),
                _ => {}
            }
        }
        Some(top)
    }
}

/// The local subroutines offset a Private DICT names, from its start: the
/// last one given (a last one that does not read is none).
fn subrs_offset(private_dict: &[u8]) -> Option<usize> {
    let mut dict = Dict::new(private_dict);
    let mut offset = None;
    while let Some(operator) = dict.next_operator() {
        if operator == SUBRS {
            offset = dict.offset();
        }
    }
    offset
}

/// A name-keyed font's local subroutines' offset: none when it names
/// none.
fn name_keyed_subrs(data: &[u8], top: &TopDict) -> Result<Option<usize>, GlyphFault> {
    let Some(private) = top.private.clone() else {
        return Ok(None);
    };
    let offset = subrs_offset(within(data.get(private.clone()).ok_or(UNREAD)?)?);
    match offset.and_then(|o| private.start.checked_add(o)) {
        Some(start) => {
            Index::at(data, start).ok_or(UNREAD)?;
            Ok(Some(start))
        }
        None => Ok(None),
    }
}

fn cid_kind(data: &[u8], top: &TopDict, glyphs: u16) -> Result<LayoutKind, GlyphFault> {
    let (Some(charset), Some(fd_array), Some(fd_select)) =
        (top.charset, top.fd_array, top.fd_select)
    else {
        return Err(UNREAD);
    };
    // A CID-keyed font has no predefined charset.
    if charset <= 2 {
        return Err(UNREAD);
    }
    let fd_array = Index::at(data, fd_array).ok_or(UNREAD)?;
    let mut s = Bytes::new_at(data, fd_select).ok_or(UNREAD)?;
    let fd_select = match s.u8().ok_or(UNREAD)? {
        0 => {
            let at = s.at;
            s.read_bytes(usize::from(glyphs)).ok_or(UNREAD)?;
            FdSelect::Format0 { at, glyphs }
        }
        3 => {
            if s.u16().is_some_and(|ranges| ranges > MAX_FD_RANGES) {
                return Err(GlyphFault::CffTooLarge);
            }
            FdSelect::Format3 { at: fd_select + 1 }
        }
        _ => return Err(UNREAD),
    };
    let font_dicts = (0..fd_array.len().min(MAX_FONT_DICTS))
        .map(|i| font_dict(data, fd_array.get(i)))
        .collect::<Result<_, _>>()?;
    Ok(LayoutKind::Cids {
        fd_select,
        font_dicts,
    })
}

/// A Font DICT's local subroutines, found as the reader finds them: the
/// first Private DICT it names, and the last offset that names.
fn font_dict(data: &[u8], font_dict: Option<&[u8]>) -> Result<FontDict, GlyphFault> {
    let Some(font_dict) = font_dict else {
        return Ok(FontDict {
            subrs: None,
            scanned: 0,
        });
    };
    let mut dict = Dict::new(within(font_dict)?);
    let private = loop {
        match dict.next_operator() {
            Some(PRIVATE) => break dict.range(),
            Some(_) => {}
            None => break None,
        }
    };
    let none = FontDict {
        subrs: None,
        scanned: font_dict.len(),
    };
    let Some(private_dict) = private.clone().and_then(|range| data.get(range)) else {
        return Ok(none);
    };
    let private_dict = within(private_dict)?;
    let start = (subrs_offset(private_dict))
        .and_then(|offset| private.as_ref()?.start.checked_add(offset))
        .filter(|start| Index::at(data, *start).is_some());
    Ok(FontDict {
        subrs: start,
        scanned: font_dict.len() + private_dict.len(),
    })
}
