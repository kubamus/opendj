//! A small MessagePack reader: enough for the metadata preset files carry
//! (maps, arrays, text, numbers), into `serde_json` values. Binary data
//! comes out as an array of bytes; extension types are skipped as null.

use serde_json::{Map, Number, Value};

/// The first value in `bytes`.
pub fn read(bytes: &[u8]) -> Result<Value, String> {
    let mut r = Reader { bytes, at: 0 };
    r.value(0)
}

/// How deep maps and arrays may nest, so a damaged file can't overflow
/// the stack.
const DEPTH: usize = 32;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len());
        let end = end.ok_or("it ends early")?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn uint(&mut self, n: usize) -> Result<u64, String> {
        Ok(self
            .take(n)?
            .iter()
            .fold(0u64, |v, &b| (v << 8) | u64::from(b)))
    }

    fn int(&mut self, n: usize) -> Result<i64, String> {
        let v = self.uint(n)?;
        let shift = 64 - 8 * n as u32;
        Ok(((v << shift) as i64) >> shift)
    }

    fn text(&mut self, n: usize) -> Result<Value, String> {
        Ok(Value::String(
            String::from_utf8_lossy(self.take(n)?).into_owned(),
        ))
    }

    fn bin(&mut self, n: usize) -> Result<Value, String> {
        Ok(Value::Array(
            self.take(n)?.iter().map(|&b| Value::from(b)).collect(),
        ))
    }

    fn array(&mut self, n: usize, depth: usize) -> Result<Value, String> {
        let mut out = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            out.push(self.value(depth + 1)?);
        }
        Ok(Value::Array(out))
    }

    fn map(&mut self, n: usize, depth: usize) -> Result<Value, String> {
        let mut out = Map::new();
        for _ in 0..n {
            let key = match self.value(depth + 1)? {
                Value::String(s) => s,
                other => other.to_string(),
            };
            let value = self.value(depth + 1)?;
            out.insert(key, value);
        }
        Ok(Value::Object(out))
    }

    fn float(v: f64) -> Value {
        Number::from_f64(v).map_or(Value::Null, Value::Number)
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > DEPTH {
            return Err("it nests too deep".into());
        }
        let b = self.take(1)?[0];
        let len = |r: &mut Self, n: usize| r.uint(n).map(|v| v as usize);
        Ok(match b {
            0x00..=0x7f => Value::from(b),
            0x80..=0x8f => self.map(usize::from(b & 0x0f), depth)?,
            0x90..=0x9f => self.array(usize::from(b & 0x0f), depth)?,
            0xa0..=0xbf => self.text(usize::from(b & 0x1f))?,
            0xc0 => Value::Null,
            0xc2 => Value::Bool(false),
            0xc3 => Value::Bool(true),
            0xc4 => {
                let n = len(self, 1)?;
                self.bin(n)?
            }
            0xc5 => {
                let n = len(self, 2)?;
                self.bin(n)?
            }
            0xc6 => {
                let n = len(self, 4)?;
                self.bin(n)?
            }
            0xc7..=0xc9 => {
                let n = len(self, 1 << (b - 0xc7))?;
                self.take(1 + n)?;
                Value::Null
            }
            0xca => Self::float(f64::from(f32::from_bits(self.uint(4)? as u32))),
            0xcb => Self::float(f64::from_bits(self.uint(8)?)),
            0xcc..=0xcf => Value::from(self.uint(1 << (b - 0xcc))?),
            0xd0..=0xd3 => Value::from(self.int(1 << (b - 0xd0))?),
            0xd4..=0xd8 => {
                self.take(1 + (1 << (b - 0xd4)))?;
                Value::Null
            }
            0xd9 => {
                let n = len(self, 1)?;
                self.text(n)?
            }
            0xda => {
                let n = len(self, 2)?;
                self.text(n)?
            }
            0xdb => {
                let n = len(self, 4)?;
                self.text(n)?
            }
            0xdc => {
                let n = len(self, 2)?;
                self.array(n, depth)?
            }
            0xdd => {
                let n = len(self, 4)?;
                self.array(n, depth)?
            }
            0xde => {
                let n = len(self, 2)?;
                self.map(n, depth)?
            }
            0xdf => {
                let n = len(self, 4)?;
                self.map(n, depth)?
            }
            0xe0..=0xff => Value::from(i64::from(b as i8)),
            0xc1 => return Err("it holds a byte MessagePack never uses".into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_maps_arrays_text_and_numbers() {
        // {"name": "Tines", "types": [["Piano / Keys", "Electric Piano"]],
        //  "VST.magic": 1280002097, "n": -2, "ok": true}
        let mut b = vec![0x85];
        b.push(0xa4);
        b.extend(b"name");
        b.push(0xa5);
        b.extend(b"Tines");
        b.push(0xa5);
        b.extend(b"types");
        b.extend([0x91, 0x92, 0xac]);
        b.extend(b"Piano / Keys");
        b.push(0xae);
        b.extend(b"Electric Piano");
        b.push(0xa9);
        b.extend(b"VST.magic");
        b.push(0xce);
        b.extend(1280002097u32.to_be_bytes());
        b.push(0xa1);
        b.extend(b"n");
        b.push(0xfe);
        b.push(0xa2);
        b.extend(b"ok");
        b.push(0xc3);
        let v = read(&b).unwrap();
        assert_eq!(v["name"], "Tines");
        assert_eq!(v["types"][0][1], "Electric Piano");
        assert_eq!(v["VST.magic"], 1280002097u64);
        assert_eq!(v["n"], -2);
        assert_eq!(v["ok"], true);
    }

    #[test]
    fn a_short_or_deep_file_is_an_error_not_a_panic() {
        assert!(read(&[0xa5, b'a']).is_err());
        assert!(read(&[0x91; 64]).is_err());
        assert!(read(&[0xdd, 0xff, 0xff, 0xff, 0xff]).is_err());
    }
}
