use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest.join("assets");
    let icon = assets.join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc_file = out.join("app.rc");
    let res_file = out.join("app.res");

    let Some(rc_exe) = find_rc() else {
        println!("cargo:warning=rc.exe not found, icon resource is not embedded (runtime icon.ico fallback)");
        return;
    };

    // 1 = 平时 / 默认图标，2 = 游戏，3 = 暂停（后两个用于托盘状态图标，缺失时运行时回退到默认）
    // 资源路径写成相对 manifest 的 ASCII 路径，并在 manifest 目录下运行 rc.exe：
    // 工程目录含中文时，rc.exe 按 ANSI 代码页读 .rc 里的绝对路径会 “file not found”，图标资源就静默丢了
    let mut src = String::from("1 ICON \"assets\\\\icon.ico\"\n");
    for (id, name) in [(2, "icon_game.ico"), (3, "icon_paused.ico")] {
        let p = assets.join(name);
        println!("cargo:rerun-if-changed={}", p.display());
        if p.is_file() {
            src.push_str(&format!("{} ICON \"assets\\\\{}\"\n", id, name));
        }
    }
    if std::fs::write(&rc_file, src).is_err() {
        println!("cargo:warning=failed to write app.rc");
        return;
    }
    match Command::new(&rc_exe)
        .current_dir(&manifest)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status()
    {
        Ok(st) if st.success() && res_file.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_file.display());
        }
        _ => {
            println!("cargo:warning=rc.exe failed, icon resource is not embedded");
        }
    }
}

fn find_rc() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Ok(kits) = std::env::var("ProgramFiles(x86)") {
        bases.push(Path::new(&kits).join("Windows Kits").join("10").join("bin"));
    }
    bases.push(PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin"));
    bases.push(PathBuf::from(r"C:\Program Files\Windows Kits\10\bin"));
    for bin in bases {
        if let Ok(rd) = std::fs::read_dir(&bin) {
            for e in rd.flatten() {
                let p = e.path().join("x64").join("rc.exe");
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    // 版本号字符串排序：10.0.26100.0 > 10.0.17134.0
    candidates.sort();
    candidates.pop()
}