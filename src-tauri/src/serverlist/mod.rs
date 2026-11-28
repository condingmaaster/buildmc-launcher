//! Serverliste einer Instanz (`servers.dat`): ansehen, hinzufuegen, aendern, entfernen.
//!
//! `servers.dat` ist unkomprimiertes NBT. Beim Schreiben bleiben alle
//! unbekannten Felder (Icon, Hinweise, Ressourcenpaket-Einstellung) erhalten;
//! die Vorfassung wird als `servers.dat_old` gesichert wie im Spiel selbst.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstServer {
    pub name: String,
    pub ip: String,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    Str(String),
    List(u8, Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
    depth: u32,
}

fn bad() -> Error {
    Error::other("Die Serverliste (servers.dat) ist beschaedigt")
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.p.checked_add(n).ok_or_else(bad)?;
        let s = self.b.get(self.p..end).ok_or_else(bad)?;
        self.p = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> { Ok(self.take(1)?[0]) }
    fn i16(&mut self) -> Result<i16> { Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap())) }
    fn i32(&mut self) -> Result<i32> { Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap())) }
    fn i64(&mut self) -> Result<i64> { Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap())) }
    fn len(&mut self) -> Result<usize> {
        let n = self.i32()?;
        if n < 0 { return Err(bad()); }
        Ok(n as usize)
    }
    fn string(&mut self) -> Result<String> {
        let n = self.i16()? as u16 as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn payload(&mut self, tag: u8) -> Result<Nbt> {
        Ok(match tag {
            1 => Nbt::Byte(self.u8()? as i8),
            2 => Nbt::Short(self.i16()?),
            3 => Nbt::Int(self.i32()?),
            4 => Nbt::Long(self.i64()?),
            5 => Nbt::Float(f32::from_be_bytes(self.take(4)?.try_into().unwrap())),
            6 => Nbt::Double(f64::from_be_bytes(self.take(8)?.try_into().unwrap())),
            7 => { let n = self.len()?; Nbt::ByteArray(self.take(n)?.to_vec()) }
            8 => Nbt::Str(self.string()?),
            9 => {
                let t = self.u8()?;
                let n = self.len()?;
                if t == 0 && n > 0 { return Err(bad()); }
                self.depth += 1;
                if self.depth > 64 { return Err(bad()); }
                let mut v = Vec::new();
                for _ in 0..n { v.push(self.payload(t)?); }
                self.depth -= 1;
                Nbt::List(t, v)
            }
            10 => {
                self.depth += 1;
                if self.depth > 64 { return Err(bad()); }
                let mut v = Vec::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 { break; }
                    let name = self.string()?;
                    v.push((name, self.payload(t)?));
                }
                self.depth -= 1;
                Nbt::Compound(v)
            }
            11 => { let n = self.len()?; let mut v = Vec::new(); for _ in 0..n { v.push(self.i32()?); } Nbt::IntArray(v) }
            12 => { let n = self.len()?; let mut v = Vec::new(); for _ in 0..n { v.push(self.i64()?); } Nbt::LongArray(v) }
            _ => return Err(bad()),
        })
    }
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let n = b.len().min(u16::MAX as usize);
    out.extend_from_slice(&(n as u16).to_be_bytes());
    out.extend_from_slice(&b[..n]);
}

fn tag_of(n: &Nbt) -> u8 {
    match n {
        Nbt::Byte(_) => 1, Nbt::Short(_) => 2, Nbt::Int(_) => 3, Nbt::Long(_) => 4,
        Nbt::Float(_) => 5, Nbt::Double(_) => 6, Nbt::ByteArray(_) => 7, Nbt::Str(_) => 8,
        Nbt::List(..) => 9, Nbt::Compound(_) => 10, Nbt::IntArray(_) => 11, Nbt::LongArray(_) => 12,
    }
}

fn write_payload(out: &mut Vec<u8>, n: &Nbt) {
    match n {
        Nbt::Byte(v) => out.push(*v as u8),
        Nbt::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::ByteArray(v) => { out.extend_from_slice(&(v.len() as i32).to_be_bytes()); out.extend_from_slice(v); }
        Nbt::Str(s) => put_str(out, s),
        Nbt::List(t, v) => {
            out.push(if v.is_empty() { 0 } else { *t });
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for e in v { write_payload(out, e); }
        }
        Nbt::Compound(v) => {
            for (k, e) in v {
                out.push(tag_of(e));
                put_str(out, k);
                write_payload(out, e);
            }
            out.push(0);
        }
        Nbt::IntArray(v) => { out.extend_from_slice(&(v.len() as i32).to_be_bytes()); for x in v { out.extend_from_slice(&x.to_be_bytes()); } }
        Nbt::LongArray(v) => { out.extend_from_slice(&(v.len() as i32).to_be_bytes()); for x in v { out.extend_from_slice(&x.to_be_bytes()); } }
    }
}

/// Wurzel-Compound samt Namen.
fn decode(bytes: &[u8]) -> Result<(String, Vec<(String, Nbt)>)> {
    let mut r = Reader { b: bytes, p: 0, depth: 0 };
    if r.u8()? != 10 { return Err(bad()); }
    let name = r.string()?;
    match r.payload(10)? {
        Nbt::Compound(v) => Ok((name, v)),
        _ => Err(bad()),
    }
}

fn encode(name: &str, root: Vec<(String, Nbt)>) -> Vec<u8> {
    let mut out = vec![10];
    put_str(&mut out, name);
    write_payload(&mut out, &Nbt::Compound(root));
    out
}

fn file_path(instance_id: &str) -> Result<PathBuf> {
    Ok(paths::instance_game_dir(instance_id)?.join("servers.dat"))
}

fn load(instance_id: &str) -> Result<(String, Vec<(String, Nbt)>)> {
    let p = file_path(instance_id)?;
    match std::fs::read(&p) {
        Ok(b) if b.is_empty() => Ok((String::new(), Vec::new())),
        Ok(b) => decode(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((String::new(), Vec::new())),
        Err(e) => Err(e.into()),
    }
}

fn entries(root: &mut Vec<(String, Nbt)>) -> &mut Vec<Nbt> {
    if !root.iter().any(|(k, v)| k == "servers" && matches!(v, Nbt::List(..))) {
        root.retain(|(k, _)| k != "servers");
        root.push(("servers".into(), Nbt::List(10, Vec::new())));
    }
    for (k, v) in root.iter_mut() {
        if k == "servers" {
            if let Nbt::List(t, items) = v {
                *t = 10;
                return items;
            }
        }
    }
    unreachable!()
}

fn field<'a>(c: &'a [(String, Nbt)], key: &str) -> Option<&'a Nbt> {
    c.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn to_server(n: &Nbt) -> InstServer {
    let Nbt::Compound(c) = n else {
        return InstServer { name: String::new(), ip: String::new(), hidden: false };
    };
    let s = |k: &str| match field(c, k) { Some(Nbt::Str(s)) => s.clone(), _ => String::new() };
    InstServer {
        name: s("name"),
        ip: s("ip"),
        hidden: matches!(field(c, "hidden"), Some(Nbt::Byte(b)) if *b != 0),
    }
}

fn set_field(c: &mut Vec<(String, Nbt)>, key: &str, v: Nbt) {
    if let Some(slot) = c.iter_mut().find(|(k, _)| k == key) {
        slot.1 = v;
    } else {
        c.push((key.into(), v));
    }
}

fn save(instance_id: &str, name: &str, root: Vec<(String, Nbt)>) -> Result<()> {
    let p = file_path(instance_id)?;
    if let Some(d) = p.parent() { paths::ensure_dir(d)?; }
    let tmp = p.with_extension("dat.part");
    std::fs::write(&tmp, encode(name, root))?;
    if p.is_file() {
        let _ = std::fs::copy(&p, p.with_extension("dat_old"));
    }
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

fn clean(name: &str, ip: &str) -> Result<(String, String)> {
    let (name, ip) = (name.trim(), ip.trim());
    if ip.is_empty() { return Err(Error::other("Bitte eine Serveradresse angeben")); }
    if ip.len() > 255 || name.len() > 100 || ip.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(Error::other("Die Serveradresse ist ungueltig"));
    }
    Ok((if name.is_empty() { ip.to_string() } else { name.to_string() }, ip.to_string()))
}

pub fn list(instance_id: &str) -> Result<Vec<InstServer>> {
    let (_, mut root) = load(instance_id)?;
    Ok(entries(&mut root).iter().map(to_server).collect())
}

pub fn add(instance_id: &str, name: &str, ip: &str) -> Result<()> {
    let (name, ip) = clean(name, ip)?;
    let (rn, mut root) = load(instance_id)?;
    let list = entries(&mut root);
    if list.iter().any(|e| to_server(e).ip.eq_ignore_ascii_case(&ip)) {
        return Err(Error::other("Diese Adresse steht schon in der Liste"));
    }
    list.push(Nbt::Compound(vec![
        ("ip".into(), Nbt::Str(ip)),
        ("name".into(), Nbt::Str(name)),
    ]));
    save(instance_id, &rn, root)
}

pub fn update(instance_id: &str, index: usize, name: &str, ip: &str) -> Result<()> {
    let (name, ip) = clean(name, ip)?;
    let (rn, mut root) = load(instance_id)?;
    let list = entries(&mut root);
    if index >= list.len() { return Err(Error::not_found("Diesen Eintrag gibt es nicht")); }
    if list.iter().enumerate().any(|(i, e)| i != index && to_server(e).ip.eq_ignore_ascii_case(&ip)) {
        return Err(Error::other("Diese Adresse steht schon in der Liste"));
    }
    if let Nbt::Compound(c) = &mut list[index] {
        set_field(c, "name", Nbt::Str(name));
        set_field(c, "ip", Nbt::Str(ip));
    }
    save(instance_id, &rn, root)
}

pub fn remove(instance_id: &str, index: usize) -> Result<()> {
    let (rn, mut root) = load(instance_id)?;
    let list = entries(&mut root);
    if index >= list.len() { return Err(Error::not_found("Diesen Eintrag gibt es nicht")); }
    list.remove(index);
    save(instance_id, &rn, root)
}

/// Verschiebt einen Eintrag um eine Stelle (`up` = nach oben).
pub fn shift(instance_id: &str, index: usize, up: bool) -> Result<()> {
    let (rn, mut root) = load(instance_id)?;
    let list = entries(&mut root);
    let to = if up { index.checked_sub(1) } else { Some(index + 1) };
    match to {
        Some(t) if index < list.len() && t < list.len() => list.swap(index, t),
        _ => return Ok(()),
    }
    save(instance_id, &rn, root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let srv = |n: &str, ip: &str| Nbt::Compound(vec![
            ("hidden".into(), Nbt::Byte(1)),
            ("icon".into(), Nbt::Str("abc==".into())),
            ("ip".into(), Nbt::Str(ip.into())),
            ("name".into(), Nbt::Str(n.into())),
        ]);
        encode("", vec![("servers".into(), Nbt::List(10, vec![srv("A", "a.example"), srv("B", "b.example")]))])
    }

    #[test]
    fn roundtrip_keeps_unknown_fields() {
        let b = sample();
        let (n, root) = decode(&b).unwrap();
        assert_eq!(encode(&n, root), b);
    }

    #[test]
    fn reads_servers() {
        let (_, mut root) = decode(&sample()).unwrap();
        let v: Vec<_> = entries(&mut root).iter().map(to_server).collect();
        assert_eq!(v.len(), 2);
        assert_eq!(v[1], InstServer { name: "B".into(), ip: "b.example".into(), hidden: true });
    }

    #[test]
    fn rejects_garbage_and_truncation() {
        assert!(decode(&[1, 2, 3]).is_err());
        let b = sample();
        assert!(decode(&b[..b.len() - 5]).is_err());
        // Listenlaenge riesig
        assert!(decode(&[10, 0, 0, 9, 0, 1, b'x', 10, 0x7f, 0xff, 0xff, 0xff]).is_err());
    }

    #[test]
    fn empty_file_gets_servers_list() {
        let mut root = Vec::new();
        entries(&mut root).push(Nbt::Compound(vec![("ip".into(), Nbt::Str("x".into()))]));
        let (_, mut back) = decode(&encode("", root)).unwrap();
        assert_eq!(entries(&mut back).len(), 1);
    }

    #[test]
    fn validates_input() {
        assert!(clean("n", " ").is_err());
        assert!(clean("n", "a b").is_err());
        assert_eq!(clean("", "mc.example").unwrap(), ("mc.example".into(), "mc.example".into()));
    }
}
