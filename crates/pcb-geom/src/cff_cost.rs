//! What walking a CFF glyph costs, counted before it is walked (#4497).
//! A charstring may call subroutines, and they others, ten levels deep
//! with no bound on how many calls each makes, so a crafted project font
//! could make one glyph cost far more than its file size, drawing nothing
//! or not. The walk is repeated here without drawing, over the bytes
//! [`crate::cff_tables`] finds, under the face reader's stack rules
//! (ttf-parser 0.25.1, `tables/cff/cff1.rs`), counting each operator and
//! operand: a glyph past the bound is not walked. Where the reader stops
//! (an error, or the glyph's end) this walk stops too, or goes on and so
//! counts more; it never stops first. What the reader reads to find a
//! CID-keyed glyph's local subroutines is counted too. A glyph built from
//! two others (`seac`) is refused. Rules: `docs/PCB_TOOLS.md`, "Fonts and
//! inverted strings".

use ttf_parser::GlyphId;

use crate::cff_tables::{Bytes, Cff, Index};
use crate::truetype_glyphs::GlyphFault;

/// The most operators and operands one glyph's walk may take.
pub(crate) const MAX_GLYPH_OPS: usize = 20_000;

/// The deepest a subroutine call is followed, as the reader does.
const MAX_DEPTH: u8 = 10;

/// The operand stack's size, as the reader's.
const MAX_OPERANDS: usize = 48;

/// What walking `glyph` costs: [`GlyphFault::TooComplex`] when that is
/// over `budget` (and never more than [`MAX_GLYPH_OPS`]),
/// [`GlyphFault::AccentedGlyph`] when the glyph is built from two.
pub(crate) fn cost(cff: &Cff<'_>, glyph: GlyphId, budget: usize) -> Result<usize, GlyphFault> {
    // No charstring: the reader walks nothing.
    let Some(data) = cff.char_strings.get(u32::from(glyph.0)) else {
        return Ok(1);
    };
    let mut walk = Walk {
        cff,
        glyph,
        local: None,
        stack: Vec::with_capacity(MAX_OPERANDS),
        width: false,
        stems: 0,
        ops: 0,
        budget: budget.min(MAX_GLYPH_OPS),
    };
    match walk.run(data, 0) {
        Flow::Refused(fault) => Err(fault),
        Flow::Next | Flow::Stop => Ok(walk.ops.max(1)),
    }
}

/// How a charstring's walk ended.
enum Flow {
    /// It returned: its caller goes on.
    Next,
    /// The reader stops here, at the glyph's end or an error.
    Stop,
    /// Over the bound, or a glyph built from two.
    Refused(GlyphFault),
}

struct Walk<'c, 'a> {
    cff: &'c Cff<'a>,
    glyph: GlyphId,
    /// The glyph's local subroutines, looked up on its first local call.
    local: Option<Option<Index<'a>>>,
    /// The operands, as the reader holds them.
    stack: Vec<f32>,
    /// Whether the glyph's width was read (it changes how stems count).
    width: bool,
    /// The stem hints so far, which size a hint mask.
    stems: u32,
    ops: usize,
    budget: usize,
}

/// Which subroutines a call names.
#[derive(Clone, Copy)]
enum Subrs {
    Local,
    Global,
}

impl Walk<'_, '_> {
    fn run(&mut self, data: &[u8], depth: u8) -> Flow {
        let mut s = Bytes::new(data);
        while !s.at_end() {
            self.ops += 1;
            if self.ops > self.budget {
                return Flow::Refused(GlyphFault::TooComplex);
            }
            let Some(op) = s.u8() else {
                return Flow::Stop;
            };
            let flow = match op {
                // Reserved.
                0 | 2 | 9 | 13 | 15 | 16 | 17 => Flow::Stop,
                // hstem, vstem, hstemhm, vstemhm.
                1 | 3 | 18 | 23 => {
                    let mut len = self.stack.len();
                    if len % 2 == 1 && !self.width {
                        self.width = true;
                        len -= 1;
                    }
                    self.stems += (len as u32) >> 1;
                    self.stack.clear();
                    Flow::Next
                }
                // vmoveto, rmoveto, hmoveto: a leading width is read.
                4 | 21 | 22 => {
                    let args = if op == 21 { 3 } else { 2 };
                    if self.stack.len() == args {
                        self.width = true;
                    }
                    self.stack.clear();
                    Flow::Next
                }
                // Lines and curves take their operands and clear the stack.
                5..=8 | 24..=27 | 30 | 31 => {
                    self.stack.clear();
                    Flow::Next
                }
                10 => self.call(Subrs::Local, depth),
                11 => return Flow::Next,
                // The flex operators; any other two-byte one stops.
                12 => match s.u8() {
                    Some(34..=37) => {
                        self.stack.clear();
                        Flow::Next
                    }
                    _ => Flow::Stop,
                },
                14 => self.end_char(),
                // hintmask, cntrmask: the mask's bytes follow.
                19 | 20 => {
                    let mut len = self.stack.len();
                    self.stack.clear();
                    if len % 2 == 1 {
                        len -= 1;
                        self.width = true;
                    }
                    self.stems += (len as u32) >> 1;
                    s.skip(((self.stems + 7) >> 3) as usize);
                    Flow::Next
                }
                28 => match s.u16() {
                    Some(n) => self.push(f32::from(n as i16)),
                    None => Flow::Stop,
                },
                29 => self.call(Subrs::Global, depth),
                32..=246 => self.push(f32::from(i16::from(op) - 139)),
                247..=254 => match s.u8() {
                    Some(b1) => {
                        let (op, b1) = (i16::from(op), i16::from(b1));
                        let n = if op <= 250 {
                            (op - 247) * 256 + b1 + 108
                        } else {
                            -(op - 251) * 256 - b1 - 108
                        };
                        self.push(f32::from(n))
                    }
                    None => Flow::Stop,
                },
                255 => match s.i32() {
                    Some(n) => self.push(n as f32 / 65536.0),
                    None => Flow::Stop,
                },
            };
            if !matches!(flow, Flow::Next) {
                return flow;
            }
        }
        Flow::Next
    }

    fn push(&mut self, n: f32) -> Flow {
        if self.stack.len() == MAX_OPERANDS {
            return Flow::Stop;
        }
        self.stack.push(n);
        Flow::Next
    }

    /// `callsubr` or `callgsubr`: the subroutine the last operand names.
    fn call(&mut self, subrs: Subrs, depth: u8) -> Flow {
        if self.stack.is_empty() || depth == MAX_DEPTH {
            return Flow::Stop;
        }
        let index = match subrs {
            Subrs::Global => self.cff.global_subrs,
            Subrs::Local => {
                if self.local.is_none() {
                    // The reader finds them on the glyph's first call, reading
                    // FDSelect and DICTs again: that is charged too.
                    let (local, read) = self.cff.local_subrs(self.glyph);
                    self.ops = self.ops.saturating_add(read);
                    if self.ops > self.budget {
                        return Flow::Refused(GlyphFault::TooComplex);
                    }
                    self.local = Some(local);
                }
                match self.local.flatten() {
                    Some(local) => local,
                    None => return Flow::Stop,
                }
            }
        };
        let Some(n) = self.stack.pop() else {
            return Flow::Stop;
        };
        let Some(data) = subroutine(index, n) else {
            return Flow::Stop;
        };
        self.run(data, depth + 1)
    }

    /// `endchar`: the glyph ends, unless it is built from two glyphs.
    fn end_char(&mut self) -> Flow {
        let len = self.stack.len();
        if len == 4 || (!self.width && len == 5) {
            return Flow::Refused(GlyphFault::AccentedGlyph);
        }
        Flow::Stop
    }
}

/// The subroutine of `subrs` operand `n` names, biased by their count.
fn subroutine<'a>(subrs: Index<'a>, n: f32) -> Option<&'a [u8]> {
    let bias: i32 = match subrs.len() {
        0..1240 => 107,
        1240..33900 => 1131,
        _ => 32768,
    };
    // Truncated (and saturated) to an integer, as the reader converts it.
    let index = u32::try_from((n as i32).checked_add(bias)?).ok()?;
    subrs.get(index)
}

#[cfg(test)]
#[path = "cff_cost_tests.rs"]
pub(crate) mod tests;
