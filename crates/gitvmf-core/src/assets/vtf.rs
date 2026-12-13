//! Reads Valve texture files (`.vtf`) into plain RGBA images, for previews.
//!
//! Versions 7.0 to 7.5 are read. The image is taken from the first frame,
//! face and slice, at the largest mipmap that fits the requested size. The
//! common formats are decoded: DXT1, DXT3, DXT5 and the 8-bit per channel
//! layouts, plus a few 16-bit ones. Alpha is kept as stored.

use thiserror::Error;

/// An image with 4 bytes per pixel (red, green, blue, alpha), row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels.
    pub rgba: Vec<u8>,
}

impl Image {
    /// The same image with every pixel made opaque.
    pub fn opaque(mut self) -> Image {
        for pixel in self.rgba.as_chunks_mut::<4>().0.iter_mut() {
            pixel[3] = 255;
        }
        self
    }

    /// Shrinks the image by whole steps until both sides are at most
    /// `max_size`, averaging the pixels of each step.
    pub fn fit(self, max_size: u32) -> Image {
        let max_size = max_size.max(1);
        let step = self.width.max(self.height).div_ceil(max_size).max(1);
        if step == 1 {
            return self;
        }
        let width = (self.width / step).max(1);
        let height = (self.height / step).max(1);
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 4];
                let mut count = 0;
                for sy in y * step..((y + 1) * step).min(self.height) {
                    for sx in x * step..((x + 1) * step).min(self.width) {
                        let at = ((sy * self.width + sx) * 4) as usize;
                        for (total, value) in sum.iter_mut().zip(&self.rgba[at..at + 4]) {
                            *total += u32::from(*value);
                        }
                        count += 1;
                    }
                }
                rgba.extend(sum.map(|total| (total / count.max(1)) as u8));
            }
        }
        Image {
            width,
            height,
            rgba,
        }
    }
}

/// Why a texture cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VtfError {
    /// The data is not a VTF file.
    #[error("not a VTF texture")]
    NotVtf,
    /// The pixel format is one gitvmf does not read.
    #[error("texture format {0} cannot be previewed")]
    Unsupported(i32),
    /// The file is shorter than its header says.
    #[error("the texture file is damaged")]
    Damaged,
}

const FLAG_ENVMAP: u32 = 0x4000;
const RESOURCE_HIGH_RES: [u8; 3] = [0x30, 0, 0];

/// The size in bytes of an image of `format`, or `None` for formats that
/// cannot be read.
fn image_size(format: i32, width: u32, height: u32) -> Option<usize> {
    let (width, height) = (width.max(1) as usize, height.max(1) as usize);
    let blocks = width.div_ceil(4) * height.div_ceil(4);
    let pixels = width * height;
    Some(match format {
        13 | 20 => blocks * 8,
        14 | 15 => blocks * 16,
        0 | 1 | 11 | 12 | 16 | 23 | 26 => pixels * 4,
        2 | 3 | 9 | 10 => pixels * 3,
        4 | 6 | 17 | 18 | 19 | 21 | 22 => pixels * 2,
        5 | 7 | 8 => pixels,
        24 | 25 => pixels * 8,
        _ => return None,
    })
}

/// Decodes the image of a VTF file at the largest mipmap whose sides are at
/// most `max_size` (or the smallest one), then shrinks it to fit.
pub fn decode(bytes: &[u8], max_size: u32) -> Result<Image, VtfError> {
    let u16_at = |at: usize| {
        bytes
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or(VtfError::Damaged)
    };
    let u32_at = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or(VtfError::Damaged)
    };
    if bytes.get(..4) != Some(b"VTF\0".as_slice()) {
        return Err(VtfError::NotVtf);
    }
    let minor = u32_at(8)?;
    let header_size = u32_at(12)? as usize;
    let width = u32::from(u16_at(16)?);
    let height = u32::from(u16_at(18)?);
    let flags = u32_at(20)?;
    let frames = usize::from(u16_at(24)?.max(1));
    let first_frame = u16_at(26)?;
    let format = u32_at(52)? as i32;
    let mip_count = u32::from(*bytes.get(56).ok_or(VtfError::Damaged)?).max(1);
    let low_format = u32_at(57)? as i32;
    let low_width = u32::from(*bytes.get(61).ok_or(VtfError::Damaged)?);
    let low_height = u32::from(*bytes.get(62).ok_or(VtfError::Damaged)?);
    let depth = if minor >= 2 {
        u32::from(u16_at(63)?.max(1))
    } else {
        1
    };
    if width == 0 || height == 0 {
        return Err(VtfError::Damaged);
    }
    let faces = if flags & FLAG_ENVMAP == 0 {
        1
    } else if minor < 5 && first_frame != 0xFFFF {
        7
    } else {
        6
    };
    image_size(format, width, height).ok_or(VtfError::Unsupported(format))?;

    let start = if minor >= 3 {
        let count = u32_at(68)? as usize;
        (0..count)
            .map(|index| 80 + index * 8)
            .find(|at| bytes.get(*at..*at + 3) == Some(RESOURCE_HIGH_RES.as_slice()))
            .map(|at| u32_at(at + 4).map(|offset| offset as usize))
            .ok_or(VtfError::Damaged)??
    } else {
        let low = if low_format >= 0 && low_width > 0 && low_height > 0 {
            image_size(low_format, low_width, low_height).unwrap_or(0)
        } else {
            0
        };
        header_size + low
    };

    // Mipmaps are stored from the smallest to the largest.
    let mip = (0..mip_count)
        .find(|level| (width >> level).max(height >> level) <= max_size)
        .unwrap_or(mip_count - 1);
    let mut at = start;
    for level in (mip + 1..mip_count).rev() {
        let size = image_size(format, width >> level, height >> level).unwrap_or(0);
        at += size * frames * faces * (depth >> level).max(1) as usize;
    }
    let (mip_width, mip_height) = ((width >> mip).max(1), (height >> mip).max(1));
    let size = image_size(format, mip_width, mip_height).unwrap_or(0);
    let data = bytes.get(at..at + size).ok_or(VtfError::Damaged)?;
    let rgba = to_rgba(format, mip_width, mip_height, data)?;
    Ok(Image {
        width: mip_width,
        height: mip_height,
        rgba,
    }
    .fit(max_size))
}

fn to_rgba(format: i32, width: u32, height: u32, data: &[u8]) -> Result<Vec<u8>, VtfError> {
    let pixels = (width * height) as usize;
    let mut out = Vec::with_capacity(pixels * 4);
    let u16s = || {
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
    };
    let scale = |value: u32, bits: u32| ((value * 255) / ((1 << bits) - 1)) as u8;
    match format {
        13 | 20 | 14 | 15 => return Ok(decode_dxt(format, width, height, data)),
        0 => out.extend_from_slice(&data[..pixels * 4]),
        1 => data
            .as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| out.extend([p[3], p[2], p[1], p[0]])),
        11 => data
            .as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| out.extend([p[1], p[2], p[3], p[0]])),
        12 => data
            .as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| out.extend([p[2], p[1], p[0], p[3]])),
        16 => data
            .as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| out.extend([p[2], p[1], p[0], 255])),
        23 | 26 => data
            .as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| out.extend([p[0], p[1], p[2], 255])),
        2 | 9 => data
            .as_chunks::<3>()
            .0
            .iter()
            .for_each(|p| out.extend([p[0], p[1], p[2], 255])),
        3 | 10 => data
            .as_chunks::<3>()
            .0
            .iter()
            .for_each(|p| out.extend([p[2], p[1], p[0], 255])),
        5 | 7 => data.iter().for_each(|&l| out.extend([l, l, l, 255])),
        8 => data.iter().for_each(|&a| out.extend([255, 255, 255, a])),
        6 => data
            .as_chunks::<2>()
            .0
            .iter()
            .for_each(|p| out.extend([p[0], p[0], p[0], p[1]])),
        22 => data
            .as_chunks::<2>()
            .0
            .iter()
            .for_each(|p| out.extend([p[0], p[1], 0, 255])),
        4 => u16s().for_each(|v| {
            out.extend([
                scale(v & 31, 5),
                scale((v >> 5) & 63, 6),
                scale(v >> 11, 5),
                255,
            ])
        }),
        17 => u16s().for_each(|v| {
            out.extend([
                scale(v >> 11, 5),
                scale((v >> 5) & 63, 6),
                scale(v & 31, 5),
                255,
            ])
        }),
        18 | 21 => u16s().for_each(|v| {
            let alpha = if format == 18 || v >> 15 == 1 { 255 } else { 0 };
            out.extend([
                scale((v >> 10) & 31, 5),
                scale((v >> 5) & 31, 5),
                scale(v & 31, 5),
                alpha,
            ])
        }),
        19 => u16s().for_each(|v| {
            out.extend([
                scale((v >> 8) & 15, 4),
                scale((v >> 4) & 15, 4),
                scale(v & 15, 4),
                scale(v >> 12, 4),
            ])
        }),
        25 => data
            .as_chunks::<8>()
            .0
            .iter()
            .for_each(|p| out.extend([p[1], p[3], p[5], p[7]])),
        24 => data.as_chunks::<8>().0.iter().for_each(|p| {
            let channel = |at: usize| {
                let value = half_to_f32(u16::from_le_bytes([p[at], p[at + 1]]));
                (value.clamp(0.0, 1.0) * 255.0) as u8
            };
            out.extend([channel(0), channel(2), channel(4), 255]);
        }),
        _ => return Err(VtfError::Unsupported(format)),
    }
    Ok(out)
}

fn half_to_f32(half: u16) -> f32 {
    let sign = if half >> 15 == 1 { -1.0 } else { 1.0 };
    let exponent = i32::from((half >> 10) & 31);
    let fraction = f32::from(half & 1023);
    match exponent {
        0 => sign * fraction * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
    }
}

/// Decodes DXT1 (13 and 20), DXT3 (14) and DXT5 (15) blocks.
fn decode_dxt(format: i32, width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let mut out = vec![0u8; width * height * 4];
    let block_size = if matches!(format, 13 | 20) { 8 } else { 16 };
    let blocks_wide = width.div_ceil(4);
    for (index, block) in data.chunks_exact(block_size).enumerate() {
        let (bx, by) = (index % blocks_wide * 4, index / blocks_wide * 4);
        let color = &block[block_size - 8..];
        let alpha = alpha_values(format, &block[..block_size - 8]);
        let c0 = u16::from_le_bytes([color[0], color[1]]);
        let c1 = u16::from_le_bytes([color[2], color[3]]);
        let expand = |c: u16| {
            let c = u32::from(c);
            [
                ((c >> 11) * 255 / 31) as u8,
                (((c >> 5) & 63) * 255 / 63) as u8,
                ((c & 31) * 255 / 31) as u8,
            ]
        };
        let (a, b) = (expand(c0), expand(c1));
        let mix = |wa: u16, wb: u16, total: u16| {
            [0, 1, 2].map(|i| ((u16::from(a[i]) * wa + u16::from(b[i]) * wb) / total) as u8)
        };
        let four_colors = c0 > c1 || block_size == 16;
        let palette = [
            [a[0], a[1], a[2], 255],
            [b[0], b[1], b[2], 255],
            if four_colors {
                let m = mix(2, 1, 3);
                [m[0], m[1], m[2], 255]
            } else {
                let m = mix(1, 1, 2);
                [m[0], m[1], m[2], 255]
            },
            if four_colors {
                let m = mix(1, 2, 3);
                [m[0], m[1], m[2], 255]
            } else {
                [0, 0, 0, if block_size == 8 { 0 } else { 255 }]
            },
        ];
        let codes = u32::from_le_bytes([color[4], color[5], color[6], color[7]]);
        for pixel in 0..16 {
            let (x, y) = (bx + pixel % 4, by + pixel / 4);
            if x >= width || y >= height {
                continue;
            }
            let mut rgba = palette[((codes >> (pixel * 2)) & 3) as usize];
            if let Some(alpha) = &alpha {
                rgba[3] = alpha[pixel];
            }
            let at = (y * width + x) * 4;
            out[at..at + 4].copy_from_slice(&rgba);
        }
    }
    out
}

/// The 16 alpha values of a DXT3 or DXT5 block, `None` for DXT1.
fn alpha_values(format: i32, block: &[u8]) -> Option<[u8; 16]> {
    let mut alpha = [255u8; 16];
    match format {
        14 => {
            for (pixel, value) in alpha.iter_mut().enumerate() {
                let nibble = (block[pixel / 2] >> ((pixel % 2) * 4)) & 15;
                *value = nibble * 17;
            }
        }
        15 => {
            let (a0, a1) = (u16::from(block[0]), u16::from(block[1]));
            let mut table = [0u16; 8];
            table[0] = a0;
            table[1] = a1;
            if a0 > a1 {
                for i in 1..7 {
                    table[i + 1] = ((7 - i as u16) * a0 + i as u16 * a1) / 7;
                }
            } else {
                for i in 1..5 {
                    table[i + 1] = ((5 - i as u16) * a0 + i as u16 * a1) / 5;
                }
                table[6] = 0;
                table[7] = 255;
            }
            let mut bits = 0u64;
            for (i, byte) in block[2..8].iter().enumerate() {
                bits |= u64::from(*byte) << (8 * i);
            }
            for (pixel, value) in alpha.iter_mut().enumerate() {
                *value = table[((bits >> (pixel * 3)) & 7) as usize] as u8;
            }
        }
        _ => return None,
    }
    Some(alpha)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A VTF 7.2 file with one image of `format` and the given mipmaps
    /// (largest first), no low resolution image.
    pub(crate) fn vtf(format: i32, width: u16, height: u16, mips: &[&[u8]]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(b"VTF\0");
        bytes.extend(7u32.to_le_bytes());
        bytes.extend(2u32.to_le_bytes());
        bytes.extend(80u32.to_le_bytes()); // header size
        bytes.extend(width.to_le_bytes());
        bytes.extend(height.to_le_bytes());
        bytes.extend(0u32.to_le_bytes()); // flags
        bytes.extend(1u16.to_le_bytes()); // frames
        bytes.extend(0u16.to_le_bytes()); // first frame
        bytes.extend([0u8; 4]);
        bytes.extend([0u8; 12]); // reflectivity
        bytes.extend([0u8; 4]);
        bytes.extend(1f32.to_le_bytes()); // bumpmap scale
        bytes.extend(format.to_le_bytes());
        bytes.push(u8::try_from(mips.len()).unwrap());
        bytes.extend((-1i32).to_le_bytes()); // no low resolution image
        bytes.extend([0u8, 0u8]);
        bytes.extend(1u16.to_le_bytes()); // depth
        bytes.resize(80, 0);
        for mip in mips.iter().rev() {
            bytes.extend(*mip);
        }
        bytes
    }

    #[test]
    fn reads_plain_formats_and_picks_a_mipmap() {
        // 2x2 BGR888 with a 1x1 mipmap.
        let large = [0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255];
        let small = [10, 20, 30];
        let bytes = vtf(3, 2, 2, &[&large, &small]);
        let image = decode(&bytes, 256).unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(&image.rgba[..8], &[255, 0, 0, 255, 0, 255, 0, 255]);
        let image = decode(&bytes, 1).unwrap();
        assert_eq!(image.rgba, [30, 20, 10, 255]);
    }

    #[test]
    fn reads_dxt_blocks() {
        // One DXT1 block: color 0 pure red, color 1 pure blue, every pixel
        // uses color 0 except the second, which uses color 1.
        let block = [0x00, 0xF8, 0x1F, 0x00, 0b0000_0100, 0, 0, 0];
        let image = decode(&vtf(13, 4, 4, &[&block]), 64).unwrap();
        assert_eq!(&image.rgba[..8], &[255, 0, 0, 255, 0, 0, 255, 255]);

        // DXT5: alpha 255 and 0, pixel 0 uses alpha code 1.
        let mut block5 = vec![255, 0, 1, 0, 0, 0, 0, 0];
        block5.extend(block);
        let image = decode(&vtf(15, 4, 4, &[&block5]), 64).unwrap();
        assert_eq!(image.rgba[3], 0);
        assert_eq!(image.rgba[7], 255);
    }

    #[test]
    fn large_images_are_shrunk_and_bad_data_refused() {
        let pixels = vec![200u8; 8 * 8 * 4];
        let image = decode(&vtf(0, 8, 8, &[&pixels]), 2).unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(image.rgba[0], 200);
        assert_eq!(decode(b"nope", 64), Err(VtfError::NotVtf));
        let mut short = vtf(0, 8, 8, &[&pixels]);
        short.truncate(100);
        assert_eq!(decode(&short, 64), Err(VtfError::Damaged));
        assert_eq!(
            decode(&vtf(99, 4, 4, &[&[0; 4]]), 64),
            Err(VtfError::Unsupported(99))
        );
    }
}
