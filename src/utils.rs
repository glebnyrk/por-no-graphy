use crate::decode::IHDR;

pub fn paeth_predictor(ai: u8, bi: u8, ci: u8) -> u8 {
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
pub fn bpp(ihdr: IHDR) -> u32 {
    (channels(ihdr) * ihdr.bit_depth as u32 / 8).max(1)
}
pub fn channels(ihdr: IHDR) -> u32 {
    match ihdr.color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => 0,
    }
}
