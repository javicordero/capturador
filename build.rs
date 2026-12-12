//! Embebe el icono de marca en el ejecutable de Windows.
//!
//! Solo actúa cuando el objetivo es Windows con MSVC: busca `rc.exe` (variable
//! `RC`, `PATH` o Windows SDK), compila `packaging/windows/capturador.rc` y
//! pasa el `.res` al enlazador. Si no hay SDK se emite un aviso y el build
//! continúa sin icono; Linux y macOS no dependen de este recurso.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/capturador.rc");
    println!("cargo:rerun-if-changed=packaging/windows/capturador.ico");
    println!("cargo:rerun-if-env-changed=RC");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let rc_dir = manifest.join("packaging").join("windows");
    let rc_file = rc_dir.join("capturador.rc");
    if !rc_file.is_file() {
        println!(
            "cargo:warning=no está {}; el ejecutable queda sin icono",
            rc_file.display()
        );
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe no encontrado (Windows SDK); el ejecutable queda sin icono");
        return;
    };
    let res = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("capturador.res");
    let status = Command::new(&rc)
        .current_dir(&rc_dir)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg("capturador.rc")
        .status();
    match status {
        Ok(status) if status.success() && res.is_file() => {
            println!("cargo:rustc-link-arg={}", res.display());
        }
        Ok(status) => println!(
            "cargo:warning={} terminó con {status}; el ejecutable queda sin icono",
            rc.display()
        ),
        Err(error) => println!(
            "cargo:warning=no se pudo ejecutar {}: {error}; el ejecutable queda sin icono",
            rc.display()
        ),
    }
}

/// `rc.exe` del entorno, del `PATH` o del Windows SDK instalado (mayor versión).
fn find_rc() -> Option<PathBuf> {
    if let Some(rc) = env::var_os("RC") {
        let rc = PathBuf::from(rc);
        if rc.is_file() {
            return Some(rc);
        }
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let sdk_root = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("ProgramFiles(x86)")
                .map(|base| PathBuf::from(base).join("Windows Kits").join("10"))
        })?;
    find_sdk_rc(&sdk_root.join("bin"))
}

fn find_sdk_rc(bin: &Path) -> Option<PathBuf> {
    let mut versions: Vec<PathBuf> = std::fs::read_dir(bin)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    versions.sort();
    for version in versions.iter().rev() {
        for arch in ["x64", "x86"] {
            let candidate = version.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
