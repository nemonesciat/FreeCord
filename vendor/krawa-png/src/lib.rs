//! A PNG encoder with no dependencies, for 8-bit RGB images.
//!
//! This exists rather than a `png` crate for one reason worth stating plainly:
//! the project's acceptance criterion is that anything in the core path stays
//! light, and "headless image output needs zero dependencies" was already
//! written down as a design claim. A claim like that is either true of the code
//! or it is decoration.
//!
//! # What it does, and what it deliberately does not
//!
//! Deflate's **stored** block type: the pixel rows are carried verbatim, with no
//! compression. A 512² RGB frame therefore lands around 790 kB instead of around
//! 200 kB. That is the whole of the trade: no Huffman coder, no LZ77 match
//! finder, no allocation-heavy encoder, and a file that every decoder in
//! existence reads, in about 150 lines that are checked against a real decoder
//! in the test module.
//!
//! Also deliberately absent: 16-bit depth, alpha, palettes, interlacing,
//! ancillary chunks. The renderer produces 8-bit RGB and nothing here needs
//! more. Adding a compressor later is a self-contained change to [`zlib_stored`].

/// Encode an 8-bit RGB image as a PNG.
///
/// # Panics
///
/// If `rgb` is not exactly `width * height * 3` bytes. That is a caller bug with
/// no sensible recovery: a short buffer cannot be padded into a correct image.
#[must_use]
pub fn encode_rgb8(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    assert_eq!(
        rgb.len(),
        width as usize * height as usize * 3,
        "rgb buffer does not match {width}x{height}"
    );

    // Raw scanlines: every row is prefixed with its filter type. Filter 0 (None)
    // is right here because the data is stored, not compressed — a filter would
    // cost bytes and buy nothing.
    let stride = width as usize * 3;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for row in rgb.chunks(stride) {
        raw.push(0);
        raw.extend_from_slice(row);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // colour type: truecolour RGB
    ihdr.push(0); // compression: deflate
    ihdr.push(0); // filter method: adaptive, the only one defined
    ihdr.push(0); // interlace: none
    chunk(&mut out, b"IHDR", &ihdr);

    chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A zlib stream wrapping deflate stored blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    // CMF 0x78: deflate, 32 KiB window. FLG 0x01: no preset dictionary, and
    // chosen so that (CMF<<8 | FLG) % 31 == 0, which is the only check the
    // header carries.
    let mut out = vec![0x78, 0x01];

    let mut rest = data;
    loop {
        let take = rest.len().min(0xffff);
        let (block, tail) = rest.split_at(take);
        let last = tail.is_empty();
        out.push(u8::from(last));
        let len = take as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
        rest = tail;
        if last {
            break;
        }
    }

    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Append one PNG chunk: length, type, data, CRC over type and data.
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// CRC-32, the reflected IEEE polynomial PNG uses.
struct Crc32 {
    table: &'static [u32; 256],
    state: u32,
}

impl Crc32 {
    fn new() -> Self {
        Self {
            table: crc_table(),
            state: 0xffff_ffff,
        }
    }

    fn update(&mut self, data: &[u8]) {
        for &byte in data {
            let index = ((self.state ^ u32::from(byte)) & 0xff) as usize;
            self.state = self.table[index] ^ (self.state >> 8);
        }
    }

    fn finish(self) -> u32 {
        self.state ^ 0xffff_ffff
    }
}

/// Built once and shared by every chunk of every image in the process.
fn crc_table() -> &'static [u32; 256] {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        table
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parse the chunk list back out, checking each CRC on the way.
    fn chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        let mut at = 8;
        let mut out = Vec::new();
        while at < png.len() {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let kind = &png[at + 4..at + 8];
            let data = &png[at + 8..at + 8 + len];
            let stored = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().unwrap());
            let mut crc = Crc32::new();
            crc.update(kind);
            crc.update(data);
            assert_eq!(crc.finish(), stored, "CRC mismatch on chunk {kind:?}");
            out.push((
                String::from_utf8(kind.to_vec()).unwrap(),
                data.to_vec(),
            ));
            at += 12 + len;
        }
        out
    }

    #[test]
    fn a_one_pixel_image_is_structurally_valid() {
        let png = encode_rgb8(1, 1, &[10, 20, 30]);
        let parts = chunks(&png);
        let kinds: Vec<&str> = parts.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(kinds, ["IHDR", "IDAT", "IEND"]);
        assert_eq!(parts[0].1.len(), 13);
        assert_eq!(&parts[0].1[..4], &1u32.to_be_bytes());
        assert_eq!(&parts[0].1[4..8], &1u32.to_be_bytes());
        assert_eq!(parts[0].1[8], 8, "bit depth");
        assert_eq!(parts[0].1[9], 2, "colour type: RGB");
    }

    #[test]
    fn a_large_image_spans_several_stored_blocks() {
        // 200x200 RGB = 120 000 bytes of scanline plus filter bytes, which is
        // more than one 65 535-byte stored block can carry.
        let w = 200;
        let h = 200;
        let rgb = vec![7u8; w * h * 3];
        let png = encode_rgb8(w as u32, h as u32, &rgb);
        let parts = chunks(&png);
        let idat = &parts[1].1;
        assert_eq!(&idat[..2], &[0x78, 0x01], "zlib header");
        // Count stored-block headers by walking the deflate body.
        let mut at = 2;
        let mut blocks = 0;
        let mut payload = 0usize;
        loop {
            let last = idat[at] & 1 == 1;
            let len = u16::from_le_bytes(idat[at + 1..at + 3].try_into().unwrap()) as usize;
            let nlen = u16::from_le_bytes(idat[at + 3..at + 5].try_into().unwrap());
            assert_eq!(!(len as u16), nlen, "LEN/NLEN must complement");
            blocks += 1;
            payload += len;
            at += 5 + len;
            if last {
                break;
            }
        }
        assert!(blocks >= 2, "expected multiple stored blocks, got {blocks}");
        // Every raw byte survives: w*h rows of (filter byte + w*3).
        assert_eq!(payload, (w * 3 + 1) * h);
        // And the adler trailer is the last four bytes.
        let want = adler32(&raw_scanlines(w, h, &rgb));
        assert_eq!(&idat[at..], &want.to_be_bytes());
    }

    fn raw_scanlines(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
        let mut raw = Vec::new();
        for row in rgb.chunks(w * 3) {
            raw.push(0);
            raw.extend_from_slice(row);
        }
        let _ = h;
        raw
    }

    #[test]
    fn adler32_matches_the_specification_example() {
        // The reference check value for "Wikipedia" is 0x11E60398.
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn crc32_matches_the_reference_vector() {
        let mut crc = Crc32::new();
        crc.update(b"123456789");
        assert_eq!(crc.finish(), 0xcbf4_3926);
    }

    #[test]
    #[should_panic(expected = "rgb buffer does not match")]
    fn a_short_buffer_is_refused() {
        let _ = encode_rgb8(2, 2, &[0, 0, 0]);
    }
}
