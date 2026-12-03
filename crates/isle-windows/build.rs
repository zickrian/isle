// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! isle.exe's resources, built for Windows only: its icon (packaging/windows/isle.ico), its version (what
//! Explorer's Properties → Details shows), and its manifest: per-monitor DPI awareness (v2), Windows 10 and 11, the
//! common controls' version 6, no administrator, Windows' segment heap (the one Windows' own apps use: less memory
//! held for the same work), and the `<msix>` element that ties isle.exe to Isle's identity package
//! (src/package.rs).
//!
//! Written here as a compiled resource file (.res) by hand, so no resource compiler is needed: Microsoft's linker
//! and LLVM's (which the GNU targets link with through Zig, and `gnullvm` always) both take a .res as it is. GNU's
//! own linker (ld.bfd) does not; build those targets with LLVM's.

use std::path::{Path, PathBuf};

#[path = "src/package.rs"]
#[allow(dead_code)]
mod package;

/// RT_ICON, RT_GROUP_ICON, RT_VERSION and RT_MANIFEST (winuser.h).
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
/// English (United States), and Unicode text: the version's one block of strings ("040904B0").
const LANGUAGE: u16 = 0x0409;
const CODE_PAGE: u16 = 1200;

fn main() {
    let ico =
        Path::new(env("CARGO_MANIFEST_DIR").as_str()).join("../../packaging/windows/isle.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/package.rs");
    println!("cargo:rerun-if-env-changed=ISLE_PUBLISHER");
    println!("cargo:rerun-if-changed={}", ico.display());
    // On Linux only the platform-free parts are built (and tested): nothing to add.
    if env("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let version = env("CARGO_PKG_VERSION");
    let icon = std::fs::read(&ico).unwrap_or_else(|e| panic!("{}: {e}", ico.display()));
    let res = PathBuf::from(env("OUT_DIR")).join("isle.res");
    std::fs::write(&res, resources(&icon, &version)).expect("isle.res written");
    println!("cargo:rustc-link-arg-bins={}", res.display());
    // Microsoft's linker makes no manifest of its own: the one here is the only one.
    if env("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// The .res file: an empty first entry (as every .res starts), then each icon, the group naming them (1, the
/// program's icon), the version and the manifest (1, the one Windows reads as it starts the program).
fn resources(ico: &[u8], version: &str) -> Vec<u8> {
    let mut res = Vec::new();
    entry(&mut res, 0, 0, 0, 0, &[]);
    let (images, group) = icons(ico);
    for (id, image) in images.iter().enumerate() {
        entry(&mut res, RT_ICON, id as u16 + 1, 0x1010, LANGUAGE, image);
    }
    entry(&mut res, RT_GROUP_ICON, 1, 0x1030, LANGUAGE, &group);
    entry(
        &mut res,
        RT_VERSION,
        1,
        0x0030,
        LANGUAGE,
        &version_info(version),
    );
    entry(
        &mut res,
        RT_MANIFEST,
        1,
        0x0030,
        LANGUAGE,
        manifest(version).as_bytes(),
    );
    res
}

/// One resource: its header (its type and name as numbers), its data, padded to four bytes.
fn entry(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, language: u16, data: &[u8]) {
    let header: [u32; 2] = [data.len() as u32, 32];
    for value in header {
        res.extend(value.to_le_bytes());
    }
    for value in [0xFFFF, kind, 0xFFFF, name] {
        res.extend(u16::to_le_bytes(value));
    }
    // Its data version, memory flags, language, version and characteristics.
    res.extend(0u32.to_le_bytes());
    res.extend(flags.to_le_bytes());
    res.extend(language.to_le_bytes());
    res.extend(0u32.to_le_bytes());
    res.extend(0u32.to_le_bytes());
    res.extend(data);
    pad(res);
}

fn pad(bytes: &mut Vec<u8>) {
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
}

/// An .ico's images, and the group that lists them by their resource numbers (1 on): GRPICONDIR's entries are the
/// file's, with the image's number in place of its place in the file.
fn icons(ico: &[u8]) -> (Vec<Vec<u8>>, Vec<u8>) {
    let u16_at = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes([ico[at], ico[at + 1], ico[at + 2], ico[at + 3]]);
    assert!(
        ico.len() >= 6 && u16_at(0) == 0 && u16_at(2) == 1,
        "isle.ico is not an icon"
    );
    let count = usize::from(u16_at(4));
    let mut group = Vec::new();
    group.extend(0u16.to_le_bytes());
    group.extend(1u16.to_le_bytes());
    group.extend((count as u16).to_le_bytes());
    let mut images = Vec::new();
    for i in 0..count {
        let at = 6 + 16 * i;
        let (size, offset) = (u32_at(at + 8) as usize, u32_at(at + 12) as usize);
        assert!(offset + size <= ico.len(), "isle.ico is cut short");
        images.push(ico[offset..offset + size].to_vec());
        // Width, height, colours, reserved, planes, bits per pixel and size, as in the file; then its number.
        group.extend(&ico[at..at + 12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    (images, group)
}

/// VS_VERSIONINFO: the version as numbers (VS_FIXEDFILEINFO), then its strings, then its language.
fn version_info(version: &str) -> Vec<u8> {
    let numbers: Vec<u32> = package::version(version)
        .split('.')
        .map(|n| n.parse().unwrap_or(0))
        .collect();
    let (high, low) = (numbers[0] << 16 | numbers[1], numbers[2] << 16 | numbers[3]);
    // A test version ("1.9.0-beta.1") is marked as one (VS_FF_PRERELEASE).
    let flags = if version.contains('-') { 0x2 } else { 0 };
    let fixed: Vec<u8> = [
        0xFEEF_04BD, // its signature
        0x0001_0000, // its own version
        high,
        low, // the file's version
        high,
        low,  // the product's
        0x3F, // which flags count
        flags,
        0x0004_0004, // for Windows NT, 32 bits and up (VOS_NT_WINDOWS32)
        1,           // a program (VFT_APP)
        0,
        0,
        0,
    ]
    .iter()
    .flat_map(|n: &u32| n.to_le_bytes())
    .collect();
    let strings = [
        ("CompanyName", "zickrian"),
        ("FileDescription", "Isle"),
        ("FileVersion", version),
        ("InternalName", "isle"),
        ("LegalCopyright", "Copyright (C) 2026 zickrian"),
        (
            "Comments",
            "Free software under the GNU General Public License, version 3 or later (GPL-3.0-or-later)",
        ),
        ("OriginalFilename", "isle.exe"),
        ("ProductName", "Isle"),
        ("ProductVersion", version),
    ];
    let table = node(
        &format!("{LANGUAGE:04X}{CODE_PAGE:04X}"),
        Value::None,
        &strings
            .iter()
            .map(|(key, text)| node(key, Value::Text(text), &[]))
            .collect::<Vec<_>>(),
    );
    let translation: Vec<u8> = [LANGUAGE, CODE_PAGE]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    node(
        "VS_VERSION_INFO",
        Value::Binary(&fixed),
        &[
            node("StringFileInfo", Value::None, &[table]),
            node(
                "VarFileInfo",
                Value::None,
                &[node("Translation", Value::Binary(&translation), &[])],
            ),
        ],
    )
}

enum Value<'a> {
    None,
    Text(&'a str),
    Binary(&'a [u8]),
}

/// One block of the version: its length, its value's length (in characters for text, bytes otherwise), whether
/// its value is text, its key, its value, its children, each on four bytes.
fn node(key: &str, value: Value, children: &[Vec<u8>]) -> Vec<u8> {
    let (bytes, length, text): (Vec<u8>, usize, bool) = match value {
        Value::None => (Vec::new(), 0, true),
        Value::Text(text) => {
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            (
                wide.iter().flat_map(|c| c.to_le_bytes()).collect(),
                wide.len(),
                true,
            )
        }
        Value::Binary(bytes) => (bytes.to_vec(), bytes.len(), false),
    };
    let mut block = vec![0, 0];
    block.extend((length as u16).to_le_bytes());
    block.extend(u16::from(text).to_le_bytes());
    for c in key.encode_utf16().chain([0]) {
        block.extend(c.to_le_bytes());
    }
    pad(&mut block);
    block.extend(bytes);
    for child in children {
        pad(&mut block);
        block.extend(child);
    }
    let total = block.len() as u16;
    block[..2].copy_from_slice(&total.to_le_bytes());
    block
}

/// isle.exe's manifest.
fn manifest(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="{name}" version="{version}"/>
  <description>Isle</description>
  <msix xmlns="urn:schemas-microsoft-com:msix.v1" publisher="{publisher}" packageName="{name}" applicationId="{app}"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#,
        name = package::NAME,
        version = package::version(version),
        publisher = attribute(package::PUBLISHER),
        app = package::APP_ID,
    )
}

/// `text` as an XML attribute's value: a certificate's subject may hold quotes (`O="Name, Inc."`) or `&`.
fn attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
