//! The image `/XObject`s of placed images (#1116, mockup row 204): a JPEG
//! as it is (`DCTDecode`), a PNG or a GIF's first frame as deflated RGB with
//! a deflated soft mask when it has transparency, each at the file's own
//! resolution. A picture that does not decode is written as one transparent
//! pixel, so the page's `Do` always names an object, and its file is listed
//! in [`ImageObjects::blanks`] for the caller to report (#3249).

use std::collections::HashMap;
use std::sync::Arc;

use pdf_writer::{Filter, Pdf, Ref};
use signex_types::image_asset::{ImageFormat, jpeg_frame};

use crate::svg::SvgPicture;

/// An image ready to write: its samples and, when it has one, its mask.
struct Encoded {
    width: u32,
    height: u32,
    /// 1 (grey) or 3 (RGB) colour components.
    components: u8,
    filter: Filter,
    samples: Vec<u8>,
    /// Deflated 8-bit alpha, when some pixel is not opaque.
    alpha: Option<Vec<u8>>,
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(bytes, 6)
}

/// `picture` as an image ready to write; `None` when it does not decode.
fn encode(picture: &SvgPicture) -> Option<Encoded> {
    if picture.format == ImageFormat::Jpeg {
        // The header reader the checks use, so a file they take is read the
        // same here (fill bytes included).
        let frame = jpeg_frame(&picture.bytes)?;
        // A CMYK JPEG's inversion is the writer's guess: the checks refuse it.
        if !matches!(frame.components, 1 | 3) {
            return None;
        }
        return Some(Encoded {
            width: frame.width,
            height: frame.height,
            components: frame.components,
            filter: Filter::DctDecode,
            samples: picture.bytes.to_vec(),
            alpha: None,
        });
    }
    let (width, height, rgba) = crate::svg::decode_rgba(picture)?;
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    let mut alpha = Vec::with_capacity(rgba.len() / 4);
    for px in rgba.as_chunks::<4>().0.iter() {
        rgb.extend_from_slice(&px[..3]);
        alpha.push(px[3]);
    }
    let opaque = alpha.iter().all(|&a| a == u8::MAX);
    Some(Encoded {
        width,
        height,
        components: 3,
        filter: Filter::FlateDecode,
        samples: deflate(&rgb),
        alpha: (!opaque).then(|| deflate(&alpha)),
    })
}

/// One transparent pixel: what a picture that does not decode paints.
fn blank() -> Encoded {
    Encoded {
        width: 1,
        height: 1,
        components: 3,
        filter: Filter::FlateDecode,
        samples: deflate(&[255, 255, 255]),
        alpha: Some(deflate(&[0])),
    }
}

/// The image objects written so far, by picture, and the next free ref.
pub(super) struct ImageObjects {
    written: HashMap<usize, Ref>,
    next: i32,
    /// The files whose picture did not decode and printed blank.
    blanks: Vec<String>,
}

impl ImageObjects {
    /// Objects numbered from `first_ref`, after every other object.
    pub(super) fn new(first_ref: i32) -> Self {
        Self {
            written: HashMap::new(),
            next: first_ref,
            blanks: Vec::new(),
        }
    }

    /// The files whose picture printed blank, sorted, each once.
    pub(super) fn blanks(&self) -> Vec<String> {
        let mut files = self.blanks.clone();
        files.sort();
        files.dedup();
        files
    }

    fn take_ref(&mut self) -> Ref {
        let r = Ref::new(self.next);
        self.next += 1;
        r
    }

    /// The object of `picture`, written on its first use.
    pub(super) fn object(&mut self, pdf: &mut Pdf, picture: &Arc<SvgPicture>) -> Ref {
        let key = Arc::as_ptr(&picture.bytes).cast::<u8>() as usize;
        if let Some(found) = self.written.get(&key) {
            return *found;
        }
        let encoded = encode(picture).unwrap_or_else(|| {
            self.blanks.push(picture.file.clone());
            blank()
        });
        let id = self.take_ref();
        let mask = encoded.alpha.as_ref().map(|_| self.take_ref());
        let (w, h) = (
            i32::try_from(encoded.width).unwrap_or(1),
            i32::try_from(encoded.height).unwrap_or(1),
        );
        {
            let mut image = pdf.image_xobject(id, &encoded.samples);
            image.filter(encoded.filter);
            image.width(w);
            image.height(h);
            if encoded.components == 1 {
                image.color_space().device_gray();
            } else {
                image.color_space().device_rgb();
            }
            image.bits_per_component(8);
            if let Some(mask) = mask {
                image.s_mask(mask);
            }
        }
        if let (Some(mask), Some(alpha)) = (mask, &encoded.alpha) {
            let mut soft = pdf.image_xobject(mask, alpha);
            soft.filter(Filter::FlateDecode);
            soft.width(w);
            soft.height(h);
            soft.color_space().device_gray();
            soft.bits_per_component(8);
        }
        self.written.insert(key, id);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(format: ImageFormat, bytes: &[u8]) -> SvgPicture {
        SvgPicture {
            format,
            bytes: Arc::from(bytes),
            file: "assets/images/a".into(),
        }
    }

    #[test]
    fn a_jpeg_frame_gives_its_size_and_components() {
        // SOI, then a SOF0 segment: length 17, precision 8, 20 high, 40 wide, 3 components.
        let bytes = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x14, 0x00, 0x28, 0x03, 0, 0, 0, 0,
        ];
        let frame = jpeg_frame(&bytes).map(|f| (f.width, f.height, f.components));
        assert_eq!(frame, Some((40, 20, 3)));
        assert_eq!(jpeg_frame(&[0xFF, 0xD8, 0x00]), None);
    }

    /// #3249: the checks read past fill bytes before a marker, so the writer
    /// must too, or a picture they took prints blank.
    #[test]
    fn a_jpeg_with_fill_bytes_before_its_frame_is_embedded() {
        let bytes = [
            0xFF, 0xD8, 0xFF, 0xFF, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x14, 0x00, 0x28, 0x03, 0,
            0, 0, 0,
        ];
        let encoded = encode(&picture(ImageFormat::Jpeg, &bytes)).expect("embedded, not blank");
        assert_eq!((encoded.width, encoded.height), (40, 20));
    }

    #[test]
    fn a_picture_that_does_not_decode_is_one_transparent_pixel() {
        let broken = Arc::new(picture(ImageFormat::Png, b"not a png"));
        assert!(encode(&broken).is_none());
        let blank = blank();
        assert_eq!((blank.width, blank.height), (1, 1));
        assert!(blank.alpha.is_some());
    }

    /// #3249: a blank is reported, once per file, not left silent.
    #[test]
    fn a_picture_printed_blank_is_listed_once() {
        let broken = Arc::new(picture(ImageFormat::Png, b"not a png"));
        let mut objects = ImageObjects::new(10);
        let mut pdf = Pdf::new();
        objects.object(&mut pdf, &broken);
        objects.object(&mut pdf, &broken);
        assert_eq!(objects.blanks(), vec!["assets/images/a".to_string()]);
    }
}
