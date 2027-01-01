//! The parts of a CFF (version 1) table a glyph's charstring walk reads
//! (#4497): the glyphs' charstrings, the global subroutines and each
//! glyph's local subroutines. They are found here from the same table
//! bytes the face reader uses and read the way it reads them (ttf-parser
//! 0.25.1, `tables/cff`), so [`crate::cff_cost`] walks exactly the bytes
//! the reader will. A table the reader could not read gives no outlines
//! to draw, so only the reads it makes for the parts named here are
//! mirrored; the charset and the encoding are not read. Rules:
//! `docs/PCB_TOOLS.md`, "Fonts and inverted strings".

use ttf_parser::GlyphId;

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

    fn tail(&self) -> Option<&'a [u8]> {
        self.data.get(self.at..)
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

/// Which Font DICT a glyph of a CID-keyed font uses.
#[derive(Clone, Copy)]
enum FdSelect<'a> {
    /// One byte per glyph.
    Format0(&'a [u8]),
    /// Ranges of glyphs, read in place.
    Format3(&'a [u8]),
}

impl FdSelect<'_> {
    fn font_dict(&self, glyph: GlyphId) -> Option<u8> {
        match self {
            FdSelect::Format0(array) => array.get(usize::from(glyph.0)).copied(),
            FdSelect::Format3(data) => {
                let mut s = Bytes::new(data);
                let ranges = s.u16()?;
                if ranges == 0 {
                    return None;
                }
                let (mut first, mut index) = (s.u16()?, s.u8()?);
                for _ in 1..ranges.checked_add(1)? {
                    let next = s.u16()?;
                    if (first..next).contains(&glyph.0) {
                        return Some(index);
                    }
                    index = s.u8()?;
                    first = next;
                }
                None
            }
        }
    }
}

/// Where a glyph's local subroutines are.
#[derive(Clone, Copy)]
enum Kind<'a> {
    /// A name-keyed font: one set for every glyph (empty when it has none).
    Names(Index<'a>),
    /// A CID-keyed font: each glyph's Font DICT names its own.
    Cids {
        fd_array: Index<'a>,
        fd_select: FdSelect<'a>,
    },
}

/// What a CFF table's charstring walk reads.
#[derive(Clone, Copy)]
pub(crate) struct Cff<'a> {
    data: &'a [u8],
    pub(crate) global_subrs: Index<'a>,
    pub(crate) char_strings: Index<'a>,
    kind: Kind<'a>,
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

impl<'a> Cff<'a> {
    /// The parts of the CFF table `data`, or `None` where the face reader
    /// would find none (or this reader cannot follow it).
    pub(crate) fn parse(data: &'a [u8]) -> Option<Self> {
        let mut s = Bytes::new(data);
        let major = s.u8()?;
        s.skip(1);
        let header_size = s.u8()?;
        s.skip(1);
        if major != 1 {
            return None;
        }
        if header_size > 4 {
            s.skip(usize::from(header_size) - 4);
        }
        Index::skip(&mut s)?;
        let top = TopDict::parse(Index::parse(&mut s)?.get(0)?)?;
        if top.char_strings == 0 {
            return None;
        }
        Index::parse(&mut s)?; // the strings
        let global_subrs = Index::parse(&mut s)?;
        let char_strings = Index::parse(&mut Bytes::new_at(data, top.char_strings)?)?;
        let glyphs = u16::try_from(char_strings.len()).ok().filter(|n| *n > 0)?;
        let kind = if top.has_ros {
            cid_kind(data, &top, glyphs)?
        } else {
            Kind::Names(name_keyed_subrs(data, &top)?)
        };
        Some(Cff {
            data,
            global_subrs,
            char_strings,
            kind,
        })
    }

    /// The local subroutines `glyph` calls, `None` when it has none to
    /// call (a CID-keyed glyph whose Font DICT names none).
    pub(crate) fn local_subrs(&self, glyph: GlyphId) -> Option<Index<'a>> {
        match self.kind {
            Kind::Names(subrs) => Some(subrs),
            Kind::Cids {
                fd_array,
                fd_select,
            } => {
                let font_dict = fd_array.get(u32::from(fd_select.font_dict(glyph)?))?;
                let mut dict = Dict::new(font_dict);
                let private = loop {
                    if dict.next_operator()? == PRIVATE {
                        break dict.range()?;
                    }
                };
                private_subrs(self.data, private)
            }
        }
    }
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

/// A CID-keyed glyph's local subroutines, from its Private DICT at
/// `private` of `data`.
fn private_subrs(data: &[u8], private: std::ops::Range<usize>) -> Option<Index<'_>> {
    let offset = subrs_offset(data.get(private.clone())?)?;
    let start = private.start.checked_add(offset)?;
    Index::parse(&mut Bytes::new(data.get(start..)?))
}

/// A name-keyed font's local subroutines: empty when it names none.
fn name_keyed_subrs<'a>(data: &'a [u8], top: &TopDict) -> Option<Index<'a>> {
    let Some(private) = top.private.clone() else {
        return Some(Index::default());
    };
    let offset = subrs_offset(data.get(private.clone())?);
    match offset.and_then(|o| private.start.checked_add(o)) {
        Some(start) => Index::parse(&mut Bytes::new(data.get(start..)?)),
        None => Some(Index::default()),
    }
}

fn cid_kind<'a>(data: &'a [u8], top: &TopDict, glyphs: u16) -> Option<Kind<'a>> {
    let (charset, fd_array, fd_select) = (top.charset?, top.fd_array?, top.fd_select?);
    // A CID-keyed font has no predefined charset.
    if charset <= 2 {
        return None;
    }
    let fd_array = Index::parse(&mut Bytes::new_at(data, fd_array)?)?;
    let mut s = Bytes::new_at(data, fd_select)?;
    let fd_select = match s.u8()? {
        0 => FdSelect::Format0(s.read_bytes(usize::from(glyphs))?),
        3 => FdSelect::Format3(s.tail()?),
        _ => return None,
    };
    Some(Kind::Cids {
        fd_array,
        fd_select,
    })
}
