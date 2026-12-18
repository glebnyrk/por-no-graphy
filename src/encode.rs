use std::io::Read;

use flate2::{Compression, read::ZlibEncoder};

use crate::{Chunk, Image, crc, utils::paeth_predictor};
pub struct EncodingOptions {
    color: ColorType,
    depth: u8,
    compressing: u8,
}
impl Default for EncodingOptions {
    fn default() -> Self {
        EncodingOptions {
            color: ColorType::RGB,
            depth: 16,
            compressing: Compression::fast().level() as u8,
        }
    }
}
impl EncodingOptions {
    pub fn set_color(&mut self, color: ColorType, depth: u8) -> Result<(), ()> {
        match (color, depth) {
            (ColorType::RGB | ColorType::RGBA, 8 | 16) => {
                self.color = color;
                self.depth = depth;
                return Ok(());
            }
            _ => return Err(()),
        }
    }
    pub fn set_compressing(&mut self, level: u8) -> Result<(), ()> {
        if level < 10 {
            self.compressing = level;
            return Ok(());
        } else {
            return Err(());
        }
    }
}
#[derive(Clone, Copy)]
pub enum ColorType {
    RGB,
    RGBA,
    // GrayScale
}
impl ColorType {
    pub fn id(&self) -> u8 {
        match self {
            ColorType::RGB => 2,
            ColorType::RGBA => 6,
        }
    }
}
pub fn fill_pixels(image: &Image, options: &EncodingOptions) -> Vec<Vec<u8>> {
    let mut rows = Vec::new();
    for row in 0..image.height as usize {
        rows.push(Vec::new());
        for x in 0..image.height as usize {
            let bytes = match (options.color, options.depth) {
                (ColorType::RGB, 16) => image.get(x, row).unwrap().to_rgb16m(),
                _ => todo!(),
            };
            rows.last_mut().unwrap().extend(bytes.iter());
        }
    }
    rows
}
fn fil(t: u8, x: u8, a: u8, b: u8, c: u8) -> u8 {
    return match t {
        0 => x,
        1 => x.wrapping_sub(a),
        2 => x.wrapping_sub(b),
        3 => x.wrapping_sub((((a as u16) + (b as u16)) / 2) as u8),
        4 => x.wrapping_sub(paeth_predictor(a, b, c)),
        _ => panic!(),
    };
}
fn bpp(options: &EncodingOptions) -> usize {
    (match options.color {
        ColorType::RGB => 3,
        ColorType::RGBA => 4,
    }) * options.depth as usize
        / 8
}
pub fn filter(matrix: Vec<Vec<u8>>, options: &EncodingOptions) -> Vec<u8> {
    let mut sequence = Vec::new();
    for ridx in 0..matrix.len() {
        let row = &matrix[ridx];
        let mut candidate = vec![0];
        candidate.extend_from_slice(&row[..]);
        let mut candidate_score: u64 = row.iter().map(|v| (*v as i8 as i16).abs() as u64).sum();
        for mtd in 1..5 {
            let mut cur_r = Vec::new();
            cur_r.push(mtd);
            for idx in 0..row.len() {
                let a = if idx >= bpp(options) {
                    row[idx - bpp(options)]
                } else {
                    0
                };
                let b = if ridx > 0 { matrix[ridx - 1][idx] } else { 0 };
                let c = if idx >= bpp(options) && ridx > 0 {
                    matrix[ridx - 1][idx - bpp(options)]
                } else {
                    0
                };
                let x = row[idx];
                cur_r.push(fil(mtd, x, a, b, c));
            }
            let cur_s: u64 = cur_r
                .iter()
                .skip(1)
                .map(|v| (*v as i8 as i16).abs() as u64)
                .sum();
            if cur_s < candidate_score {
                candidate_score = cur_s;
                candidate = cur_r;
            }
        }
        sequence.extend_from_slice(&candidate[..]);
    }
    sequence
}
pub fn encode(image: &Image, options: &EncodingOptions) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]); //signature
    let pixel_bytes = fill_pixels(image, options);
    let filtered = filter(pixel_bytes, options);
    let mut archived: Vec<u8> = Vec::new();
    ZlibEncoder::new(&filtered[..], Compression::new(options.compressing as u32))
        .read_to_end(&mut archived)
        .unwrap();
    buf.extend_from_slice(&13u32.to_be_bytes());
    buf.extend_from_slice(&[0x49, 0x48, 0x44, 0x52]);
    buf.extend_from_slice(&image.get_width().to_be_bytes());
    buf.extend_from_slice(&image.get_height().to_be_bytes());
    buf.push(options.depth);
    buf.push(options.color.id());
    buf.push(0);
    buf.push(0);
    buf.push(0);
    buf.extend_from_slice(&crc::crc(&buf[12..]).to_be_bytes());
    for chunk in archived.chunks(10000) {
        buf.extend_from_slice(&(chunk.len() as u32).to_be_bytes());
        buf.extend_from_slice(&[0x49, 0x44, 0x41, 0x54]);
        buf.extend_from_slice(&chunk);
        let crc = crc::crc(&buf[buf.len() - chunk.len() - 4..]);
        buf.extend_from_slice(&crc.to_be_bytes());
    }
    buf.extend_from_slice(&[0u8; 4]);
    buf.extend_from_slice(&[0x49, 0x45, 0x4e, 0x44]);
    buf.extend_from_slice(&crc::crc(&[0x49, 0x45, 0x4E, 0x44]).to_be_bytes());
    buf
}
