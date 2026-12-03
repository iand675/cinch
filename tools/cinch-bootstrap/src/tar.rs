//! Safe POSIX/PAX/GNU tar reader for pinned seed archives (pure std).
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::sys;

#[derive(Debug)]
struct Entry {
    name: String,
    typeflag: u8,
    mode: u32,
    data: Vec<u8>,
}

/// Extract a tar archive into `directory`, validating every entry before writing anything.
/// Only regular files and directories with relative paths free of `..` are permitted.
pub fn extract_safe(archive: &[u8], directory: &Path) -> Result<(), String> {
    let entries = parse_tar(archive)?;
    for entry in &entries {
        validate_entry(entry)?;
    }
    fs::create_dir_all(directory).map_err(|e| format!("create dir {}: {e}", directory.display()))?;
    for entry in entries {
        let rel = normalize_tar_path(&entry.name);
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = directory.join(&rel);
        match entry.typeflag {
            b'5' => {
                fs::create_dir_all(&target)
                    .map_err(|e| format!("create dir {}: {e}", target.display()))?;
            }
            b'0' | 0 => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("create parent {}: {e}", parent.display()))?;
                }
                fs::write(&target, &entry.data)
                    .map_err(|e| format!("write {}: {e}", target.display()))?;
                let perms = entry.mode & 0o777;
                if perms != 0 {
                    let _ = sys::set_mode(&target, perms);
                }
            }
            _ => unreachable!("validated above"),
        }
    }
    Ok(())
}

fn validate_entry(entry: &Entry) -> Result<(), String> {
    if entry.name.starts_with('/') {
        return Err(format!("unsafe seed archive entry: {}", entry.name));
    }
    for part in entry.name.split('/') {
        if part == ".." {
            return Err(format!("unsafe seed archive entry: {}", entry.name));
        }
    }
    for comp in Path::new(&entry.name).components() {
        if matches!(comp, Component::RootDir | Component::Prefix(_) | Component::ParentDir) {
            return Err(format!("unsafe seed archive entry: {}", entry.name));
        }
    }
    if !matches!(entry.typeflag, b'0' | 0 | b'5') {
        return Err(format!("unsafe seed archive entry: {}", entry.name));
    }
    Ok(())
}

fn normalize_tar_path(name: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        out.push(part);
    }
    out
}

fn parse_tar(data: &[u8]) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    let mut offset = 0usize;
    let mut pax_next_path: Option<String> = None;
    let mut pax_next_size: Option<u64> = None;
    let mut gnu_next_name: Option<String> = None;

    while offset + 512 <= data.len() {
        let header = &data[offset..offset + 512];
        offset += 512;
        if header.iter().all(|&b| b == 0) {
            break;
        }
        verify_checksum(header)?;
        let raw_name = cstr_utf8(&header[0..100])?;
        let mode = parse_octal(&header[100..108])? as u32;
        let header_size = parse_size(&header[124..136])?;
        let typeflag = header[156];
        let prefix = if &header[257..263] == b"ustar\0" || &header[257..263] == b"ustar " {
            cstr_utf8(&header[345..500])?
        } else {
            String::new()
        };
        let mut full_name = if !prefix.is_empty() {
            format!("{prefix}/{raw_name}")
        } else {
            raw_name
        };

        let size = pax_next_size.take().unwrap_or(header_size) as usize;
        if offset + size > data.len() {
            return Err("truncated tar archive entry".into());
        }
        let body = &data[offset..offset + size];
        let padded = (size + 511) & !511;
        if offset + padded > data.len() {
            return Err("truncated tar archive padding".into());
        }
        offset += padded;

        match typeflag {
            b'x' => {
                for (k, v) in parse_pax(body)? {
                    if k == "path" {
                        pax_next_path = Some(v);
                    } else if k == "size" {
                        if let Ok(n) = v.parse::<u64>() {
                            pax_next_size = Some(n);
                        }
                    }
                }
                continue;
            }
            b'g' => {
                // Global PAX header (e.g., git archive commit comment): ignore metadata.
                continue;
            }
            b'L' => {
                let name = String::from_utf8(
                    body.iter()
                        .copied()
                        .take_while(|&b| b != 0)
                        .collect(),
                )
                .map_err(|_| "invalid UTF-8 in GNU longname".to_string())?;
                gnu_next_name = Some(name);
                continue;
            }
            _ => {}
        }

        if let Some(p) = pax_next_path.take() {
            full_name = p;
        } else if let Some(p) = gnu_next_name.take() {
            full_name = p;
        }

        // Legacy V7 tar marks directories by trailing slash with typeflag 0.
        let effective_type = if (typeflag == 0 || typeflag == b'0') && full_name.ends_with('/') {
            b'5'
        } else {
            typeflag
        };

        entries.push(Entry {
            name: full_name,
            typeflag: effective_type,
            mode,
            data: body.to_vec(),
        });
    }
    Ok(entries)
}

fn verify_checksum(header: &[u8]) -> Result<(), String> {
    let expected = parse_octal(&header[148..156])? as u32;
    let mut unsigned_sum: u32 = 0;
    let mut signed_sum: i32 = 0;
    for (i, &b) in header.iter().enumerate() {
        let v = if (148..156).contains(&i) { b' ' } else { b };
        unsigned_sum += v as u32;
        signed_sum += (v as i8) as i32;
    }
    if unsigned_sum == expected || signed_sum as u32 == expected {
        Ok(())
    } else {
        Err(format!("invalid tar header checksum (expected {expected}, got {unsigned_sum})"))
    }
}

fn cstr_utf8(bytes: &[u8]) -> Result<String, String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8(bytes[..end].to_vec()).map_err(|_| "invalid UTF-8 in tar header".into())
}

fn parse_octal(bytes: &[u8]) -> Result<u64, String> {
    let s = std::str::from_utf8(bytes)
        .map_err(|_| "non-UTF8 tar octal field".to_string())?
        .trim_matches(|c: char| c == '\0' || c == ' ');
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8).map_err(|_| format!("invalid tar octal field: {s:?}"))
}

fn parse_size(bytes: &[u8]) -> Result<u64, String> {
    if bytes[0] & 0x80 != 0 {
        let mut val: u64 = (bytes[0] & 0x7f) as u64;
        for &b in &bytes[1..] {
            val = (val << 8) | (b as u64);
        }
        Ok(val)
    } else {
        parse_octal(bytes)
    }
}

fn parse_pax(mut body: &[u8]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    while !body.is_empty() {
        let sp = body
            .iter()
            .position(|&b| b == b' ')
            .ok_or_else(|| "malformed PAX record".to_string())?;
        let len_str = std::str::from_utf8(&body[..sp]).map_err(|_| "malformed PAX length")?;
        let rec_len: usize = len_str.parse().map_err(|_| "invalid PAX record length")?;
        if rec_len == 0 || rec_len > body.len() {
            return Err("PAX record length out of range".into());
        }
        let rec = &body[sp + 1..rec_len];
        body = &body[rec_len..];
        let rec = rec.strip_suffix(b"\n").unwrap_or(rec);
        if let Some(eq) = rec.iter().position(|&b| b == b'=') {
            let k = String::from_utf8_lossy(&rec[..eq]).into_owned();
            let v = String::from_utf8_lossy(&rec[eq + 1..]).into_owned();
            out.push((k, v));
        }
    }
    Ok(out)
}

/// Helper to build a simple ustar archive in memory (for tests).
pub fn build_test_tar(entries: &[(&str, u8, &str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(name, typeflag, linkname, data) in entries {
        let mut header = [0u8; 512];
        let nb = name.as_bytes();
        header[..nb.len().min(100)].copy_from_slice(&nb[..nb.len().min(100)]);
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_oct = format!("{:011o}\0", data.len());
        header[124..136].copy_from_slice(size_oct.as_bytes());
        header[136..148].copy_from_slice(b"00000000001\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = typeflag;
        let lb = linkname.as_bytes();
        header[157..157 + lb.len().min(100)].copy_from_slice(&lb[..lb.len().min(100)]);
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|&b| b as u32).sum();
        let sum_oct = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(sum_oct.as_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        let rem = data.len() % 512;
        if rem != 0 {
            out.resize(out.len() + (512 - rem), 0);
        }
    }
    out.resize(out.len() + 1024, 0);
    out
}
