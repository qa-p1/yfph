//! As much of Google's message format as TVs need: numbered fields with numbers or bytes in them.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(u64),
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Msg(pub Vec<(u32, Value)>);

fn put(mut n: u64, to: &mut Vec<u8>) {
    while n > 0x7f {
        to.push(n as u8 | 0x80);
        n >>= 7;
    }
    to.push(n as u8);
}

/// Takes a number from the front.
fn take(from: &mut &[u8]) -> Option<u64> {
    let mut n = 0u64;
    for shift in (0..64).step_by(7) {
        let (b, rest) = from.split_first()?;
        *from = rest;
        n |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(n);
        }
    }
    None
}

impl Msg {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn n(mut self, field: u32, v: u64) -> Self {
        self.0.push((field, Value::Number(v)));
        self
    }

    pub fn b(mut self, field: u32, v: impl Into<Vec<u8>>) -> Self {
        self.0.push((field, Value::Bytes(v.into())));
        self
    }

    pub fn m(self, field: u32, v: Self) -> Self {
        self.b(field, v.bytes())
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (field, v) in &self.0 {
            match v {
                Value::Number(n) => {
                    put(u64::from(field << 3), &mut out);
                    put(*n, &mut out);
                }
                Value::Bytes(b) => {
                    put(u64::from(field << 3 | 2), &mut out);
                    put(b.len() as u64, &mut out);
                    out.extend(b);
                }
            }
        }
        out
    }

    pub fn read(mut from: &[u8]) -> Option<Self> {
        let mut out = Self::new();
        while !from.is_empty() {
            let head = take(&mut from)?;
            let field = u32::try_from(head >> 3).ok()?;
            let fixed = |from: &mut &[u8], n: usize| {
                let (a, rest) = from.split_at_checked(n)?;
                *from = rest;
                Some(a.to_vec())
            };
            let v = match head & 7 {
                0 => Value::Number(take(&mut from)?),
                1 => Value::Bytes(fixed(&mut from, 8)?),
                2 => {
                    let n = usize::try_from(take(&mut from)?).ok()?;
                    Value::Bytes(fixed(&mut from, n)?)
                }
                5 => Value::Bytes(fixed(&mut from, 4)?),
                _ => return None,
            };
            out.0.push((field, v));
        }
        Some(out)
    }

    pub fn has(&self, field: u32) -> bool {
        self.0.iter().any(|f| f.0 == field)
    }

    /// A field that is not there is zero.
    pub fn number(&self, field: u32) -> u64 {
        self.0
            .iter()
            .find_map(|(f, v)| match v {
                Value::Number(n) if *f == field => Some(*n),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn data(&self, field: u32) -> Option<&[u8]> {
        self.0.iter().find_map(|(f, v)| match v {
            Value::Bytes(b) if *f == field => Some(b.as_slice()),
            _ => None,
        })
    }

    pub fn msg(&self, field: u32) -> Option<Self> {
        self.data(field).and_then(Self::read)
    }

    pub fn text(&self, field: u32) -> String {
        String::from_utf8_lossy(self.data(field).unwrap_or_default()).into_owned()
    }

    /// With its length in front, as Android TVs want it.
    pub fn framed(&self) -> Vec<u8> {
        let b = self.bytes();
        let mut out = Vec::with_capacity(b.len() + 2);
        put(b.len() as u64, &mut out);
        out.extend(b);
        out
    }
}

/// Takes one framed message from the front of `buf`, when all of it is there.
pub fn unframe(buf: &mut Vec<u8>) -> Option<Msg> {
    let mut rest = buf.as_slice();
    let n = take(&mut rest)? as usize;
    let body = rest.get(..n)?;
    let msg = Msg::read(body).unwrap_or_default();
    let used = buf.len() - rest.len() + n;
    buf.drain(..used);
    Some(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_written_as_google_does() {
        // The well known example: field 1 is 150, field 2 is "testing".
        let m = Msg::new().n(1, 150).b(2, "testing");
        let bytes = m.bytes();
        assert_eq!(bytes[..3], [0x08, 0x96, 0x01]);
        assert_eq!(bytes[3..5], [0x12, 0x07]);
        assert_eq!(Msg::read(&bytes), Some(m.clone()));
        assert_eq!((m.number(1), m.text(2).as_str()), (150, "testing"));
        assert_eq!(Msg::read(&bytes[..6]), None);
        let mut buf = m.framed();
        buf.extend(&m.framed()[..4]);
        assert_eq!(unframe(&mut buf), Some(m));
        assert_eq!(buf.len(), 4);
        assert_eq!(unframe(&mut buf), None);
    }
}
