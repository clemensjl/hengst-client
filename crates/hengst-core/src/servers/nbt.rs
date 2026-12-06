//! Uncompressed NBT as `servers.dat` uses it. Reads with hard limits (size, depth, entries) and
//! keeps every tag, so a file written back loses nothing the launcher does not know.

/// Largest file read.
pub(crate) const MAX_BYTES: usize = 1024 * 1024;
/// Deepest nesting of compounds and lists, the root compound counting as 1.
pub(crate) const MAX_DEPTH: usize = 16;
/// Most entries of one list or compound.
pub(crate) const MAX_ENTRIES: usize = 1000;

/// A tag. Strings and names stay in their raw modified UTF-8 bytes, floats in their bits, so a
/// file read and written again is the same byte for byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(u32),
    Double(u64),
    ByteArray(Vec<u8>),
    String(Vec<u8>),
    /// Element type, elements.
    List(u8, Vec<Tag>),
    Compound(Vec<(Vec<u8>, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List(..) => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }
}

type Fail = &'static str;

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Fail> {
        let end = self.pos.checked_add(n).ok_or("cut off")?;
        let s = self.b.get(self.pos..end).ok_or("cut off")?;
        self.pos = end;
        Ok(s)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Fail> {
        Ok(self.take(N)?.try_into().expect("length checked"))
    }

    fn u8(&mut self) -> Result<u8, Fail> {
        Ok(self.take(1)?[0])
    }

    fn i32(&mut self) -> Result<i32, Fail> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    fn string(&mut self) -> Result<Vec<u8>, Fail> {
        let n = u16::from_be_bytes(self.array()?) as usize;
        Ok(self.take(n)?.to_vec())
    }

    /// An array length: not negative, and the elements of `size` bytes must be there.
    fn len(&mut self, size: usize) -> Result<usize, Fail> {
        let n = usize::try_from(self.i32()?).map_err(|_| "negative length")?;
        if n.saturating_mul(size) > self.b.len() - self.pos {
            return Err("cut off");
        }
        Ok(n)
    }

    fn payload(&mut self, id: u8, depth: usize) -> Result<Tag, Fail> {
        Ok(match id {
            1 => Tag::Byte(self.u8()? as i8),
            2 => Tag::Short(i16::from_be_bytes(self.array()?)),
            3 => Tag::Int(self.i32()?),
            4 => Tag::Long(i64::from_be_bytes(self.array()?)),
            5 => Tag::Float(u32::from_be_bytes(self.array()?)),
            6 => Tag::Double(u64::from_be_bytes(self.array()?)),
            7 => {
                let n = self.len(1)?;
                Tag::ByteArray(self.take(n)?.to_vec())
            }
            8 => Tag::String(self.string()?),
            9 => {
                if depth >= MAX_DEPTH {
                    return Err("nested too deep");
                }
                let elem = self.u8()?;
                let n = usize::try_from(self.i32()?).map_err(|_| "negative length")?;
                if n > MAX_ENTRIES {
                    return Err("too many entries");
                }
                if elem == 0 && n > 0 {
                    return Err("a list of end tags");
                }
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.payload(elem, depth + 1)?);
                }
                Tag::List(elem, items)
            }
            10 => {
                if depth >= MAX_DEPTH {
                    return Err("nested too deep");
                }
                let mut entries = Vec::new();
                loop {
                    let id = self.u8()?;
                    if id == 0 {
                        break;
                    }
                    if entries.len() == MAX_ENTRIES {
                        return Err("too many entries");
                    }
                    let name = self.string()?;
                    entries.push((name, self.payload(id, depth + 1)?));
                }
                Tag::Compound(entries)
            }
            11 => {
                let n = self.len(4)?;
                Tag::IntArray((0..n).map(|_| self.i32()).collect::<Result<_, _>>()?)
            }
            12 => {
                let n = self.len(8)?;
                Tag::LongArray(
                    (0..n)
                        .map(|_| Ok(i64::from_be_bytes(self.array()?)))
                        .collect::<Result<_, Fail>>()?,
                )
            }
            _ => return Err("unknown tag type"),
        })
    }
}

/// The root compound and its name. Anything after it, a root of another type, a file over
/// `MAX_BYTES`, nesting over `MAX_DEPTH` or a list or compound over `MAX_ENTRIES` is refused.
pub(crate) fn read(bytes: &[u8]) -> Result<(Vec<u8>, Tag), Fail> {
    if bytes.len() > MAX_BYTES {
        return Err("too large");
    }
    let mut r = Reader { b: bytes, pos: 0 };
    if r.u8()? != 10 {
        return Err("the root is no compound");
    }
    let name = r.string()?;
    let root = r.payload(10, 0)?;
    if r.pos != bytes.len() {
        return Err("data after the end");
    }
    Ok((name, root))
}

fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    // Strings come from `read` or from checked names and addresses, far below 64 KiB.
    let n = u16::try_from(s.len()).unwrap_or(u16::MAX);
    out.extend(n.to_be_bytes());
    out.extend(&s[..n as usize]);
}

fn put_len(out: &mut Vec<u8>, n: usize) {
    out.extend(i32::try_from(n).unwrap_or(i32::MAX).to_be_bytes());
}

fn put(out: &mut Vec<u8>, tag: &Tag) {
    match tag {
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend(v.to_be_bytes()),
        Tag::Int(v) => out.extend(v.to_be_bytes()),
        Tag::Long(v) => out.extend(v.to_be_bytes()),
        Tag::Float(v) => out.extend(v.to_be_bytes()),
        Tag::Double(v) => out.extend(v.to_be_bytes()),
        Tag::ByteArray(v) => {
            put_len(out, v.len());
            out.extend(v);
        }
        Tag::String(v) => put_string(out, v),
        Tag::List(elem, items) => {
            out.push(*elem);
            put_len(out, items.len());
            for item in items {
                put(out, item);
            }
        }
        Tag::Compound(entries) => {
            for (name, value) in entries {
                out.push(value.id());
                put_string(out, name);
                put(out, value);
            }
            out.push(0);
        }
        Tag::IntArray(v) => {
            put_len(out, v.len());
            for x in v {
                out.extend(x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            put_len(out, v.len());
            for x in v {
                out.extend(x.to_be_bytes());
            }
        }
    }
}

/// A file with `root` (a compound) named `name`.
pub(crate) fn write(name: &[u8], root: &Tag) -> Vec<u8> {
    let mut out = vec![root.id()];
    put_string(&mut out, name);
    put(&mut out, root);
    out
}

/// Java's modified UTF-8: NUL as two bytes, characters outside the BMP as two surrogates of three
/// bytes each.
pub(crate) fn mutf8_encode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x0001..=0x007F => out.push(u as u8),
            0x0000 | 0x0080..=0x07FF => {
                out.push(0xC0 | (u >> 6) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                out.push(0xE0 | (u >> 12) as u8);
                out.push(0x80 | ((u >> 6) & 0x3F) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    out
}

/// Modified UTF-8 to text; broken sequences become U+FFFD.
pub(crate) fn mutf8_decode(b: &[u8]) -> String {
    let mut units = Vec::with_capacity(b.len());
    let mut i = 0;
    let cont = |i: usize| {
        b.get(i)
            .filter(|&&c| c & 0xC0 == 0x80)
            .map(|&c| (c & 0x3F) as u16)
    };
    while i < b.len() {
        let c = b[i];
        if c < 0x80 {
            units.push(c as u16);
            i += 1;
        } else if c & 0xE0 == 0xC0 {
            match cont(i + 1) {
                Some(x) => {
                    units.push(((c & 0x1F) as u16) << 6 | x);
                    i += 2;
                }
                None => {
                    units.push(0xFFFD);
                    i += 1;
                }
            }
        } else if c & 0xF0 == 0xE0 {
            match (cont(i + 1), cont(i + 2)) {
                (Some(x), Some(y)) => {
                    units.push(((c & 0x0F) as u16) << 12 | x << 6 | y);
                    i += 3;
                }
                _ => {
                    units.push(0xFFFD);
                    i += 1;
                }
            }
        } else {
            units.push(0xFFFD);
            i += 1;
        }
    }
    String::from_utf16_lossy(&units)
}
