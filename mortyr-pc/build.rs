//! Encontra o SDL2 (biblioteca de importacao + DLL) e copia o SDL2.dll para a
//! pasta do executavel. Ver docs/03-mapas.md, secao "Visualizador".
//!
//! Procura, nesta ordem:
//! 1. a variavel de ambiente `MORTYR_SDL2_DIR` (pasta que contem `lib/x64`);
//! 2. `third_party/SDL2-*` (pacote "SDL2-devel-*-VC.zip" descompactado).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn find_sdl2() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("MORTYR_SDL2_DIR") {
        return Some(PathBuf::from(dir));
    }
    let third = Path::new(env!("CARGO_MANIFEST_DIR")).join("../third_party");
    let mut found: Vec<PathBuf> = fs::read_dir(&third)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("SDL2-")))
        .collect();
    found.sort();
    found.pop()
}

/// SDL2 sobre o vitaGL e o que os dois usam, do VitaSDK (docs/12-vita.md).
fn link_vita() {
    println!("cargo:rerun-if-env-changed=VITASDK");
    let sdk = env::var("VITASDK").expect("defina VITASDK (use empacotar-vita.ps1)");
    println!("cargo:rustc-link-search=native={sdk}/arm-vita-eabi/lib");
    let libs = [
        "SDL2", "vitaGL", "vitashark", "SceShaccCgExt", "mathneon", "taihen_stub", "SceShaccCg_stub", "SceKernelDmacMgr_stub",
        "SceIme_stub", "SceGxm_stub", "SceDisplay_stub", "SceCtrl_stub", "SceAppMgr_stub", "SceAppUtil_stub", "SceAudio_stub",
        "SceAudioIn_stub", "SceSysmodule_stub", "SceIofilemgr_stub", "SceCommonDialog_stub", "SceTouch_stub", "SceHid_stub",
        "SceMotion_stub", "ScePower_stub", "SceProcessmgr_stub", "stdc++", "m", "c",
    ];
    // As bibliotecas chamam umas as outras: o grupo dispensa a ordem.
    println!("cargo:rustc-link-arg=-Wl,--start-group");
    for l in libs {
        println!("cargo:rustc-link-arg=-l{l}");
    }
    println!("cargo:rustc-link-arg=-Wl,--end-group");
}

fn main() {
    println!("cargo:rerun-if-env-changed=MORTYR_SDL2_DIR");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "vita" {
        link_vita();
        return;
    }
    if target_os != "windows" {
        return; // Em outros sistemas o SDL2 vem do sistema (pkg-config etc.).
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        _ => "x64",
    };
    let Some(root) = find_sdl2() else {
        println!(
            "cargo:warning=SDL2 nao encontrado: baixe SDL2-devel-2.x-VC.zip e descompacte em third_party/ \
             (ou defina MORTYR_SDL2_DIR). Ver docs/03-mapas.md."
        );
        return;
    };
    let lib = root.join("lib").join(arch);
    println!("cargo:rerun-if-changed={}", lib.display());
    println!("cargo:rustc-link-search=native={}", lib.display());

    // OUT_DIR fica dentro de target/<perfil>/build/...: a pasta do perfil e a
    // mae da primeira pasta "build" acima dele.
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let profile_dir = out
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(|b| b.parent());
    if let Some(profile_dir) = profile_dir {
        let dll = lib.join("SDL2.dll");
        if dll.is_file() {
            let _ = fs::copy(&dll, profile_dir.join("SDL2.dll"));
            let _ = fs::create_dir_all(profile_dir.join("deps"));
            let _ = fs::copy(&dll, profile_dir.join("deps").join("SDL2.dll"));
        }
    }
}
