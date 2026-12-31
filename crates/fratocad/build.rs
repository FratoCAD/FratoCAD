//! Puts the icon, the version information and the application manifest into `fratocad.exe`.
//!
//! The version comes from `workspace.package.version` through the Cargo environment. If no
//! resource compiler is found the program is built without these resources and a warning says so.

/// Without this flag an optimised program reckons wrong here and there, see `.cargo/config.toml`.
const NEEDED: &str = "-join-liveintervals=false";

/// Per-monitor DPI v2, long paths and UTF-8 as the process code page (Windows 10 1903 or newer;
/// older versions ignore what they do not know).
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="FratoCAD.FratoCAD" version="1.0.0.0" processorArchitecture="*"/>
  <description>FratoCAD, CAD for timber construction</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/fratocad.ico");
    println!("cargo:rerun-if-changed=assets/frato-file.ico");
    let is = |name: &str, value: &str| std::env::var(name).as_deref() == Ok(value);
    let flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    if is("CARGO_CFG_TARGET_ARCH", "x86_64") && !is("OPT_LEVEL", "0") && !flags.contains(NEEDED) {
        println!(
            "cargo::error=the compiler was not given -Cllvm-args={NEEDED}: build inside of the repository, and add it to RUSTFLAGS if you set them (see .cargo/config.toml)"
        );
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/fratocad.ico")
        // Of a drawing. The entry for `.frato` in Windows names it by this number, see `file_type.rs`.
        .set_icon_with_id("assets/frato-file.ico", "2")
        .set_manifest(MANIFEST)
        .set_language(0x0409)
        .set("ProductName", "FratoCAD")
        .set("FileDescription", "FratoCAD, CAD for timber construction")
        .set("CompanyName", "FratoCAD contributors")
        .set(
            "LegalCopyright",
            "Copyright (c) 2026 FratoCAD contributors. MIT or Apache-2.0.",
        )
        .set("OriginalFilename", "fratocad.exe")
        .set("InternalName", "fratocad");
    if let Err(error) = resource.compile() {
        println!(
            "cargo:warning=no icon, version information or manifest in fratocad.exe: the resource compiler failed ({error}). Install the Windows SDK or set RC_PATH."
        );
    }
}
