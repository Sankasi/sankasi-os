//! CG6 step 2: JSON text is parsed by the helper ([`crate::Op::Json`]); the compositor gets the value back in this
//! binary form and rebuilds a `serde_json::Value` from it with [`decode`], which is all bounds checks: every length is
//! checked against the bytes left before anything is allocated, nesting is capped at [`MAX_DEPTH`], and a reply that
//! does not end exactly where its value ends is refused. No text parser runs on the compositor's side.
//!
//! One tag byte per value, little-endian lengths:
//! `0` null, `1` false, `2` true, `3` i64 (8), `4` u64 (8), `5` f64 (8), `6` string (u32 length, UTF-8 bytes),
//! `7` array (u32 count, values), `8` object (u32 count, then count x (u32 key length, key, value)).
use serde_json::{Map, Number, Value};

/// Deeper than any file the compositor reads; serde_json's own limit in the helper is 128 as well.
pub const MAX_DEPTH: usize = 128;

const NULL: u8 = 0;
const FALSE: u8 = 1;
const TRUE: u8 = 2;
const I64: u8 = 3;
const U64: u8 = 4;
const F64: u8 = 5;
const STR: u8 = 6;
const ARR: u8 = 7;
const OBJ: u8 = 8;

/// The value in the binary form (the helper's side).
pub fn encode(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Null => out.push(NULL),
        Value::Bool(false) => out.push(FALSE),
        Value::Bool(true) => out.push(TRUE),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push(I64);
                out.extend_from_slice(&i.to_le_bytes());
            } else if let Some(u) = n.as_u64() {
                out.push(U64);
                out.extend_from_slice(&u.to_le_bytes());
            } else {
                out.push(F64);
                out.extend_from_slice(&n.as_f64().unwrap_or(0.0).to_le_bytes());
            }
        }
        Value::String(s) => {
            out.push(STR);
            put_str(s, out);
        }
        Value::Array(a) => {
            out.push(ARR);
            out.extend_from_slice(&(a.len() as u32).to_le_bytes());
            for x in a {
                encode(x, out);
            }
        }
        Value::Object(m) => {
            out.push(OBJ);
            out.extend_from_slice(&(m.len() as u32).to_le_bytes());
            for (k, x) in m {
                put_str(k, out);
                encode(x, out);
            }
        }
    }
}

fn put_str(s: &str, out: &mut Vec<u8>) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        if self.b.len() - self.at < n {
            return Err("truncated".into());
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn word(&mut self) -> Result<[u8; 8], String> {
        Ok(self.take(8)?.try_into().unwrap())
    }

    fn len(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }

    fn string(&mut self) -> Result<String, String> {
        let n = self.len()?;
        let bytes = self.take(n)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "a string that is not UTF-8".to_string())
    }

    /// Every value takes at least one byte: a count larger than the bytes left is a lie, refused before allocating.
    fn count(&mut self) -> Result<usize, String> {
        let n = self.len()?;
        if n > self.b.len() - self.at {
            return Err("a count larger than the reply".into());
        }
        Ok(n)
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("nested too deeply".into());
        }
        Ok(match self.u8()? {
            NULL => Value::Null,
            FALSE => Value::Bool(false),
            TRUE => Value::Bool(true),
            I64 => Value::from(i64::from_le_bytes(self.word()?)),
            U64 => Value::from(u64::from_le_bytes(self.word()?)),
            F64 => {
                let f = f64::from_le_bytes(self.word()?);
                Value::Number(Number::from_f64(f).ok_or("a number that is not finite")?)
            }
            STR => Value::String(self.string()?),
            ARR => {
                let n = self.count()?;
                let mut a = Vec::with_capacity(n);
                for _ in 0..n {
                    a.push(self.value(depth + 1)?);
                }
                Value::Array(a)
            }
            OBJ => {
                let n = self.count()?;
                let mut m = Map::new();
                for _ in 0..n {
                    let k = self.string()?;
                    let v = self.value(depth + 1)?;
                    m.insert(k, v);
                }
                Value::Object(m)
            }
            t => return Err(format!("unknown tag {t}")),
        })
    }
}

/// The value back from the binary form (the compositor's side).
pub fn decode(b: &[u8]) -> Result<Value, String> {
    let mut r = Reader { b, at: 0 };
    let v = r.value(0)?;
    if r.at != b.len() {
        return Err("bytes after the value".into());
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn round(v: &Value) -> Value {
        let mut b = Vec::new();
        encode(v, &mut b);
        decode(&b).unwrap()
    }

    #[test]
    fn every_kind_of_value_comes_back_the_same() {
        let v = json!({
            "schema": 1, "neg": -7, "big": u64::MAX, "f": 1.5, "t": true, "n": null,
            "s": "प्रणाम \"quoted\" \u{1F600}", "a": [1, [2, [3]], {"k": "v"}], "empty": {}, "e": []
        });
        assert_eq!(round(&v), v);
        // key order kept as the helper read it
        let keys: Vec<_> = round(&v).as_object().unwrap().keys().cloned().collect();
        let orig: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, orig);
    }

    #[test]
    fn a_hostile_reply_is_refused_without_allocating_or_recursing_without_end() {
        // a count of four billion with nothing behind it
        let mut b = vec![ARR];
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&b).is_err());
        // a string longer than the reply
        let mut s = vec![STR];
        s.extend_from_slice(&1000u32.to_le_bytes());
        s.extend_from_slice(b"short");
        assert!(decode(&s).is_err());
        // deeper than the cap
        let mut deep = Vec::new();
        for _ in 0..(MAX_DEPTH + 2) {
            deep.push(ARR);
            deep.extend_from_slice(&1u32.to_le_bytes());
        }
        deep.push(NULL);
        assert_eq!(decode(&deep).unwrap_err(), "nested too deeply");
        // trailing bytes, unknown tags, invalid UTF-8, NaN
        assert!(decode(&[NULL, NULL]).is_err());
        assert!(decode(&[42]).is_err());
        let mut bad = vec![STR];
        bad.extend_from_slice(&2u32.to_le_bytes());
        bad.extend_from_slice(&[0xff, 0xfe]);
        assert!(decode(&bad).is_err());
        let mut nan = vec![F64];
        nan.extend_from_slice(&f64::NAN.to_le_bytes());
        assert!(decode(&nan).is_err());
        assert!(decode(&[]).is_err());
    }
}
