// Embeds the application icon and a VERSIONINFO resource into the executable.
//
// No build-time crate dependencies: a small `.rc` is written to `OUT_DIR`, compiled with the
// Windows SDK's `rc.exe` and handed to the linker. If `rc.exe` cannot be found the build still
// succeeds, without an icon (a `cargo:warning` says so). `PECOFENCE_RC` overrides the path.
//
// `crates/watchdog/build.rs` and `crates/shellhost/build.rs` include this file so the
// executables carry the same icon.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    // Shared icon; the path is the same relative to either crate directory.
    let ico = manifest_dir
        .join("..")
        .join("app")
        .join("assets")
        .join("pecofence.ico");
    let ico = ico.canonicalize().unwrap_or(ico);

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../app/build.rs");
    println!("cargo:rerun-if-changed={}", ico.display());
    println!("cargo:rerun-if-env-changed=PECOFENCE_RC");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    link_options(&out_dir);
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found (Windows SDK); building without an embedded icon");
        return;
    };

    let rc_path = out_dir.join("pecofence.rc");
    std::fs::write(&rc_path, rc_source(&ico)).expect("write .rc");
    let res_path = out_dir.join("pecofence.res");
    // /nologo, /fo output; no /i needed because the script includes no headers.
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(s) => println!(
            "cargo:warning={} failed ({s}); building without an embedded icon",
            rc.display()
        ),
        Err(e) => println!(
            "cargo:warning=could not run {}: {e}; building without an embedded icon",
            rc.display()
        ),
    }
}

/// Memory: DLLs a process needs only now and then are delay-loaded (WinHTTP for the update
/// check; user32 and shell32 in the watchdog, which needs them once the app has exited), and
/// the app runs on the segment heap, which packaged (Store) apps get by default. The manifest
/// also asks for Common Controls 6, as Explorer does: themed infotips (dark ones in dark mode)
/// and message box buttons. DPI awareness and OS compatibility are unchanged.
fn link_options(out_dir: &Path) {
    let package = env::var("CARGO_PKG_NAME").unwrap_or_default();
    let delayed: &[&str] = match package.as_str() {
        // pdh.dll: the counters of pf.sys.gpu, loaded with the first plugin that asks on a PC
        // with a graphics card.
        "pecofence" => &["winhttp.dll", "pdh.dll"],
        "pecofence-watchdog" => &["user32.dll", "shell32.dll"],
        _ => &[],
    };
    for dll in delayed {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
    }
    if !delayed.is_empty() {
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    // The helper too: the property sheets and the boxes other programs' menu commands show in
    // it are themed as they were inside the app.
    // The command line program says that it is DPI-aware. It has no window, so nothing changes
    // for it; the Store package lists it as an Application of its own (its execution alias),
    // and the Windows App Certification Kit warns about an Application that neither says so
    // in its manifest nor calls the DPI-awareness functions, as pecofence.exe does at its start.
    // The helper also names Windows 10 as a Windows it is made for (the entry covers
    // Windows 11). Without it Windows tells whoever asks in that process, the menu extensions
    // of other programs, that it is version 6.2 (Windows 8), and an extension that asks takes
    // its choices for an old Windows: WinRAR put four rows into the icon menu where File
    // Explorer's menu has one submenu (feedback #372).
    let helper = APP_MANIFEST.replace("</assembly>", &format!("{SUPPORTED_OS}</assembly>"));
    let embedded = match package.as_str() {
        "pecofence" => Some(APP_MANIFEST),
        "pecofence-shell" => Some(helper.as_str()),
        "pecofence-cli" => Some(CLI_MANIFEST),
        _ => None,
    };
    if let Some(text) = embedded {
        let manifest = out_dir.join("pecofence.manifest");
        std::fs::write(&manifest, text).expect("write manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}

const APP_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <asmv3:application>
    <asmv3:windowsSettings xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">
      <heapType>SegmentHeap</heapType>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#;

/// Windows 10 and 11, as File Explorer's own manifest names them.
const SUPPORTED_OS: &str = r#"  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
"#;

const CLI_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#;

/// The resource script: icon 1 plus a VERSIONINFO block derived from the Cargo manifest.
fn rc_source(ico: &Path) -> String {
    let ver = |k: &str| env::var(format!("CARGO_PKG_VERSION_{k}")).unwrap_or_else(|_| "0".into());
    let (major, minor, patch) = (ver("MAJOR"), ver("MINOR"), ver("PATCH"));
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let name = env::var("CARGO_PKG_NAME").unwrap_or_default();
    let description = env::var("CARGO_PKG_DESCRIPTION").unwrap_or_default();
    // Windows shows the file description as the program's name: the source line of its
    // notifications, Task Manager's process list, Settings > Apps > Startup. The app is
    // "PecoFence" there; the watchdog keeps its sentence, which tells the two processes apart.
    // The shell helper is "PecoFence helper": it shows Windows' file dialogs for PecoFence,
    // and the taskbar button of a dialog without a window behind it names its program by
    // this (the crate's sentence was cut off there); Task Manager tells it from the app.
    let description = match name.as_str() {
        "pecofence" => "PecoFence".to_string(),
        "pecofence-shell" => "PecoFence helper".to_string(),
        _ if description.is_empty() => name.clone(),
        _ => description,
    };
    // rc string literals: backslashes must be doubled.
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\"\"");
    let ico = esc(ico.display().to_string().trim_start_matches(r"\\?\"));
    format!(
        r#"1 ICON "{ico}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Dayuan Jiang"
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "{name}"
      VALUE "LegalCopyright", "Copyright (c) Dayuan Jiang. Licensed under the Apache License 2.0."
      VALUE "OriginalFilename", "{name}.exe"
      VALUE "ProductName", "PecoFence"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        description = esc(&description),
        name = esc(&name),
        version = esc(&version),
    )
}

/// `PECOFENCE_RC`, else the newest `rc.exe` under the Windows 10/11 SDK, else `rc.exe` on PATH.
fn find_rc() -> Option<PathBuf> {
    if let Some(p) = env::var("PECOFENCE_RC").ok().filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let kits = env::var("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Program Files (x86)"))
        .join(r"Windows Kits\10\bin");
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(&kits) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !name.starts_with("10.") {
                continue;
            }
            let key: Vec<u32> = name.split('.').map(|p| p.parse().unwrap_or(0)).collect();
            let candidate = entry.path().join("x64").join("rc.exe");
            if candidate.is_file() && best.as_ref().is_none_or(|(k, _)| key > *k) {
                best = Some((key, candidate));
            }
        }
    }
    if let Some((_, path)) = best {
        return Some(path);
    }
    // Fall back to PATH (e.g. inside a Developer Command Prompt).
    Command::new("rc.exe")
        .arg("/?")
        .output()
        .is_ok()
        .then(|| PathBuf::from("rc.exe"))
}
