//! The minimum needed for Electron archives (asar): read them and append
//! files. Existing data is never moved or changed.
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

const BLOCK: usize = 4 * 1024 * 1024;

pub struct Asar {
    pub header: Value,
    data_start: u64,
    data_len: u64,
}

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m)
}

pub fn open(path: &Path) -> io::Result<Asar> {
    let mut f = File::open(path)?;
    let total = f.metadata()?.len();
    let mut h = [0u8; 16];
    f.read_exact(&mut h)?;
    let n = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as u64;
    let (header_size, json_len) = (n(4), n(12));
    let data_start = 8 + header_size;
    if n(0) != 4 || json_len + 8 > header_size || data_start > total {
        return Err(bad("app.asar has an unknown format"));
    }
    let mut buf = vec![0u8; json_len as usize];
    f.read_exact(&mut buf)?;
    let header = serde_json::from_slice(&buf).map_err(|_| bad("the header of app.asar is not readable"))?;
    Ok(Asar { header, data_start, data_len: total - data_start })
}

impl Asar {
    fn entry(&self, path: &str) -> Option<&Value> {
        path.split('/').try_fold(&self.header, |n, k| n.get("files")?.get(k))
    }

    pub fn has(&self, path: &str) -> bool {
        self.entry(path).is_some()
    }

    pub fn read(&self, archive: &Path, path: &str) -> io::Result<Vec<u8>> {
        let e = self.entry(path).ok_or_else(|| bad(&format!("{path} is missing from app.asar")))?;
        let size = e["size"].as_u64().ok_or_else(|| bad("size is missing"))?;
        let off: u64 = e["offset"].as_str().and_then(|s| s.parse().ok()).ok_or_else(|| bad("offset is missing"))?;
        if off.checked_add(size).map_or(true, |end| end > self.data_len) {
            return Err(bad("entry lies outside the archive"));
        }
        let mut f = File::open(archive)?;
        f.seek(SeekFrom::Start(self.data_start + off))?;
        let mut v = vec![0; size as usize];
        f.read_exact(&mut v)?;
        Ok(v)
    }

    /// Writes a copy to `dst` with `files` replaced or added.
    pub fn write_with(&self, src: &Path, dst: &Path, files: &[(&str, Vec<u8>)]) -> io::Result<()> {
        let mut header = self.header.clone();
        let mut offset = self.data_len;
        for (path, data) in files {
            let (dirs, name) = path.rsplit_once('/').unwrap_or(("", path));
            let mut node = &mut header;
            for d in dirs.split('/').filter(|d| !d.is_empty()) {
                node = node["files"]
                    .as_object_mut()
                    .ok_or_else(|| bad("expected a folder"))?
                    .entry(d)
                    .or_insert_with(|| json!({ "files": Map::new() }));
            }
            let blocks: Vec<String> = data.chunks(BLOCK).map(hex).collect();
            node["files"].as_object_mut().ok_or_else(|| bad("expected a folder"))?.insert(
                name.to_string(),
                json!({ "size": data.len(), "offset": offset.to_string(),
                    "integrity": { "algorithm": "SHA256", "hash": hex(data), "blockSize": BLOCK, "blocks": blocks } }),
            );
            offset += data.len() as u64;
        }
        let js = serde_json::to_vec(&header)?;
        let padded = js.len().div_ceil(4) * 4;
        let mut out = BufWriter::new(File::create(dst)?);
        for v in [4, padded + 8, padded + 4, js.len()] {
            out.write_all(&(v as u32).to_le_bytes())?;
        }
        out.write_all(&js)?;
        out.write_all(&vec![0; padded - js.len()])?;
        let mut f = BufReader::new(File::open(src)?);
        f.seek(SeekFrom::Start(self.data_start))?;
        if io::copy(&mut f.take(self.data_len), &mut out)? != self.data_len {
            return Err(bad("app.asar changed while it was being read"));
        }
        for (_, data) in files {
            out.write_all(data)?;
        }
        out.into_inner().map_err(|e| e.into_error())?.sync_all()
    }
}

fn hex(d: &[u8]) -> String {
    Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(dir: &Path) -> std::path::PathBuf {
        let p = dir.join("a.asar");
        let js = br#"{"files":{"build":{"files":{"main.js":{"size":3,"offset":"0"}}},"z.txt":{"size":2,"offset":"3"}}}"#;
        let pad = js.len().div_ceil(4) * 4;
        let mut v = vec![];
        for n in [4, pad + 8, pad + 4, js.len()] { v.extend((n as u32).to_le_bytes()); }
        v.extend(js); v.resize(16 + pad, 0); v.extend(b"abcZZ");
        std::fs::write(&p, v).unwrap();
        p
    }

    #[test]
    fn replaces_adds_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("asar-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (src, dst) = (sample(&dir), dir.join("b.asar"));
        let a = open(&src).unwrap();
        a.write_with(&src, &dst, &[("build/main.js", b"new!".to_vec()), ("build/mod/m.js", b"mod".to_vec())]).unwrap();
        let b = open(&dst).unwrap();
        assert_eq!(b.read(&dst, "build/main.js").unwrap(), b"new!");
        assert_eq!(b.read(&dst, "build/mod/m.js").unwrap(), b"mod");
        assert_eq!(b.read(&dst, "z.txt").unwrap(), b"ZZ");
        assert!(!a.has("build/mod/m.js"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_archive_is_rejected() {
        let p = std::env::temp_dir().join(format!("broken-{}.asar", std::process::id()));
        std::fs::write(&p, [7u8; 64]).unwrap();
        assert!(open(&p).is_err());
        std::fs::remove_file(&p).unwrap();
    }
}
