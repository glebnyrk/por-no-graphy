use flate2::read::ZlibDecoder;
use std::io::Read;

use crate::{
    Chunk, Image, Pixel, crc,
    utils::{bpp, channels, paeth_predictor},
};

/// Streamed iterator over PNG chunks. Checks signature itself, so you can just do:
/// ```ignore
/// ChunkGenerator::new(File::open(Path::new("cat.png")))
/// ```
pub struct ChunkGenerator<R: Read> {
    pointer: usize,
    checked: bool,
    stream: R,
}
impl<R: Read> Iterator for ChunkGenerator<R> {
    type Item = Chunk;
    fn next(&mut self) -> Option<Self::Item> {
        if !self.checked {
            let mut sign = [0u8; 8];
            if let Err(_) = self.stream.read_exact(&mut sign) {
                // panic!();
                return None; //error??
            }
            if sign == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
                self.checked = true;
            } else {
                // panic!();
                return None; //not a png
            }
            self.pointer = 8;
        }
        let mut len = [0u8; 4];
        if let Err(_) = self.stream.read_exact(&mut len) {
            //panic!();
            return None; //error, yet another
        }
        let len = u32::from_be_bytes(len.try_into().unwrap());

        let mut t = [0u8; 4];
        if let Err(_) = self.stream.read_exact(&mut t) {
            // panic!();
            return None; //error, yet another
        }
        let t = u32::from_be_bytes(t.try_into().unwrap());
        let mut chunk_data = vec![0u8; len as usize];
        if let Err(_) = self.stream.read_exact(&mut chunk_data) {
            // panic!();
            return None;
        }

        let mut crc = [0u8; 4];
        if let Err(_) = self.stream.read_exact(&mut crc) {
            // panic!();
            return None; //error, yet another
        }
        let crc = u32::from_be_bytes(crc.try_into().unwrap());
        let calc_crc = crc::update_crc(crc::update_crc(0xFFFFFFFF, &t.to_be_bytes()), &chunk_data)
            ^ 0xFFFFFFFF;
        if crc != calc_crc {
            panic!();
            return None; //crc error
        }
        let chnk = Chunk {
            offset: self.pointer,
            t,
            data: chunk_data,
        };
        self.pointer += 12 + len as usize;
        return Some(chnk);
    }
}
impl<R: Read> ChunkGenerator<R> {
    /// The right way to make [`ChunkGenerator`]
    pub fn new(stream: R) -> ChunkGenerator<R> {
        ChunkGenerator {
            checked: false,
            stream,
            pointer: 0,
        }
    }
}
/// A PNG can be rendered even if it is not loaded completely.
/// So a [`ProgressImage`] is returned by [`render()`] and in the most cases, if you open a file it will return [`Full(Image)`]
/// But in web, you might want to render image while it is still being loaded. In this case, you can receive [`Part(Image)`]
#[derive(Clone)]
pub enum ProgressImage {
    Full(Image),
    Part(Image),
    NotEnough,
}
#[derive(Clone, Copy)]
pub(crate) struct IHDR {
    // 0x49484452
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_type: u8,
    pub compression: u8,
    pub filter: u8,
    pub interlace: u8,
}
/// Error got when decoding an image
#[derive(Clone, Copy, Debug)]
pub enum ImageErrorKind {
    InvalidSize(u32, u32),
    UnrecognizedChunk,
    UnrecognizedFilter,
    UnrecognizedFilterMethod,
    UnrecognizedColorScheme,
    UnrecognizedCompression,
    UnrecognizedInterlacing,
    IHDRCorrupt,
    Corrupt,
    ZLibError,
}
impl IHDR {
    fn valid(&self) -> Result<(), ImageErrorKind> {
        if self.width > 0x7FFF_FFFF
            || self.height > 0x7FFF_FFFF
            || self.width == 0
            || self.height == 0
        {
            return Err(ImageErrorKind::InvalidSize(self.width, self.height));
        }
        match (self.color_type,self.bit_depth) {
            (0, 1|2|4|8|16) | //bib bob
            (2, 8|16)       |
            (3, 1|2|4|8)    |
            (4, 8|16)       |
            (6, 8|16) => {}
            _ => return Err(ImageErrorKind::UnrecognizedColorScheme)
        }
        if self.filter != 0 {
            return Err(ImageErrorKind::UnrecognizedFilterMethod);
        }
        if self.compression != 0 {
            return Err(ImageErrorKind::UnrecognizedCompression);
        }
        if self.interlace > 1 {
            return Err(ImageErrorKind::UnrecognizedInterlacing);
        }
        if self.interlace == 1 {
            todo!("Adam7 is not supported yet")
        }
        return Ok(());
    }
}
fn read_ihdr(c: &Chunk) -> Option<IHDR> {
    if c.t != 0x49484452 || c.data.len() != 13 {
        return None;
    }
    return Some(IHDR {
        width: u32::from_be_bytes(c.data[0..4].try_into().unwrap()),
        height: u32::from_be_bytes(c.data[4..8].try_into().unwrap()),
        bit_depth: c.data[8],
        color_type: c.data[9],
        compression: c.data[10],
        filter: c.data[11],
        interlace: c.data[12],
    });
}
fn merge_idat(chunks: &[Chunk]) -> Vec<u8> {
    let mut data_len = 0;
    for chunk in chunks {
        if chunk.t == 0x49444154 {
            data_len += chunk.data.len();
        }
    }
    let mut data = Vec::with_capacity(data_len);
    for chunk in chunks {
        if chunk.t == 0x49444154 {
            data.extend_from_slice(&chunk.data);
        }
    }
    return data;
}
fn unfilter(data: &[u8], width: usize, bpp: usize) -> Result<Vec<u8>, ImageErrorKind> {
    let mut unf = Vec::with_capacity(data.len());
    let rwidth = width + 1;
    'd: for row in 0.. {
        if row * rwidth >= data.len() {
            break;
        }
        let fil_type = data[row * rwidth];
        for column in 0..width {
            if row * rwidth + column + 1 >= data.len() {
                break 'd;
            }
            let a = if column >= bpp {
                *unf.get(row * width + column - bpp).unwrap_or(&0)
            } else {
                0
            };
            let b = if row > 0 {
                *unf.get((row - 1) * width + column).unwrap_or(&0)
            } else {
                0
            };
            let c = if row > 0 && column >= bpp {
                *unf.get((row - 1) * width + column - bpp).unwrap_or(&0)
            } else {
                0
            };
            let filx = data[row * rwidth + column + 1];
            let recon_x = match fil_type {
                0 => filx,
                1 => filx.wrapping_add(a),
                2 => filx.wrapping_add(b),
                3 => filx.wrapping_add((((a as u16) + (b as u16)) / 2) as u8),
                4 => filx.wrapping_add(paeth_predictor(a, b, c)),
                n => return Err(ImageErrorKind::UnrecognizedFilter),
            };
            unf.push(recon_x);
        }
    }
    return Ok(unf);
}

fn split_to_pixels(data: &[u8], ihdr: IHDR) -> Vec<Pixel> {
    let mut p = 0;
    let mut pixels = Vec::with_capacity(ihdr.width as usize * ihdr.height as usize);
    while p < data.len() {
        match (ihdr.color_type, ihdr.bit_depth) {
            (0, _) => todo!(),
            (2, 8) => pixels.push(Pixel::rgb8m(&data[p..])),
            (2, 16) => pixels.push(Pixel::rgb16m(&data[p..])),
            (4, _) => todo!(),
            (6, 8) => pixels.push(Pixel::rgba8m(&data[p..])),
            (6, 16) => pixels.push(Pixel::rgba16m(&data[p..])),
            (_, _) => unreachable!(), //checked it before in ihdr.valid()
        };
        p += bpp(ihdr) as usize;
    }
    return pixels;
}
/// The function you are trying to find in this module!!!
/// Takes chunks, you loaded and returns you an image (or an error, if the image is corrupted)
pub fn render(chunks: &[Chunk]) -> Result<ProgressImage, ImageErrorKind> {
    if chunks.len() == 0 {
        return Ok(ProgressImage::NotEnough);
    }
    let ihdr = match read_ihdr(&chunks[0]) {
        Some(v) => v,
        _ => return Err(ImageErrorKind::IHDRCorrupt),
    };
    ihdr.valid()?;
    let compressed = merge_idat(chunks);
    let width = (ihdr.width * ihdr.bit_depth as u32 * channels(ihdr) - 1) / 8 + 1;
    let mut data = Vec::new();
    ZlibDecoder::new(&compressed[..])
        .read_to_end(&mut data)
        .ok()
        .ok_or(ImageErrorKind::ZLibError)?;
    let unfiltered = unfilter(&data, width as usize, bpp(ihdr) as usize)?;
    let mut pixels = split_to_pixels(&unfiltered, ihdr);
    let pixels_loaded = pixels.len();
    pixels.resize(
        ihdr.width as usize * ihdr.height as usize,
        Pixel::rgba8(255, 255, 255, 255),
    );
    let image = Image {
        width: ihdr.width,
        height: ihdr.height,
        data: pixels,
    };
    if chunks.last().unwrap().t != 0x49454E44 {
        return Ok(ProgressImage::Part(image));
    } else if pixels_loaded as u64 == image.width as u64 * image.height as u64 {
        return Ok(ProgressImage::Full(image));
    } else {
        return Err(ImageErrorKind::Corrupt);
    }
}
