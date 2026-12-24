use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    slint_build::compile("ui/main.slint").expect("Slint UI must compile");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets");

    let folder = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest folder"));
    let slashes = |path: PathBuf| path.display().to_string().replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION").expect("version");
    let numbers = version.replace('.', ",");
    let script = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEFLAGSMASK 0x3f
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041204b0"
    BEGIN
      VALUE "CompanyName", "GitHub Release Watcher"
      VALUE "FileDescription", "GitHub Release Watcher"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "GitHubReleaseWatcher"
      VALUE "OriginalFilename", "GitHubReleaseWatcher.exe"
      VALUE "ProductName", "GitHub Release Watcher"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x412, 1200
  END
END
"#,
        icon = slashes(folder.join("assets/AppIcon.ico")),
        manifest = slashes(folder.join("app.manifest")),
    );
    let path = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("app.rc");
    fs::write(&path, script).expect("app.rc");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_required()
        .expect("compile resources");
}
