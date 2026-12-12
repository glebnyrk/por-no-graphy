use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use crate::decode::{ChunkGenerator, ProgressImage, render};

pub mod crc;
pub mod decode;
mod utils;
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
        &ChunkGenerator::new(File::open(Path::new("/home/zenyt/zenyt.png")).unwrap()).collect(),
    )
    .unwrap();
    println!();
    match image {
        ProgressImage::Full(image) => draw(image, 50),
        _ => panic!(),
    }
}
