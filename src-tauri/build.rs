use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn android_abi_for_target(target_triple: &str) -> Option<&'static str> {
    match target_triple {
        "aarch64-linux-android" => Some("arm64-v8a"),
        "armv7-linux-androideabi" => Some("armeabi-v7a"),
        "i686-linux-android" => Some("x86"),
        "x86_64-linux-android" => Some("x86_64"),
        _ => None,
    }
}

fn find_windows_mpv_link_name(dir: &Path) -> Option<&'static str> {
    if dir.join("mpv.lib").exists() {
        Some("mpv")
    } else if dir.join("mpv-2.lib").exists() {
        Some("mpv-2")
    } else if dir.join("libmpv.lib").exists() {
        Some("libmpv")
    } else if dir.join("libmpv-2.lib").exists() {
        Some("libmpv-2")
    } else if dir.join("libmpv.dll.a").exists() || dir.join("mpv.dll.a").exists() {
        Some("mpv")
    } else if dir.join("libmpv-2.dll.a").exists() || dir.join("mpv-2.dll.a").exists() {
        Some("mpv-2")
    } else {
        None
    }
}

fn has_windows_ffmpeg_import_library(dir: &Path, name: &str) -> bool {
    [
        format!("{name}.lib"),
        format!("lib{name}.dll.a"),
        format!("{name}.dll.a"),
    ]
    .iter()
    .any(|candidate| dir.join(candidate).exists())
}

fn has_bundled_mpv(target_os: &str, mpv_lib_dir: &Path) -> bool {
    if !mpv_lib_dir.is_dir() {
        return false;
    }

    match target_os {
        "macos" => {
            mpv_lib_dir.join("libmpv.dylib").exists()
                || mpv_lib_dir.join("libmpv.2.dylib").exists()
        }
        "windows" => find_windows_mpv_link_name(mpv_lib_dir).is_some(),
        "linux" => {
            mpv_lib_dir.join("libmpv.so").exists()
                || mpv_lib_dir.join("libmpv.so.2").exists()
                || mpv_lib_dir.join("libmpv.so.1").exists()
        }
        "android" => mpv_lib_dir.join("libmpv.so").exists(),
        _ => mpv_lib_dir.join("libmpv.dylib").exists(),
    }
}

fn find_macos_bundled_dylib_link_name(dir: &Path, prefix: &str) -> Option<String> {
    let unversioned = format!("lib{prefix}.dylib");
    if dir.join(&unversioned).exists() {
        return Some(prefix.to_string());
    }

    let entries = fs::read_dir(dir).ok()?;
    let mut matches: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let stem = name.strip_prefix("lib")?.strip_suffix(".dylib")?;
            if stem == prefix || stem.starts_with(&format!("{prefix}.")) {
                Some(stem.to_string())
            } else {
                None
            }
        })
        .collect();
    matches.sort();
    matches.into_iter().next()
}

fn probe_system_pkg_config(names: &[&str]) -> bool {
    for name in names {
        if pkg_config::Config::new()
            .cargo_metadata(true)
            .probe(name)
            .is_err()
        {
            return false;
        }
    }
    true
}

fn link_macos_frameworks() {
    println!("cargo:rustc-link-lib=framework=QuartzCore");
    println!("cargo:rustc-link-lib=framework=MediaPlayer");
}

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let manifest_path = PathBuf::from(manifest_dir);
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_triple = env::var("TARGET").unwrap_or_default();

    println!("cargo:rerun-if-env-changed=NIRA_MPV_LIB_DIR");
    println!("cargo:rerun-if-env-changed=NIRA_USE_SYSTEM_MPV");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    println!("cargo:rerun-if-env-changed=TARGET");
    println!("cargo:rerun-if-changed=libs/mpv");

    let use_system_mpv = env::var("NIRA_USE_SYSTEM_MPV").ok().as_deref() == Some("1");

    let custom_mpv_dir = env::var("NIRA_MPV_LIB_DIR")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);

    let default_mpv_lib_dir = if target_os == "android" {
        let abi = android_abi_for_target(&target_triple).unwrap_or_else(|| {
            panic!(
                "\n[!] Unsupported Android target '{}'. Expected one of: aarch64-linux-android, armv7-linux-androideabi, i686-linux-android, x86_64-linux-android\n",
                target_triple
            );
        });
        manifest_path.join("libs").join("mpv").join("android").join(abi)
    } else {
        manifest_path.join("libs").join("mpv")
    };

    let explicit_or_bundled_dir = if use_system_mpv && custom_mpv_dir.is_none() {
        None
    } else {
        custom_mpv_dir
            .filter(|dir| has_bundled_mpv(&target_os, dir))
            .or_else(|| {
                has_bundled_mpv(&target_os, &default_mpv_lib_dir)
                    .then_some(default_mpv_lib_dir.clone())
            })
    };

    if let Some(mpv_lib_dir) = explicit_or_bundled_dir {
        println!("cargo:rustc-link-search=native={}", mpv_lib_dir.display());
        match target_os.as_str() {
            "windows" => {
                let link_name = find_windows_mpv_link_name(&mpv_lib_dir).unwrap_or("mpv");
                println!("cargo:rustc-link-lib=dylib={link_name}");
                for library in ["avformat", "avcodec", "avutil", "swscale"] {
                    if !has_windows_ffmpeg_import_library(&mpv_lib_dir, library) {
                        panic!(
                            "\n[!] Cannot find FFmpeg import library for '{library}' under: {}\n    Run `npm run setup:libs` or provide upstream FFmpeg import libraries.\n",
                            mpv_lib_dir.display()
                        );
                    }
                    println!("cargo:rustc-link-lib=dylib={library}");
                }
            }
            "macos" => {
                let mpv_link = find_macos_bundled_dylib_link_name(&mpv_lib_dir, "mpv")
                    .unwrap_or_else(|| "mpv".to_string());
                println!("cargo:rustc-link-lib=dylib={mpv_link}");
                for library in ["avformat", "avcodec", "avutil", "swscale"] {
                    let link = find_macos_bundled_dylib_link_name(&mpv_lib_dir, library)
                        .unwrap_or_else(|| library.to_string());
                    println!("cargo:rustc-link-lib=dylib={link}");
                }
                link_macos_frameworks();
            }
            _ => {
                println!("cargo:rustc-link-lib=mpv");
                for library in ["avformat", "avcodec", "avutil", "swscale"] {
                    println!("cargo:rustc-link-lib=dylib={library}");
                }
                if target_os == "linux" {
                    println!("cargo:rustc-link-arg=-Wl,--disable-new-dtags");
                    println!(
                        "cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib/nira:$ORIGIN/lib:$ORIGIN"
                    );
                }
            }
        }
    } else if matches!(target_os.as_str(), "linux" | "macos") {
        let required = ["mpv", "libavformat", "libavcodec", "libavutil", "libswscale"];
        if !probe_system_pkg_config(&required) {
            panic!(
                "\n[!] Could not locate upstream libmpv and FFmpeg libraries via pkg-config or under {}.\n    On Arch Linux: install `mpv` and `ffmpeg`.\n    On Ubuntu/Debian: install `libmpv-dev libavformat-dev libavcodec-dev libavutil-dev libswscale-dev`.\n    On macOS: run `brew install mpv ffmpeg` or set `NIRA_MPV_LIB_DIR`.\n",
                default_mpv_lib_dir.display()
            );
        }
        if target_os == "macos" {
            link_macos_frameworks();
        }
    } else {
        panic!(
            "\n[!] Cannot find upstream libmpv runtime/import library for target '{}'.\n    Expected under: {} (or set NIRA_MPV_LIB_DIR).\n",
            target_triple,
            default_mpv_lib_dir.display()
        );
    }

    tauri_build::build();
}
