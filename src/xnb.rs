use std::fs;
use std::path::Path;

/// Clean-room pure-Rust parser for the public Microsoft XNA `.xnb` binary container header,
/// standard LZ4 compressed XNB streams (Stardew Valley 1.5/1.6), and `Texture2D` RGBA surfaces (zero GPL/LGPL code).
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct XnbInfo {
    pub platform: char,
    pub format_version: u8,
    pub compressed: bool,
    pub compression_kind: &'static str,
    pub primary_type: String,
    pub texture_rgba: Option<(usize, usize, Vec<u8>)>,
}

fn read_7bit_encoded_int(data: &[u8], pos: &mut usize) -> Option<usize> {
    let mut result = 0usize;
    let mut shift = 0u32;
    loop {
        if *pos >= data.len() || shift >= 35 {
            return None;
        }
        let b = data[*pos];
        *pos += 1;
        result |= ((b & 0x7F) as usize) << shift;
        if (b & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
    }
}

fn read_xnb_string(data: &[u8], pos: &mut usize) -> Option<String> {
    let len = read_7bit_encoded_int(data, pos)?;
    let end = pos.checked_add(len)?;
    if end > data.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&data[*pos..end]).into_owned();
    *pos = end;
    Some(s)
}

fn read_u32_le(data: &[u8], pos: &mut usize) -> Option<u32> {
    if *pos + 4 > data.len() {
        return None;
    }
    let v = u32::from_le_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]]);
    *pos += 4;
    Some(v)
}

/// Clean-room standard LZ4 block decompressor (public LZ4 block format spec).
fn decompress_lz4_block(src: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    if expected_len > 64 * 1024 * 1024 {
        return Err("XNB 解压尺寸超过 64MB 安全上限".into());
    }
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < src.len() {
        let token = src[i];
        i += 1;
        let mut lit_len = (token >> 4) as usize;
        if lit_len == 15 {
            while i < src.len() {
                let extra = src[i] as usize;
                i += 1;
                lit_len += extra;
                if extra != 255 {
                    break;
                }
            }
        }
        let lit_end = i.checked_add(lit_len).ok_or_else(|| "LZ4 字面量长度溢出".to_string())?;
        if lit_end > src.len() {
            return Err("LZ4 字面量越界".into());
        }
        if out.len().saturating_add(lit_len) > expected_len {
            return Err("LZ4 解压数据超出声明大小".into());
        }
        out.extend_from_slice(&src[i..lit_end]);
        i = lit_end;
        if i >= src.len() || out.len() >= expected_len {
            break;
        }
        if i + 2 > src.len() {
            return Err("LZ4 偏移量截断".into());
        }
        let offset = u16::from_le_bytes([src[i], src[i + 1]]) as usize;
        i += 2;
        if offset == 0 || offset > out.len() {
            return Err("LZ4 无效回溯偏移".into());
        }
        let mut match_len = ((token & 0x0F) as usize) + 4;
        if (token & 0x0F) == 15 {
            while i < src.len() {
                let extra = src[i] as usize;
                i += 1;
                match_len += extra;
                if extra != 255 {
                    break;
                }
            }
        }
        for copy_pos in (out.len() - offset..).take(match_len) {
            if out.len() >= expected_len {
                break;
            }
            let b = out[copy_pos];
            out.push(b);
        }
    }
    Ok(out)
}

/// Inspects an `.xnb` file header and extracts RGBA pixel data for uncompressed & LZ4-compressed Texture2D assets.
pub fn inspect_xnb_file(path: &Path) -> Result<XnbInfo, String> {
    let data = fs::read(path).map_err(|e| format!("读取 XNB 失败: {e}"))?;
    inspect_xnb_bytes(&data)
}

pub fn inspect_xnb_bytes(data: &[u8]) -> Result<XnbInfo, String> {
    if data.len() < 10 || &data[0..3] != b"XNB" {
        return Err("不是有效的 XNB 文件头".into());
    }
    let platform = data[3] as char;
    let format_version = data[4];
    let flags = data[5];
    let is_lzx = (flags & 0x80) != 0;
    let is_lz4 = (flags & 0x40) != 0;

    let (payload, compression_kind): (Vec<u8>, &'static str) = if is_lz4 {
        if data.len() < 14 {
            return Err("LZ4 XNB 文件头不完整".into());
        }
        let mut p = 10usize;
        let decomp_size = read_u32_le(data, &mut p).unwrap_or(0) as usize;
        let raw = decompress_lz4_block(&data[14..], decomp_size)?;
        (raw, "LZ4")
    } else if is_lzx {
        return Ok(XnbInfo {
            platform,
            format_version,
            compressed: true,
            compression_kind: "LZX",
            primary_type: "Compressed XNB (LZX)".into(),
            texture_rgba: None,
        });
    } else {
        (data[10..].to_vec(), "None")
    };

    let mut pos = 0usize;
    let reader_count = read_7bit_encoded_int(&payload, &mut pos).unwrap_or(0);
    if reader_count > 32 {
        return Err("XNB 类型读取器数量超出安全上限".into());
    }
    let mut readers = Vec::new();
    for _ in 0..reader_count {
        if let Some(name) = read_xnb_string(&payload, &mut pos) {
            let _ver = read_u32_le(&payload, &mut pos);
            readers.push(name);
        }
    }
    let _shared_resources = read_7bit_encoded_int(&payload, &mut pos);
    let primary_idx = read_7bit_encoded_int(&payload, &mut pos).unwrap_or(0);
    let primary_type = if primary_idx > 0 && primary_idx <= readers.len() {
        readers[primary_idx - 1].clone()
    } else {
        "Unknown".into()
    };

    let mut texture_rgba = None;
    if primary_type.contains("Texture2DReader") {
        if let (Some(surface_fmt), Some(w), Some(h), Some(_mip_count), Some(byte_len)) = (
            read_u32_le(&payload, &mut pos),
            read_u32_le(&payload, &mut pos),
            read_u32_le(&payload, &mut pos),
            read_u32_le(&payload, &mut pos),
            read_u32_le(&payload, &mut pos),
        ) {
            let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
            if surface_fmt == 0
                && w > 0
                && h > 0
                && w <= 4096
                && h <= 4096
                && (byte_len as usize) >= expected
                && pos.checked_add(expected).is_some_and(|end| end <= payload.len())
            {
                texture_rgba = Some((w as usize, h as usize, payload[pos..pos + expected].to_vec()));
            }
        }
    }

    Ok(XnbInfo {
        platform,
        format_version,
        compressed: is_lz4 || is_lzx,
        compression_kind,
        primary_type,
        texture_rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clean_room_uncompressed_and_lz4_xnb_texture2d() {
        let mut body = Vec::new();
        body.push(1); // 1 type reader
        let rname = b"Microsoft.Xna.Framework.Content.Texture2DReader";
        body.push(rname.len() as u8);
        body.extend_from_slice(rname);
        body.extend_from_slice(&0u32.to_le_bytes()); // reader version
        body.push(0); // 0 shared resources
        body.push(1); // primary type index = 1
        // Texture2D: format=0 (RGBA), 2x2, 1 mip, 16 bytes
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&16u32.to_le_bytes());
        body.extend_from_slice(&[255u8; 16]);

        // Uncompressed XNB
        let mut buf = Vec::new();
        buf.extend_from_slice(b"XNBw");
        buf.push(5);
        buf.push(0);
        buf.extend_from_slice(&((10 + body.len()) as u32).to_le_bytes());
        buf.extend_from_slice(&body);

        let info = inspect_xnb_bytes(&buf).unwrap();
        assert_eq!(info.platform, 'w');
        assert!(!info.compressed);
        assert_eq!(info.compression_kind, "None");
        assert!(info.primary_type.contains("Texture2DReader"));
        let (w, h, rgba) = info.texture_rgba.unwrap();
        assert_eq!((w, h, rgba.len()), (2, 2, 16));

        // LZ4 literal-only XNB
        let mut lz4_stream = Vec::new();
        lz4_stream.push(0xF0); // 15+ literal bytes, 0 match
        let rem = body.len() - 15;
        lz4_stream.push(rem as u8);
        lz4_stream.extend_from_slice(&body);

        let mut lz4_buf = Vec::new();
        lz4_buf.extend_from_slice(b"XNBw");
        lz4_buf.push(5);
        lz4_buf.push(0x40); // LZ4 flag
        lz4_buf.extend_from_slice(&((14 + lz4_stream.len()) as u32).to_le_bytes());
        lz4_buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
        lz4_buf.extend_from_slice(&lz4_stream);

        let info2 = inspect_xnb_bytes(&lz4_buf).unwrap();
        assert!(info2.compressed);
        assert_eq!(info2.compression_kind, "LZ4");
        assert_eq!(info2.texture_rgba.unwrap().2.len(), 16);
    }
}
