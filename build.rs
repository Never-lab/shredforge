//! Build script: renders the ShredForge icon (vector, via tiny-skia) into a
//! multi-size .ico and a PNG for the window, then embeds the icon, manifest and version info.

#![allow(clippy::field_reassign_with_default)]

use std::{env, fs, path::PathBuf};
use tiny_skia::*;

fn rounded_rect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Path {
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.quad_to(x1, y0, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.quad_to(x1, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.quad_to(x0, y1, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.quad_to(x0, y0, x0 + r, y0);
    pb.close();
    pb.finish().expect("rounded rect")
}

fn render_icon(size: u32) -> Vec<u8> {
    let mut pm = Pixmap::new(size, size).expect("pixmap");
    let s = size as f32 / 256.0;
    let id = Transform::identity();

    // Background: rounded square, crimson -> orange gradient.
    let (x0, y0, x1, y1) = (8.0 * s, 8.0 * s, 248.0 * s, 248.0 * s);
    let bg = rounded_rect(x0, y0, x1, y1, 56.0 * s);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.shader = LinearGradient::new(
        Point::from_xy(x0, y0),
        Point::from_xy(x1, y1),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(0xd9, 0x1a, 0x4d, 255)),
            GradientStop::new(1.0, Color::from_rgba8(0xfb, 0x7a, 0x1e, 255)),
        ],
        SpreadMode::Pad,
        id,
    )
    .expect("gradient");
    pm.fill_path(&bg, &paint, FillRule::Winding, id, None);

    let fill = |pm: &mut Pixmap, path: &Path, r: u8, g: u8, b: u8, a: u8| {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.set_color_rgba8(r, g, b, a);
        pm.fill_path(path, &p, FillRule::Winding, id, None);
    };

    // A sheet of paper going into the slot: a page with one corner folded.
    let mut pb = PathBuilder::new();
    pb.move_to(84.0 * s, 40.0 * s);
    pb.line_to(150.0 * s, 40.0 * s);
    pb.line_to(172.0 * s, 62.0 * s);
    pb.line_to(172.0 * s, 122.0 * s);
    pb.line_to(84.0 * s, 122.0 * s);
    pb.close();
    let page = pb.finish().expect("page");
    fill(&mut pm, &page, 0xff, 0xff, 0xff, 255);
    if size >= 32 {
        let mut pb = PathBuilder::new();
        pb.move_to(150.0 * s, 40.0 * s);
        pb.line_to(172.0 * s, 62.0 * s);
        pb.line_to(150.0 * s, 62.0 * s);
        pb.close();
        let fold = pb.finish().expect("fold");
        fill(&mut pm, &fold, 0xff, 0xc9, 0xb8, 255);
    }
    if size >= 48 {
        // Two lines of "text" on the page.
        for y in [78.0, 96.0] {
            let line = rounded_rect(98.0 * s, y * s, 158.0 * s, (y + 8.0) * s, 4.0 * s);
            fill(&mut pm, &line, 0xf6, 0xa5, 0x8f, 255);
        }
    }

    // The slot of the shredder.
    let slot = rounded_rect(44.0 * s, 116.0 * s, 212.0 * s, 146.0 * s, 15.0 * s);
    fill(&mut pm, &slot, 0xff, 0xff, 0xff, 255);
    let mouth = rounded_rect(62.0 * s, 127.0 * s, 194.0 * s, 135.0 * s, 4.0 * s);
    fill(&mut pm, &mouth, 0xc2, 0x25, 0x3f, 255);

    // Strips coming out underneath, of uneven length.
    let strips: &[(f32, f32, f32)] = if size >= 32 {
        &[
            (84.0, 14.0, 214.0),
            (103.0, 14.0, 196.0),
            (121.0, 14.0, 220.0),
            (139.0, 14.0, 188.0),
            (158.0, 14.0, 208.0),
        ]
    } else {
        &[
            (84.0, 24.0, 214.0),
            (116.0, 24.0, 192.0),
            (148.0, 24.0, 216.0),
        ]
    };
    for &(x, w, bottom) in strips {
        let strip = rounded_rect(
            x * s,
            154.0 * s,
            (x + w) * s,
            bottom * s,
            (w / 2.0 - 1.0) * s,
        );
        fill(&mut pm, &strip, 0xff, 0xff, 0xff, 255);
    }

    pm.encode_png().expect("png")
}

fn write_ico(path: &PathBuf, sizes: &[u32]) {
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&s| render_icon(s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (i, &s) in sizes.iter().enumerate() {
        let b = if s >= 256 { 0 } else { s as u8 };
        out.extend_from_slice(&[b, b, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(pngs[i].len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += pngs[i].len() as u32;
    }
    for p in &pngs {
        out.extend_from_slice(p);
    }
    fs::write(path, out).expect("write ico");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico = out.join("shredforge.ico");
    write_ico(&ico, &[16, 20, 24, 32, 40, 48, 64, 256]);
    let png = render_icon(256);
    fs::write(out.join("icon-256.png"), &png).expect("write png");
    let docs_png = PathBuf::from("docs/assets/shredforge-icon.png");
    if fs::read(&docs_png).ok().as_deref() != Some(&png[..]) {
        let _ = fs::create_dir_all("docs/assets");
        let _ = fs::write(&docs_png, &png);
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ver = env::var("CARGO_PKG_VERSION").expect("version");
    let parts: Vec<u16> = ver
        .split(['.', '-'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    let (ma, mi, pa) = (
        parts[0],
        parts.get(1).copied().unwrap_or(0),
        parts.get(2).copied().unwrap_or(0),
    );
    let ver4 = format!("{ma}.{mi}.{pa}.0");
    println!("cargo:rerun-if-changed=res/shredforge.manifest.in");
    let manifest = fs::read_to_string("res/shredforge.manifest.in")
        .expect("manifest")
        .replace("@VERSION4@", &ver4);
    let manifest_path = out.join("shredforge.manifest");
    fs::write(&manifest_path, manifest).expect("write manifest");
    let esc = |p: &PathBuf| p.display().to_string().replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{ico}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {ma},{mi},{pa},0
PRODUCTVERSION {ma},{mi},{pa},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Zheer Khalid (zheer.dev)"
      VALUE "FileDescription", "ShredForge secure shredder"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "ShredForge"
      VALUE "LegalCopyright", "Copyright (c) 2026 Zheer Khalid. MIT License."
      VALUE "OriginalFilename", "ShredForge.exe"
      VALUE "ProductName", "ShredForge"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = esc(&ico),
        manifest = esc(&manifest_path),
    );
    let rc_path = out.join("shredforge.rc");
    fs::write(&rc_path, rc).expect("write rc");
    embed_resource::compile(&rc_path, embed_resource::NONE);
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
}
