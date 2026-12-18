use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use crate::{
    decode::{ChunkGenerator, ProgressImage, render},
    encode::{EncodingOptions, encode},
};

pub mod crc;
pub mod decode;
pub mod encode;
mod utils;
#[derive(Clone, Copy)]
pub struct Pixel {
    pub(crate) r: u16,
    pub(crate) g: u16,
    pub(crate) b: u16,
    pub(crate) a: u16,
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
    pub fn to_rgb16m(&self) -> Vec<u8> {
        vec![
            (self.r / 256) as u8,
            self.r as u8,
            (self.g / 256) as u8,
            self.g as u8,
            (self.b / 256) as u8,
            self.b as u8,
        ]
    }
    pub fn to_rgb8m(&self) -> Vec<u8> {
        vec![
            (self.r / 257) as u8,
            (self.g / 257) as u8,
            (self.b / 257) as u8,
        ]
    }
}
/// An abstract image structure
/// Contains only size and pixels inside
#[derive(Clone)]
pub struct Image {
    width: u32,
    height: u32,
    data: Vec<Pixel>,
}
impl Image {
    /// Fast open of local images. Returns only fully downloaded images
    pub fn open<R: Read>(file: R) -> Option<Image> {
        let chunks: Vec<Chunk> = ChunkGenerator::new(BufReader::new(file)).collect();
        match render(&chunks).unwrap() {
            ProgressImage::Full(i) => Some(i),
            ProgressImage::Part(_) => None,
            ProgressImage::NotEnough => None,
        }
    }
    pub fn get_width(&self) -> u32 {
        return self.width;
    }
    pub fn get_height(&self) -> u32 {
        return self.height;
    }
    pub fn new(width: u32, height: u32, mut pixels: Vec<Pixel>) -> Image {
        pixels.resize(width as usize * height as usize, Pixel::new(0xFFFFFFFF));
        Image {
            width,
            height,
            data: pixels,
        }
    }
    pub fn get(&self, x: usize, y: usize) -> Option<Pixel> {
        if x < self.get_width() as usize && y < self.get_height() as usize {
            return Some(self.data[x + self.get_width() as usize * y]);
        } else {
            return None;
        }
    }
    pub fn get_by_index(&self, idx: usize) -> Option<Pixel> {
        return self.data.get(idx).map(|x| x.clone());
    }
}
/// So, the Chunk from the PNG documentation
#[derive(Clone)]
pub struct Chunk {
    offset: usize,
    t: u32,
    data: Vec<u8>,
}
pub fn draw(image: &Image, size: usize) {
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
    let image = Image::open(File::open(Path::new("/home/zenyt/zenyt.png")).unwrap()).unwrap();
    println!();
    draw(&image, 50);
    let image2: Vec<_> =
        ChunkGenerator::new(&encode(&image, &EncodingOptions::default())[..]).collect();
    let image2 = render(&image2);
    match image2.unwrap() {
        ProgressImage::Full(i) => draw(&i, 50),
        ProgressImage::Part(i) => draw(&i, 50),
        ProgressImage::NotEnough => panic!(),
    }
    // draw(&image2, 50);
}
