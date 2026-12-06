//! Reads a binary FBX file (version 7.x) into its tree of nodes: a name, some properties, and
//! the nodes below. Arrays are inflated as they're read.

use std::fs;
use std::path::Path;

#[derive(Debug)]
pub enum Prop {
    Int(i64),
    Float(f64),
    Str(String),
    Raw,
    Ints(Vec<i64>),
    Floats(Vec<f64>),
}

#[derive(Debug)]
pub struct Node {
    pub name: String,
    pub props: Vec<Prop>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn int(&self, at: usize) -> Option<i64> {
        match self.props.get(at)? {
            Prop::Int(v) => Some(*v),
            Prop::Float(v) => Some(*v as i64),
            _ => None,
        }
    }

    pub fn float(&self, at: usize) -> Option<f64> {
        match self.props.get(at)? {
            Prop::Int(v) => Some(*v as f64),
            Prop::Float(v) => Some(*v),
            _ => None,
        }
    }

    pub fn str(&self, at: usize) -> Option<&str> {
        match self.props.get(at)? {
            Prop::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn ints(&self) -> &[i64] {
        match self.props.first() {
            Some(Prop::Ints(v)) => v,
            _ => &[],
        }
    }

    pub fn floats(&self) -> &[f64] {
        match self.props.first() {
            Some(Prop::Floats(v)) => v,
            _ => &[],
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    wide: bool,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.data.len()).ok_or("the file ends early")?;
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    /// A field that is 32 bits before version 7.5 and 64 after.
    fn offset(&mut self) -> Result<u64, String> {
        if self.wide { self.u64() } else { Ok(self.u32()? as u64) }
    }

    fn array(&mut self, width: usize) -> Result<Vec<u8>, String> {
        let (count, encoding, length) = (self.u32()? as usize, self.u32()?, self.u32()? as usize);
        let raw = self.take(length)?;
        let bytes = if encoding == 0 {
            raw.to_vec()
        } else {
            miniz_oxide::inflate::decompress_to_vec_zlib(raw).map_err(|e| format!("an array doesn't inflate: {e:?}"))?
        };
        if bytes.len() != count * width {
            return Err(format!("an array of {count} has {} bytes", bytes.len()));
        }
        Ok(bytes)
    }

    fn prop(&mut self) -> Result<Prop, String> {
        let kind = self.u8()?;
        Ok(match kind {
            b'Y' => Prop::Int(i16::from_le_bytes(self.take(2)?.try_into().unwrap()) as i64),
            b'C' => Prop::Int(self.u8()? as i64),
            b'I' => Prop::Int(self.u32()? as i32 as i64),
            b'L' => Prop::Int(self.u64()? as i64),
            b'F' => Prop::Float(f32::from_le_bytes(self.take(4)?.try_into().unwrap()) as f64),
            b'D' => Prop::Float(f64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            b'S' | b'R' => {
                let n = self.u32()? as usize;
                let bytes = self.take(n)?.to_vec();
                if kind == b'S' { Prop::Str(String::from_utf8_lossy(&bytes).into_owned()) } else { Prop::Raw }
            }
            b'f' => Prop::Floats(self.array(4)?.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()) as f64).collect()),
            b'd' => Prop::Floats(self.array(8)?.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect()),
            b'i' => Prop::Ints(self.array(4)?.chunks_exact(4).map(|b| i32::from_le_bytes(b.try_into().unwrap()) as i64).collect()),
            b'l' => Prop::Ints(self.array(8)?.chunks_exact(8).map(|b| i64::from_le_bytes(b.try_into().unwrap())).collect()),
            b'b' => Prop::Ints(self.array(1)?.iter().map(|&b| b as i64).collect()),
            other => return Err(format!("a property of type {:?}", other as char)),
        })
    }

    /// The node at the cursor, or `None` at the null record that ends a list of them.
    fn node(&mut self) -> Result<Option<Node>, String> {
        let end = self.offset()? as usize;
        let count = self.offset()?;
        let _list_length = self.offset()?;
        let name_length = self.u8()? as usize;
        if end == 0 {
            return Ok(None);
        }
        let name = String::from_utf8_lossy(self.take(name_length)?).into_owned();
        let props = (0..count).map(|_| self.prop()).collect::<Result<Vec<_>, _>>()?;
        let mut children = vec![];
        while self.at < end {
            match self.node()? {
                Some(child) => children.push(child),
                None => break,
            }
        }
        self.at = end;
        Ok(Some(Node { name, props, children }))
    }
}

/// The file's top-level nodes, and its version.
pub fn read(path: &Path) -> Result<(u32, Vec<Node>), String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !data.starts_with(b"Kaydara FBX Binary  \0") {
        return Err(format!("{} isn't a binary FBX", path.display()));
    }
    let mut r = Reader { data: &data, at: 23, wide: false };
    let version = r.u32()?;
    r.wide = version >= 7500;
    let mut top = vec![];
    while r.at + 13 <= data.len() {
        match r.node()? {
            Some(node) => top.push(node),
            None => break,
        }
    }
    Ok((version, top))
}
