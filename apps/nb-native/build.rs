//! Gives MathNotebook.exe its version information: the block of details Windows shows under
//! Properties > Details (product name, version).
//!
//! Why it is needed: a screen reader looks the program's version up in that block. NVDA does so
//! for every piece of text it reads in the notebook's document (its Word support checks the
//! version before using one Word feature). With no block, each lookup failed and NVDA wrote an
//! error to its log, which made reading slower: measured with accessible-doc's demo, a line came
//! about a third faster once the program had a version.
//!
//! How: the block is a small "resource" inside the program file. This script writes it as a
//! `.res` file (about 600 bytes) and hands it to the linker, the tool that puts the program file
//! together. The version is the package's own (Cargo.toml), so the two cannot drift apart. No
//! other tool or library is used. It adds no measurable time to a build.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !(windows && msvc) {
        return; // (the linkers of other toolchains do not take a .res file)
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let res = version_resource("Math Notebook", "MathNotebook.exe", &version);
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("version.res");
    std::fs::write(&out, res).expect("write version.res");
    // (only the program itself: tests and examples stay as they are)
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect()
}

fn pad(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

/// One node of the version block: a length, the length of its value, whether the value is text,
/// its name, its value, and its children. Every part starts on a multiple of 4 bytes.
fn node(key: &str, value: &[u8], value_len: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8, 0];
    b.extend(value_len.to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(utf16(key));
    pad(&mut b);
    b.extend(value);
    for child in children {
        pad(&mut b);
        b.extend(child);
    }
    let len = (b.len() as u16).to_le_bytes();
    b[0] = len[0];
    b[1] = len[1];
    b
}

/// A text value: its length is counted in characters, with the closing zero.
fn string(key: &str, value: &str) -> Vec<u8> {
    let v = utf16(value);
    node(key, &v, (v.len() / 2) as u16, true, &[])
}

/// A `.res` file with one version block (VS_VERSIONINFO) in US English.
fn version_resource(product: &str, file: &str, version: &str) -> Vec<u8> {
    // "0.9.0" as four numbers: 0, 9, 0, 0
    let mut n = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (a, b, c, d) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    let (ms, ls) = ((a << 16) | (b & 0xFFFF), (c << 16) | (d & 0xFFFF));
    // the fixed part (VS_FIXEDFILEINFO): 13 numbers of 4 bytes
    let fixed: Vec<u8> = [0xFEEF_04BDu32, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let strings = node(
        "StringFileInfo",
        &[],
        0,
        true,
        &[node(
            "040904b0", // US English, Unicode
            &[],
            0,
            true,
            &[string("FileDescription", product), string("FileVersion", version), string("OriginalFilename", file), string("ProductName", product), string("ProductVersion", version)],
        )],
    );
    let language: Vec<u8> = [0x0409u16, 1200].iter().flat_map(|v| v.to_le_bytes()).collect();
    let var = node("VarFileInfo", &[], 0, true, &[node("Translation", &language, 4, false, &[])]);
    let block = node("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &[strings, var]);

    // The .res file: an empty first entry, then the entry for the version block (type 16, id 1).
    let mut res: Vec<u8> = Vec::new();
    for v in [0u32, 32] {
        res.extend(v.to_le_bytes());
    }
    res.extend([0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
    res.extend([0u8; 16]);
    res.extend((block.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    res.extend([0xFF, 0xFF, 16, 0, 0xFF, 0xFF, 1, 0]); // type: version; name: 1
    res.extend(0u32.to_le_bytes()); // data version
    res.extend(0x0030u16.to_le_bytes()); // memory flags
    res.extend(0x0409u16.to_le_bytes()); // language: US English
    res.extend([0u8; 8]); // version, characteristics
    res.extend(block);
    pad(&mut res);
    res
}
