//! Strict, bounded PNG container validation for local magazine proofs.
//! Native SVG viewers decode the image data; this does not implement DEFLATE.

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_BYTES: usize = 12 * 1024 * 1024;
const MAX_EDGE: u32 = 4096;

fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().expect("fixed PNG field width"))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut lut = [0u32; 256];
    for (i, value) in lut.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb8_8320 * (c & 1));
        }
        *value = c;
    }
    !bytes
        .iter()
        .fold(!0u32, |a, &b| (a >> 8) ^ lut[((a as u8) ^ b) as usize])
}

fn chunk_crc_is_valid(typed: &[u8], crc: &[u8]) -> bool {
    crc32(typed) == be32(crc)
}

pub(super) fn sanitize_png(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut rest = bytes.strip_prefix(SIGNATURE)?;
    let mut clean = Vec::with_capacity(bytes.len());
    clean.extend_from_slice(SIGNATURE);
    let mut header = false;
    let mut idat_bytes = 0usize;
    let mut idat_finished = false;
    let mut chunks = 0;
    while !rest.is_empty() {
        chunks += 1;
        if chunks > 2048 {
            return None;
        }
        let len = usize::try_from(be32(rest.get(..4)?)).ok()?;
        let end = len.checked_add(8)?;
        let typed = rest.get(4..end)?;
        let trailer = end.checked_add(4)?;
        if !chunk_crc_is_valid(typed, rest.get(end..trailer)?) {
            return None;
        }
        let (kind, data) = typed.split_at(4);
        match kind {
            b"IHDR" if !header && data.len() == 13 => {
                let w = be32(&data[..4]);
                let h = be32(&data[4..8]);
                if !(1..=MAX_EDGE).contains(&w)
                    || !(1..=MAX_EDGE).contains(&h)
                    || data[8] != 8
                    || !matches!(data[9], 2 | 6)
                    || data[10..] != [0, 0, 0]
                {
                    return None;
                }
                header = true;
                clean.extend_from_slice(&rest[..trailer]);
            }
            b"IDAT" if header && !idat_finished => {
                idat_bytes += data.len();
                clean.extend_from_slice(&rest[..trailer]);
            }
            b"IEND" if header && idat_bytes >= 6 && data.is_empty() && trailer == rest.len() => {
                clean.extend_from_slice(&rest[..trailer]);
                return Some(clean);
            }
            // Do not silently ignore animation or transparency that affects image semantics.
            b"acTL" | b"fcTL" | b"fdAT" | b"tRNS" => return None,
            kind if header
                && kind[0].is_ascii_lowercase()
                && kind[2].is_ascii_uppercase()
                && kind.iter().all(u8::is_ascii_alphabetic) =>
            {
                // Strip ancillary chunks (text, ICC, EXIF, etc.) from simple proof artwork.
                // Treat a profile change as out-of-scope for press color fidelity.
                idat_finished |= idat_bytes > 0;
            }
            _ => return None,
        }
        rest = &rest[trailer..];
    }
    None
}

pub(super) fn base64(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let a = group[0];
        let b = *group.get(1).unwrap_or(&0);
        let c = *group.get(2).unwrap_or(&0);
        result.push(alphabet[usize::from(a >> 2)] as char);
        result.push(alphabet[usize::from((a << 4 | b >> 4) & 63)] as char);
        result.push(if group.len() >= 2 {
            alphabet[usize::from((b << 2 | c >> 6) & 63)] as char
        } else {
            '='
        });
        result.push(if group.len() == 3 {
            alphabet[usize::from(c & 63)] as char
        } else {
            '='
        });
    }
    result
}
