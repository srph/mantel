use std::{env, fs, path::PathBuf};

/// Embeds the icon and the version info that Windows shows as the app's name,
/// in Task Manager, Startup apps and the file's properties.
fn main() {
    println!("cargo:rerun-if-changed=assets/mantel.ico");
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = root.join("assets").join("mantel.ico");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = version.split(['-', '+']).next().unwrap().replace('.', ",") + ",0";

    // GPUI looks for the window icon at resource id 1.
    let rc = format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Mantel"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "mantel"
      VALUE "OriginalFilename", "mantel.exe"
      VALUE "ProductName", "Mantel"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace('\\', "\\\\"),
    );
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("mantel.rc");
    fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
