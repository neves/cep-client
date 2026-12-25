#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub start: u32,
    pub len: u32,
}

#[inline(always)]
pub fn u32at(data: &[u8], off: usize) -> usize {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]) as usize
}

#[inline(always)]
pub fn u64at(data: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        data[off],
        data[off + 1],
        data[off + 2],
        data[off + 3],
        data[off + 4],
        data[off + 5],
        data[off + 6],
        data[off + 7],
    ])
}

pub fn parse_cep(arg: &str) -> Option<(usize, [u8; 8])> {
    let mut digits = [0u8; 8];
    let mut len = 0usize;
    let mut n = 0usize;
    for &b in arg.as_bytes() {
        if b == b'-' {
            continue;
        }
        if len >= 8 || !b.is_ascii_digit() {
            return None;
        }
        digits[len] = b;
        n = n * 10 + (b - b'0') as usize;
        len += 1;
    }
    if len == 8 {
        Some((n, digits))
    } else {
        None
    }
}

pub fn varint(data: &[u8], p: &mut usize) -> usize {
    let mut n = 0usize;
    let mut shift = 0;
    loop {
        let b = data[*p];
        *p += 1;
        n |= ((b & 127) as usize) << shift;
        if b < 128 {
            return n;
        }
        shift += 7;
    }
}

pub fn read_text(data: &[u8], p: &mut usize) -> Text {
    let len = varint(data, p);
    let r = Text {
        start: *p as u32,
        len: len as u32,
    };
    *p += len;
    r
}

pub fn text(data: &[u8], r: Text) -> &str {
    std::str::from_utf8(&data[r.start as usize..r.start as usize + r.len as usize]).unwrap()
}
