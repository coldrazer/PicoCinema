use std::{env, path::PathBuf, process::Command};

fn main() {
    atlas();
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "android" {
        return;
    }
    println!("cargo:rerun-if-env-changed=ANDROID_NDK_HOME");
    let tools = PathBuf::from(env::var_os("ANDROID_NDK_HOME").expect("Set ANDROID_NDK_HOME"))
        .join("shader-tools")
        .join(if cfg!(target_os = "macos") {
            "darwin-x86_64"
        } else {
            "linux-x86_64"
        });
    for (src, file, defines) in [
        ("cinema.vert", "cinema.vert", ["-DSURFACE=0", "-DROOM=1"]),
        ("cinema.frag", "cinema.frag", ["-DSURFACE=0", "-DROOM=1"]),
        ("cinema.vert", "surface.vert", ["-DSURFACE=1", "-DROOM=1"]),
        ("cinema.frag", "surface.frag", ["-DSURFACE=1", "-DROOM=1"]),
        ("cinema.frag", "cutout.frag", ["-DSURFACE=0", "-DROOM=0"]),
    ] {
        let src = format!("shaders/{src}");
        println!("cargo:rerun-if-changed={src}");
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{file}.spv"));
        assert!(Command::new(tools.join("glslc"))
            .args(defines)
            .args(["--target-env=vulkan1.1", "-O", &src, "-o"])
            .arg(&out)
            .status()
            .unwrap()
            .success());
        assert!(Command::new(tools.join("spirv-val"))
            .args(["--target-env", "vulkan1.1"])
            .arg(&out)
            .status()
            .unwrap()
            .success());
    }
}

fn atlas() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut pixels = vec![0u8; 1024 * 1280];
    let font = fontdue::Font::from_bytes(
        epaint_default_fonts::UBUNTU_LIGHT,
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let mut metrics = String::from("pub const GLYPHS:[[f32;7];224]=[\n");
    for i in 0..224 {
        let (m, b) = font.rasterize((32 + i) as u8 as char, 48.);
        let x = (i % 16) * 64 + 4;
        let y = (i / 16) * 80 + 4;
        assert!(m.width < 58 && m.height < 72);
        for row in 0..m.height {
            for col in 0..m.width {
                pixels[(y + row) * 1024 + x + col] = b[row * m.width + col];
            }
        }
        let record = [
            x as f32,
            y as f32,
            m.width as f32,
            m.height as f32,
            m.xmin as f32,
            m.ymin as f32,
            m.advance_width,
        ];
        metrics.push_str(&format!("{record:?},\n"));
    }
    metrics.push_str("];");
    std::fs::write(out.join("glyphs.rs"), metrics).unwrap();
    std::fs::write(out.join("atlas.r8"), pixels).unwrap();
}
