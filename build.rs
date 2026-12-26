#[path = "src/icon.rs"]
mod icon;
fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("openstillview.ico");
    let rgba = icon::icon_rgba();
    let mut ico = vec![0,0,1,0,1,0,64,64,0,0,1,0,32,0];
    let size = 40u32 + 64*64*4 + 64*8;
    ico.extend(size.to_le_bytes()); ico.extend(22u32.to_le_bytes());
    for v in [40u32,64,128] { ico.extend(v.to_le_bytes()); }
    ico.extend(1u16.to_le_bytes()); ico.extend(32u16.to_le_bytes());
    for v in [0u32,64*64*4,0,0,0,0] { ico.extend(v.to_le_bytes()); }
    for y in (0..64).rev() { for x in 0..64 { let p=(y*64+x)*4; ico.extend([rgba[p+2],rgba[p+1],rgba[p],rgba[p+3]]); } }
    ico.extend(vec![0u8;64*8]);
    std::fs::write(&path,ico).unwrap();
    winresource::WindowsResource::new().set_icon(path.to_str().unwrap()).compile().expect("embed Windows icon");
}
