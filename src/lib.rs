use std::{
    fmt::Display,
    fs::File,
    io::{BufReader, Read},
    ops::Deref,
    path::{Path, PathBuf},
};

use flate2::read::ZlibDecoder;

pub mod crc;
#[derive(Clone)]
pub struct Chunk {
    offset: usize,
    t: u32,
    data: Vec<u8>,
}
impl Display for Chunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Chunk[type: {}, offset: {}]",
            String::from_utf8(Vec::from(self.t.to_be_bytes())).unwrap(),
            self.offset
        )
    }
}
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
                return None; //error??
            }
            if sign == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
                self.checked = true;
            } else {
                return None; //not a png
            }
            self.pointer = 8;
        }
        let mut len = [0u8; 4];
        if let Err(_) = self.stream.read_exact(&mut len) {
            return None; //error, yet another
        }
        let len = u32::from_be_bytes(len.try_into().unwrap());

        let mut t = [0u8; 4];
        if let Err(_) = self.stream.read_exact(&mut t) {
            return None; //error, yet another
        }
        let t = u32::from_be_bytes(t.try_into().unwrap());
        let mut chunk_data = vec![0u8; len as usize];
        if let Err(_) = self.stream.read_exact(&mut chunk_data) {
            return None;
        }

        let mut crc = [0u8; 4];
        if let Err(_) = self.stream.read_exact(&mut crc) {
            return None; //error, yet another
        }
        let crc = u32::from_be_bytes(crc.try_into().unwrap());
        let calc_crc = crc::update_crc(crc::update_crc(0xFFFFFFFF, &t.to_be_bytes()), &chunk_data)
            ^ 0xFFFFFFFF;
        if crc != calc_crc {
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
    pub fn new(stream: R) -> ChunkGenerator<R> {
        ChunkGenerator {
            checked: false,
            stream,
            pointer: 0,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Pixel {
    r: u16,
    g: u16,
    b: u16,
    a: u16,
}
impl Pixel {
    pub fn new(v: u32) -> Pixel {
        Pixel {
            r: ((v >> 24) as u16) * 257,
            g: ((v >> 16) as u16) * 257,
            b: ((v >> 8) as u16) * 257,
            a: (v as u16) * 257,
        }
    }
    pub fn rgb(&self) -> (u8, u8, u8) {
        (
            (self.r / 257 * (self.a / 257) / 255) as u8,
            (self.g / 257 * (self.a / 257) / 255) as u8,
            (self.b / 257 * (self.a / 257) / 255) as u8,
        )
    }
    pub fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Pixel {
        Pixel {
            r: r as u16 * 257,
            g: g as u16 * 257,
            b: b as u16 * 257,
            a: a as u16 * 257,
        }
    }
    pub fn rgba8m(m: &[u8]) -> Pixel {
        Pixel::rgba8(m[0], m[1], m[2], m[3])
    }
    pub fn rgb8m(m: &[u8]) -> Pixel {
        Pixel::rgba8(m[0], m[1], m[2], 255)
    }
    pub fn rgba16m(m: &[u8]) -> Pixel {
        Pixel {
            r: m[0] as u16 + (m[1] as u16) * 256,
            g: m[2] as u16 + (m[3] as u16) * 256,
            b: m[4] as u16 + (m[5] as u16) * 256,
            a: m[6] as u16 + (m[7] as u16) * 256,
        }
    }
    pub fn rgb16m(m: &[u8]) -> Pixel {
        Pixel {
            r: m[0] as u16 + (m[1] as u16) * 256,
            g: m[2] as u16 + (m[3] as u16) * 256,
            b: m[4] as u16 + (m[5] as u16) * 256,
            a: 255 * 257,
        }
    }
}
#[derive(Clone)]
pub struct Image {
    width: u32,
    height: u32,
    data: Vec<Pixel>,
}
impl Image {
    pub fn open<R: Read>(file: R) -> Option<Image> {
        let chunks = ChunkGenerator::new(BufReader::new(file)).collect();
        match render(&chunks).unwrap() {
            ProgressImage::Full(i) => Some(i),
            ProgressImage::Part(i) => Some(i),
            ProgressImage::NotEnough => None,
        }
    }
}
#[derive(Clone)]
pub enum ProgressImage {
    Full(Image),
    Part(Image),
    NotEnough,
}
#[derive(Clone, Copy)]
pub struct IHDR {
    // 0x49484452
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    compression: u8,
    filter: u8,
    interlace: u8,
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
fn unfilter(data: &[u8], width: usize, bpp: usize) -> Vec<u8> {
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
                _ => filx,
            };
            unf.push(recon_x);
        }
    }
    return unf;
}
fn paeth_predictor(ai: u8, bi: u8, ci: u8) -> u8 {
    let a = ai as i16;
    let b = bi as i16;
    let c = ci as i16;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    let pr = if pa <= pb && pa <= pc {
        ai
    } else if pb <= pc {
        bi
    } else {
        ci
    };
    return pr;
}
fn split_to_pixels(data: &[u8], ihdr: IHDR) -> Vec<Pixel> {
    let mut p = 0;
    let mut pixels = Vec::new();
    while p < data.len() {
        match (ihdr.color_type, ihdr.bit_depth) {
            (0, _) => todo!(),
            (2, 8) => pixels.push(Pixel::rgb8m(&data[p..])),
            (2, 16) => pixels.push(Pixel::rgb16m(&data[p..])),
            (4, _) => todo!(),
            (6, 8) => pixels.push(Pixel::rgba8m(&data[p..])),
            (6, 16) => pixels.push(Pixel::rgba16m(&data[p..])),
            (_, _) => unimplemented!(),
        };
        p += bpp(ihdr) as usize;
    }
    return pixels;
}
fn bpp(ihdr: IHDR) -> u32 {
    (channels(ihdr) * ihdr.bit_depth as u32 / 8).max(1)
}
fn channels(ihdr: IHDR) -> u32 {
    match ihdr.color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => 0,
    }
}
pub fn render(chunks: &Vec<Chunk>) -> Result<ProgressImage, ()> {
    if chunks.len() == 0 {
        return Ok(ProgressImage::NotEnough);
    }
    let ihdr = match read_ihdr(&chunks[0]) {
        Some(v) => v,
        _ => return Err(()),
    };
    let compressed = merge_idat(chunks);
    let width = (ihdr.width * ihdr.bit_depth as u32 * channels(ihdr) - 1) / 8 + 1;
    let mut data = Vec::new();
    let _ = ZlibDecoder::new(&compressed[..]).read_to_end(&mut data);
    let unfiltered = unfilter(&data, width as usize, bpp(ihdr) as usize);
    let pixels = split_to_pixels(&unfiltered, ihdr);
    return Ok(ProgressImage::Full(Image {
        width: ihdr.width,
        height: ihdr.height,
        data: pixels,
    }));
}
pub fn draw(image: Image, size: usize) {
    for y in 0..(size * image.height as usize / image.width as usize) {
        for x in 0..size {
            let y = image.height as usize / size * y;
            let x = image.width as usize / size * x;
            let pixel = image.data[x + (image.width as usize) * y].rgb();
            print!("\x1b[48;2;{};{};{}m  \x1b[0m", pixel.0, pixel.1, pixel.2);
        }
        println!();
    }
}

#[test]
pub fn test() {
    let image = render(
        &ChunkGenerator::new(File::open(Path::new("/home/zenyt/something.png")).unwrap()).collect(),
    )
    .unwrap();
    println!();
    match image {
        ProgressImage::Full(image) => draw(image, 50),
        _ => panic!(),
    }
}
