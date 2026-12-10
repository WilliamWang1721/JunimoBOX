use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn parse_pkg_version_quad() -> (u16, u16, u16, u16, String) {
    let raw = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "4.3.0".to_string());
    let base = raw.split('-').next().unwrap_or("4.3.0");
    let mut parts = base.split('.').filter_map(|p| p.parse::<u16>().ok());
    let major = parts.next().unwrap_or(4);
    let minor = parts.next().unwrap_or(3);
    let patch = parts.next().unwrap_or(0);
    let build = raw
        .split("-preview.")
        .nth(1)
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(0);
    (major, minor, patch, build, raw)
}

fn generate_windows_rc(out_dir: &Path) -> PathBuf {
    let (maj, min, pat, bld, ver_str) = parse_pkg_version_quad();
    let rc_content = format!(
        r#"#pragma code_page(65001)
1 ICON "AppIcon.ico"
1 24 "app.manifest"

1 VERSIONINFO
FILEVERSION {maj},{min},{pat},{bld}
PRODUCTVERSION {maj},{min},{pat},{bld}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "William Wang"
            VALUE "FileDescription", "JunimoBOX - Stardew Valley Mod Manager"
            VALUE "FileVersion", "{ver_str}"
            VALUE "InternalName", "junimobox"
            VALUE "LegalCopyright", "Copyright (c) 2026 William Wang"
            VALUE "OriginalFilename", "JunimoBox.exe"
            VALUE "ProductName", "JunimoBOX"
            VALUE "ProductVersion", "{ver_str}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );
    let rc_path = out_dir.join("junimobox_generated.rc");
    let _ = fs::write(&rc_path, rc_content);
    rc_path
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/AppIcon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Standard Windows PE exploit-mitigation flags expected by modern AV / EDR static analyzers
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=junimobox=/DYNAMICBASE");
        println!("cargo:rustc-link-arg-bin=junimobox=/NXCOMPAT");
        println!("cargo:rustc-link-arg-bin=junimobox=/HIGHENTROPYVA");
        if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
            println!("cargo:rustc-link-arg-bin=junimobox=/CETCOMPAT");
        }
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("junimobox_app.res");
    let rc_input = generate_windows_rc(&out_dir);

    if let Some(rc) = find_windows_rc() {
        let status = Command::new(&rc)
            .args(["/nologo", "/i", "assets", "/fo"])
            .arg(&res_path)
            .arg(&rc_input)
            .status();
        if matches!(status, Ok(s) if s.success()) && res_path.is_file() {
            println!("cargo:rustc-link-arg-bin=junimobox={}", res_path.display());
            return;
        }
    }

    // Fallback for GNU / LLVM toolchains (windres / llvm-windres)
    for tool in ["x86_64-w64-mingw32-windres", "llvm-windres", "windres"] {
        let obj_path = out_dir.join("junimobox_app.o");
        let status = Command::new(tool)
            .arg("--include-dir")
            .arg("assets")
            .arg(&rc_input)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&obj_path)
            .status();
        if matches!(status, Ok(s) if s.success()) && obj_path.is_file() {
            println!("cargo:rustc-link-arg-bin=junimobox={}", obj_path.display());
            return;
        }
    }

    println!("cargo:warning=Could not locate rc.exe or windres; Windows PE icon/version/manifest was not embedded.");
}

fn find_windows_rc() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let arch_dir = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        let base = Path::new(root);
        let Ok(entries) = std::fs::read_dir(base) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join(arch_dir).join("rc.exe"))
            .filter(|p| p.is_file())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest);
        }
    }
    None
}
