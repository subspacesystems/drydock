// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

//! The app icon files come from the brand logo (`design/brand/logo`), rendered with resvg:
//! `assets/drydock-256.png`, `assets/drydock.ico` (frames 16, 32, 48, 256), the Mac's
//! `assets/drydock.icns` and the Linux hicolor icons. The committed files must match a fresh
//! render.
//!
//! To rewrite the files after the logo changes (this is how the task creates them):
//! `cargo test -p drydock --test it -- --ignored t_app_icon::write_icon_files`
//!
//! Behaviour: `docs/specs/m10-brand-app-icon.md`, `docs/specs/m18-mac-icns.md`.

use std::path::{Path, PathBuf};

use drydock::desktop_entry::{self, ICON_SIZES};
use drydock::window_icon::{self, ICON_PNG};

const FRAMES: [(u32, bool); 4] = [(16, true), (32, true), (48, false), (256, false)];

/// The `.icns` entries in file order: (type, pixels, from the favicon).
const ICNS: [(&[u8; 4], u32, bool); 8] = [
    (b"ic11", 32, true),
    (b"ic12", 64, false),
    (b"ic07", 128, false),
    (b"ic13", 256, false),
    (b"ic08", 256, false),
    (b"ic14", 512, false),
    (b"ic09", 512, false),
    (b"ic10", 1024, false),
];

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn logo(name: &str) -> Vec<u8> {
    let path = crate_dir().join("../../../design/brand/logo").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `(rgba straight alpha, size)`: the logo rendered to a `size` x `size` image.
fn render(svg: &[u8], size: u32) -> Vec<u8> {
    render_at(svg, size, size as f32 / 1000.0, 0.0)
}

/// A frame of the Mac icon: the logo's 1000 units cover 824/1024 of the image, centred, which
/// leaves the transparent margin Mac icons have (100 px each side at 1024 px).
fn render_mac(svg: &[u8], size: u32) -> Vec<u8> {
    let unit = size as f32 / 1024.0;
    render_at(svg, size, unit * 824.0 / 1000.0, unit * 100.0)
}

fn render_at(svg: &[u8], size: u32, scale: f32, offset: f32) -> Vec<u8> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).expect("logo svg parses");
    assert_eq!(tree.size().width(), 1000.0);
    assert_eq!(tree.size().height(), 1000.0);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).expect("pixmap");
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, offset, offset),
        &mut pixmap.as_mut(),
    );
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

/// The source for a frame: the favicon for 16 and 32 px, the app icon above that.
fn frame_svg(small: bool) -> Vec<u8> {
    logo(if small {
        "drydock-favicon.svg"
    } else {
        "drydock-app-icon.svg"
    })
}

fn encode_png(rgba: &[u8], size: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_raw(size, size, rgba.to_vec()).unwrap();
    let mut out = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

fn decode(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("png decodes")
        .to_rgba8();
    (image.width(), image.height(), image.into_raw())
}

fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

fn mean_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from(x.abs_diff(*y)))
        .sum::<f64>()
        / a.len() as f64
}

/// The PNG frames of an .ico: `(width, height, png bytes)` in file order.
fn ico_frames(data: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    assert_eq!(&data[0..4], &[0, 0, 1, 0], "ico header: reserved 0, type 1");
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    (0..count)
        .map(|i| {
            let e = &data[6 + 16 * i..22 + 16 * i];
            // 0 in the width or height byte means 256.
            let w = if e[0] == 0 { 256 } else { u32::from(e[0]) };
            let h = if e[1] == 0 { 256 } else { u32::from(e[1]) };
            let len = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
            let off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
            (w, h, data[off..off + len].to_vec())
        })
        .collect()
}

fn build_ico() -> Vec<u8> {
    let frames: Vec<(u32, Vec<u8>)> = FRAMES
        .iter()
        .map(|&(size, small)| (size, encode_png(&render(&frame_svg(small), size), size)))
        .collect();
    let mut out = vec![0, 0, 1, 0];
    out.extend((frames.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * frames.len();
    for (size, png) in &frames {
        let byte = if *size >= 256 { 0 } else { *size as u8 };
        out.extend([byte, byte, 0, 0]);
        out.extend(1u16.to_le_bytes()); // planes
        out.extend(32u16.to_le_bytes()); // bits per pixel
        out.extend((png.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in &frames {
        out.extend(png);
    }
    out
}

/// An `.icns` file: `icns`, the whole length, then for each entry its type, its length (with
/// these 8 bytes) and a PNG. Lengths are big-endian.
fn build_icns() -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, size, small) in ICNS {
        let png = encode_png(&render_mac(&frame_svg(small), size), size);
        body.extend(kind);
        body.extend((png.len() as u32 + 8).to_be_bytes());
        body.extend(png);
    }
    let mut out = b"icns".to_vec();
    out.extend((body.len() as u32 + 8).to_be_bytes());
    out.extend(body);
    out
}

/// The entries of an `.icns` file: (type, data) in file order.
fn icns_entries(data: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let length = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(&data[0..4], b"icns");
    assert_eq!(length(4), data.len(), "the header holds the file's length");
    let mut entries = Vec::new();
    let mut at = 8;
    while at < data.len() {
        let len = length(at + 4);
        assert!(len >= 8, "entry length");
        entries.push((data[at..at + 4].to_vec(), data[at + 8..at + len].to_vec()));
        at += len;
    }
    entries
}

fn icns_asset() -> Vec<u8> {
    let path = crate_dir().join("assets/drydock.icns");
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
#[ignore = "rewrites the icon files in assets/ from design/brand/logo"]
fn write_icon_files() {
    let assets = crate_dir().join("assets");
    let rgba = render(&logo("drydock-app-icon.svg"), 256);
    std::fs::write(assets.join("drydock-256.png"), encode_png(&rgba, 256)).unwrap();
    std::fs::write(assets.join("drydock.ico"), build_ico()).unwrap();
    std::fs::write(assets.join("drydock.icns"), build_icns()).unwrap();
}

#[test]
fn icns_has_each_size_as_a_fresh_render() {
    let entries = icns_entries(&icns_asset());
    let kinds: Vec<&[u8]> = entries.iter().map(|(k, _)| k.as_slice()).collect();
    let wanted: Vec<&[u8]> = ICNS.iter().map(|(k, _, _)| k.as_slice()).collect();
    assert_eq!(kinds, wanted);
    for ((_, png), (kind, size, small)) in entries.iter().zip(ICNS) {
        let kind = String::from_utf8_lossy(kind);
        let (w, h, rgba) = decode(png);
        assert_eq!((w, h), (size, size), "{kind}");
        let fresh = render_mac(&frame_svg(small), size);
        assert!(
            max_diff(&rgba, &fresh) <= 2,
            "{kind} differs from a fresh render"
        );
    }
}

#[test]
fn icns_art_has_the_mac_margin() {
    let entries = icns_entries(&icns_asset());
    let (_, png) = entries.iter().find(|(k, _)| k == b"ic10").expect("ic10");
    let (w, h, rgba) = decode(png);
    assert_eq!((w, h), (1024, 1024));
    let alpha = |x: usize, y: usize| rgba[(y * 1024 + x) * 4 + 3];
    for (x, y) in [(97, 512), (926, 512), (512, 97), (512, 926), (0, 0)] {
        assert_eq!(alpha(x, y), 0, "margin at {x},{y}");
    }
    for (x, y) in [(102, 512), (921, 512), (512, 102), (512, 921), (512, 512)] {
        assert_eq!(alpha(x, y), 255, "tile at {x},{y}");
    }
}

/// Apple's own tool reads the file.
#[cfg(target_os = "macos")]
#[test]
fn iconutil_reads_the_icns() {
    let out = std::env::temp_dir().join(format!("drydock-{}.iconset", std::process::id()));
    let status = std::process::Command::new("iconutil")
        .args(["-c", "iconset", "-o"])
        .arg(&out)
        .arg(crate_dir().join("assets/drydock.icns"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(out.join("icon_512x512@2x.png").is_file());
    std::fs::remove_dir_all(&out).unwrap();
}

#[cfg(unix)]
#[test]
fn the_mac_bundle_holds_the_icon_and_names_it() {
    use std::os::unix::fs::PermissionsExt;
    use usvg::roxmltree;

    let dir = std::env::temp_dir().join(format!("drydock icns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("drydock"), "stand-in").unwrap();
    let out = std::process::Command::new("bash")
        .args(["-c", "umask 077; exec bash \"$@\"", "bash"])
        .arg(crate_dir().join("../../packaging/macos/bundle.sh"))
        .args(["out", "--binary", "drydock"])
        .env_remove("DRYDOCK_VERSION")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "bundle.sh: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let contents = dir.join("out/Drydock.app/Contents");
    let icon = contents.join("Resources/drydock.icns");
    assert_eq!(std::fs::read(&icon).unwrap(), icns_asset());
    let mode = std::fs::metadata(&icon).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644);

    let text = std::fs::read_to_string(contents.join("Info.plist")).unwrap();
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(&text, options).expect("well-formed XML");
    let keys: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("key") && n.text() == Some("CFBundleIconFile"))
        .collect();
    assert_eq!(keys.len(), 1, "CFBundleIconFile appears once");
    let value = keys[0].next_sibling_element().expect("a value");
    assert!(value.has_tag_name("string"));
    assert_eq!(value.text(), Some("drydock.icns"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn png_is_a_fresh_render_of_the_app_icon() {
    let (w, h, rgba) = decode(&std::fs::read(crate_dir().join("assets/drydock-256.png")).unwrap());
    assert_eq!((w, h), (256, 256));
    let fresh = render(&logo("drydock-app-icon.svg"), 256);
    assert!(
        max_diff(&rgba, &fresh) <= 2,
        "drydock-256.png differs from a fresh render"
    );
}

#[test]
fn png_has_transparent_rounded_corners_and_an_opaque_centre() {
    let (_, _, rgba) = decode(ICON_PNG);
    let alpha = |x: usize, y: usize| rgba[(y * 256 + x) * 4 + 3];
    assert_eq!(alpha(0, 0), 0);
    assert_eq!(alpha(255, 255), 0);
    assert_eq!(alpha(128, 2), 255, "the tile's top edge is opaque");
    assert_eq!(alpha(128, 128), 255);
}

#[test]
fn embedded_png_is_the_asset_and_the_window_icon_is_its_pixels() {
    assert_eq!(
        ICON_PNG,
        std::fs::read(crate_dir().join("assets/drydock-256.png")).unwrap()
    );
    let icon = window_icon::window_icon();
    let (w, h, rgba) = decode(ICON_PNG);
    assert_eq!((icon.width, icon.height), (w, h));
    assert_eq!(icon.rgba, rgba);
}

#[test]
fn ico_has_the_four_frames_in_order_each_a_fresh_render() {
    let data = std::fs::read(crate_dir().join("assets/drydock.ico")).unwrap();
    let frames = ico_frames(&data);
    assert_eq!(frames.len(), 4);
    for ((w, h, png), (size, small)) in frames.iter().zip(FRAMES) {
        assert_eq!((*w, *h), (size, size), "directory entry");
        let (pw, ph, rgba) = decode(png);
        assert_eq!((pw, ph), (size, size), "image size inside the frame");
        let fresh = render(&frame_svg(small), size);
        assert!(
            max_diff(&rgba, &fresh) <= 2,
            "{size} px frame differs from a fresh render of the {} logo",
            if small { "favicon" } else { "app icon" }
        );
    }
}

#[test]
fn linux_hicolor_icons_are_the_app_icon_at_each_size() {
    let dir = Path::new("/data");
    let files = desktop_entry::files_for(dir, Path::new("/x/drydock"));
    for size in ICON_SIZES {
        let suffix = format!(
            "icons/hicolor/{size}x{size}/apps/{}.png",
            window_icon::APP_ID
        );
        let file = files
            .iter()
            .find(|f| f.path.ends_with(&suffix))
            .unwrap_or_else(|| panic!("no hicolor file for {size}"));
        let (w, h, rgba) = decode(&file.bytes);
        assert_eq!((w, h), (size, size));
        if size == 256 {
            assert_eq!(file.bytes, ICON_PNG);
        }
        let fresh = render(&logo("drydock-app-icon.svg"), size);
        assert!(
            mean_diff(&rgba, &fresh) < 4.0,
            "{size} px hicolor icon is not the app icon"
        );
    }
}

#[test]
fn the_old_generator_is_gone_and_the_readme_names_the_logo() {
    let assets = crate_dir().join("assets");
    assert!(
        !assets.join("make-icon.py").exists(),
        "make-icon.py is replaced by the test"
    );
    let readme = std::fs::read_to_string(assets.join("README.md")).unwrap();
    assert!(readme.contains("design/brand/logo"));
    assert!(readme.contains("write_icon_files"));
    assert!(readme.contains("drydock.icns"));
    assert!(!readme.contains("make-icon"));
    assert!(!readme.contains("isometric cube on a navy tile"));
}
