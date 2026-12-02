use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, Setting, SupportedOS};
use embed_manifest::new_manifest;

fn main() {
    // Per-monitor v2 DPI (physical pixels everywhere), UTF-8 code page, long paths.
    let manifest = new_manifest("Snapix")
        .dpi_awareness(DpiAwareness::PerMonitorV2)
        .active_code_page(ActiveCodePage::Utf8)
        .long_path_aware(Setting::Enabled)
        .supported_os(SupportedOS::Windows10..);
    // The icon is ordinal 1 (Explorer, taskbar, and the tray icon loads it from there).
    let icon = icon();
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().expect("UTF-8 OUT_DIR"))
        .set_manifest(&manifest.to_string())
        .set("ProductName", "Snapix")
        .set("FileDescription", "Snapix")
        .set("CompanyName", "mattiach")
        .set("LegalCopyright", "© mattiach")
        .compile()
        .expect("embed resources");
    println!("cargo:rerun-if-changed=build.rs");
    languages();
}

/// `assets/icon/snapix.png` → `OUT_DIR/snapix.ico` (16–256 px, PNG entries).
fn icon() -> std::path::PathBuf {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    use image::imageops::FilterType;
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/icon/snapix.png");
    println!("cargo:rerun-if-changed={}", src.display());
    let logo = image::open(&src).expect("assets/icon/snapix.png").into_rgba8();
    let frames: Vec<_> = [16, 20, 24, 32, 40, 48, 64, 128, 256]
        .into_iter()
        .map(|s| {
            let im = image::imageops::resize(&logo, s, s, FilterType::Lanczos3);
            IcoFrame::as_png(im.as_raw(), s, s, image::ExtendedColorType::Rgba8).expect("icon frame")
        })
        .collect();
    let ico = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("snapix.ico");
    IcoEncoder::new(std::fs::File::create(&ico).unwrap())
        .encode_images(&frames)
        .expect("write snapix.ico");
    // a copy next to the exe (target/<profile>/snapix.ico) for the MSI
    if let Some(exe_dir) = ico.ancestors().nth(4) {
        let _ = std::fs::copy(&ico, exe_dir.join("snapix.ico"));
    }
    ico
}

/// Every `assets/i18n/<code>.ftl` is embedded: adding a language is adding a file.
/// Generates `LANGUAGES: &[(code, ftl source)]`.
fn languages() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/i18n");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("assets/i18n")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "ftl"))
        .collect();
    files.sort();
    let mut out = String::from(
        "/// (language code, Fluent source), from assets/i18n/*.ftl.\npub static LANGUAGES: &[(&str, &str)] = &[\n",
    );
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        let code = f.file_stem().unwrap().to_string_lossy();
        let path = f.canonicalize().unwrap();
        out.push_str(&format!(
            "    ({code:?}, include_str!({:?})),\n",
            path.display().to_string()
        ));
    }
    out.push_str("];\n");
    assert!(
        files.iter().any(|f| f.ends_with("en.ftl")),
        "assets/i18n/en.ftl is the source language"
    );
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("languages.rs");
    std::fs::write(dest, out).unwrap();
}
