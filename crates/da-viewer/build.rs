//! The resources of the Windows program: the icon, the version information and the manifest.

use std::error::Error;
use std::path::Path;

/// The pictures of the default icon (tools/icons/da-icons.sh), with their sides as names.
const ICONS: &str = "icon";
/// 256 is the largest of an `.ico` file.
const SIDES: [u16; 5] = [16, 32, 64, 128, 256];

/// Version 6 of the common controls gives message boxes the look of the system.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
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
</assembly>
"#;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={ICONS}");
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    let icon = Path::new(&std::env::var("OUT_DIR")?).join("icon.ico");
    std::fs::write(&icon, ico()?)?;
    winresource::WindowsResource::new()
        .set_icon(icon.to_str().ok_or("the build folder is not UTF-8")?)
        .set_manifest(MANIFEST)
        .set("ProductName", "Desktop Stories")
        .set("FileDescription", "Desktop Stories")
        .set("OriginalFilename", "Desktop Stories.exe")
        .set("LegalCopyright", "GPL-3.0-or-later")
        .compile()?;
    Ok(())
}

/// An `.ico` file with the PNG pictures of the icon.
fn ico() -> Result<Vec<u8>, Box<dyn Error>> {
    let pictures = SIDES
        .iter()
        .map(|&side| std::fs::read(format!("{ICONS}/{side}.png")).map(|png| (side, png)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut file = Vec::new();
    for value in [0_u16, 1, u16::try_from(pictures.len())?] {
        file.extend(value.to_le_bytes());
    }
    let mut offset = 6 + 16 * u32::try_from(pictures.len())?;
    for (side, png) in &pictures {
        // 0 means 256.
        let side = u8::try_from(*side).unwrap_or(0);
        let length = u32::try_from(png.len())?;
        file.extend([side, side, 0, 0]);
        file.extend(1_u16.to_le_bytes());
        file.extend(32_u16.to_le_bytes());
        file.extend(length.to_le_bytes());
        file.extend(offset.to_le_bytes());
        offset += length;
    }
    for (_, png) in &pictures {
        file.extend(png);
    }
    Ok(file)
}
