//! twofold-pkg: read SDLPPX packages and build SDLRPX return packages.
//!
//! Building a return package copies the original bytes of every unchanged zip
//! entry (local header, compressed data, data descriptor) and of every central
//! directory record, patching only offsets; only changed entries get new bytes. Any existing file is backed up before it
//! is overwritten (architecture 7.7).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::ZipArchive;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

pub struct Package {
    archive: ZipArchive<File>,
}

impl Package {
    pub fn open(path: &Path) -> Result<Self, Error> {
        Ok(Package {
            archive: ZipArchive::new(File::open(path)?)?,
        })
    }

    /// Entry names in archive order.
    pub fn names(&self) -> Vec<String> {
        self.archive
            .file_names()
            .flatten()
            .map(String::from)
            .collect()
    }

    /// Names of the translatable files (`.sdlxliff`).
    pub fn sdlxliff_names(&self) -> Vec<String> {
        self.names()
            .into_iter()
            .filter(|n| n.to_ascii_lowercase().ends_with(".sdlxliff"))
            .collect()
    }

    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        self.archive.by_name(name)?.read_to_end(&mut out)?;
        Ok(out)
    }

    /// Unpack into `dir`. Entry names that would escape `dir` are refused by the zip crate.
    pub fn extract(&mut self, dir: &Path) -> Result<(), Error> {
        self.archive.extract(dir)?;
        Ok(())
    }
}

/// Copy `path` to `<path>.<unix seconds>.bak` (never overwriting an older backup). Never deleted automatically.
pub fn backup(path: &Path) -> Result<PathBuf, Error> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut n = 0;
    loop {
        let suffix = if n == 0 {
            format!("{secs}.bak")
        } else {
            format!("{secs}-{n}.bak")
        };
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(suffix);
        let dest = PathBuf::from(name);
        // create_new: fails instead of overwriting if the name is taken.
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
        {
            Ok(mut f) => {
                io::copy(&mut File::open(path)?, &mut f)?;
                f.sync_all()?;
                return Ok(dest);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(
        b.get(at..at + 2).ok_or("truncated zip")?.try_into()?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(
        b.get(at..at + 4).ok_or("truncated zip")?.try_into()?,
    ))
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

const LOCAL_SIG: u32 = 0x0403_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const DESCRIPTOR_SIG: u32 = 0x0807_4b50;
/// General-purpose flag bit 3: sizes and CRC follow the data in a data descriptor.
const FLAG_DESCRIPTOR: u16 = 1 << 3;

/// Copy of the zip `src` with the content of the entries in `changed` replaced.
///
/// Unchanged entries keep their exact bytes (local header, compressed data, data
/// descriptor), central directory records are copied with only the local-header
/// offset patched, and the end record keeps its comment. Changed entries reuse
/// their original headers with method, CRC and sizes patched.
// ponytail: no zip64 (packages over 4 GB or 65535 entries are refused); add when a real package needs it.
pub fn rebuild(src: &[u8], changed: &HashMap<String, Vec<u8>>) -> Result<Vec<u8>, Error> {
    let eocd = (0..=src.len().saturating_sub(22))
        .rev()
        .find(|&i| u32_at(src, i).is_ok_and(|s| s == EOCD_SIG))
        .ok_or("not a zip file")?;
    let count = u16_at(src, eocd + 10)? as usize;
    let cd_size = u32_at(src, eocd + 12)? as usize;
    let cd_start = u32_at(src, eocd + 16)? as usize;
    if count == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_start == 0xFFFF_FFFF {
        return Err("zip64 packages are not supported yet".into());
    }

    let mut out = Vec::with_capacity(src.len());
    let mut central = Vec::with_capacity(cd_size);
    let mut seen = 0;
    let mut pos = cd_start;
    for _ in 0..count {
        if u32_at(src, pos)? != CENTRAL_SIG {
            return Err("bad central directory".into());
        }
        let name_len = u16_at(src, pos + 28)? as usize;
        let rec_len =
            46 + name_len + u16_at(src, pos + 30)? as usize + u16_at(src, pos + 32)? as usize;
        let mut rec = src.get(pos..pos + rec_len).ok_or("truncated zip")?.to_vec();
        pos += rec_len;
        let name = String::from_utf8_lossy(&rec[46..46 + name_len]).into_owned();
        let flags = u16_at(&rec, 8)?;
        let csize = u32_at(&rec, 20)? as usize;
        let local = u32_at(&rec, 42)? as usize;
        if u32_at(src, local)? != LOCAL_SIG {
            return Err(format!("bad local header for {name}").into());
        }
        let data =
            local + 30 + u16_at(src, local + 26)? as usize + u16_at(src, local + 28)? as usize;
        let mut end = data + csize;
        if flags & FLAG_DESCRIPTOR != 0 {
            end += if u32_at(src, end)? == DESCRIPTOR_SIG {
                16
            } else {
                12
            };
        }
        let new_offset = u32::try_from(out.len()).map_err(|_| "package too large for zip32")?;
        put_u32(&mut rec, 42, new_offset);

        match changed.get(&name) {
            None => out.extend_from_slice(src.get(local..end).ok_or("truncated zip")?),
            Some(content) => {
                seen += 1;
                let mut enc =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                enc.write_all(content)?;
                let packed = enc.finish()?;
                let crc = crc32fast::hash(content);
                let csize = u32::try_from(packed.len())?;
                let usize_ = u32::try_from(content.len())?;
                let mut header = src.get(local..data).ok_or("truncated zip")?.to_vec();
                // Same field layout from offset 6 (local) and 8 (central): flags, method, time, date, crc, sizes.
                for (buf, base) in [(&mut header, 6), (&mut rec, 8)] {
                    let flags = u16_at(buf, base)? & !FLAG_DESCRIPTOR;
                    put_u16(buf, base, flags);
                    put_u16(buf, base + 2, 8); // deflate
                    put_u32(buf, base + 8, crc);
                    put_u32(buf, base + 12, csize);
                    put_u32(buf, base + 16, usize_);
                }
                let v = u16_at(&rec, 6)?.max(20); // version needed for deflate
                put_u16(&mut rec, 6, v);
                let v = u16_at(&header, 4)?.max(20);
                put_u16(&mut header, 4, v);
                out.extend_from_slice(&header);
                out.extend_from_slice(&packed);
            }
        }
        central.extend_from_slice(&rec);
    }
    if seen != changed.len() {
        return Err("a changed file is not in the package".into());
    }
    let new_cd_start = u32::try_from(out.len()).map_err(|_| "package too large for zip32")?;
    out.extend_from_slice(&central);
    let mut end_rec = src[eocd..].to_vec();
    put_u32(&mut end_rec, 12, u32::try_from(central.len())?);
    put_u32(&mut end_rec, 16, new_cd_start);
    out.extend_from_slice(&end_rec);
    Ok(out)
}

/// Build the return package at `dest` from `src` with `changed` entries replaced.
/// Never writes to `src`; backs up an existing `dest` first; writes via a temp file
/// so a failed build never leaves a half-written package.
pub fn build_return(
    src: &Path,
    dest: &Path,
    changed: &HashMap<String, Vec<u8>>,
) -> Result<Option<PathBuf>, Error> {
    if dest.exists() && fs::canonicalize(src)? == fs::canonicalize(dest)? {
        return Err("destination is the source package".into());
    }
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let result = (|| -> Result<(), Error> {
        let out = rebuild(&fs::read(src)?, changed)?;
        let mut f = File::create(&tmp)?;
        f.write_all(&out)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let backup = if dest.exists() {
        Some(backup(dest)?)
    } else {
        None
    };
    fs::rename(&tmp, dest)?;
    Ok(backup)
}
