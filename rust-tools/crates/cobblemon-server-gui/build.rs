fn main() {
    #[cfg(windows)]
    {
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
        let icon_src = std::path::Path::new("../../assets/rayquaza_server_icon.ico");
        let icon_dst = std::path::Path::new(&out_dir).join("rayquaza_server_icon.ico");
        if icon_src.is_file() {
            std::fs::copy(icon_src, &icon_dst).expect("copy rayquaza_server_icon.ico to OUT_DIR");
            let mut res = winresource::WindowsResource::new();
            res.set_icon(&icon_dst.to_string_lossy());
            res.set("ProductName", "Cobblemon Server Updater");
            res.set("FileDescription", "方可夢伺服器更新器 (Rust)");
            let ver = env!("CARGO_PKG_VERSION");
            res.set("ProductVersion", ver);
            res.set("FileVersion", &format!("{ver}.0"));
            if let Err(e) = res.compile() {
                println!("cargo:warning=winresource failed: {e}");
            }
        }
        println!("cargo:rerun-if-changed=../../assets/rayquaza_server_icon.ico");
    }
}
