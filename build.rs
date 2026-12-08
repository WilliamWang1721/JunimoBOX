use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/AppIcon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_path = out_dir.join("junimobox_app.res");
    let rc_input = PathBuf::from("assets/app.rc");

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

    println!("cargo:warning=Could not locate rc.exe or windres; Windows EXE icon was not embedded.");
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
