fn main() {
    println!("cargo:rerun-if-changed=../../assets/why-slow.ico");
    println!("cargo:rerun-if-changed=../../assets/app.manifest");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/why-slow.ico")
            .set_manifest_file("../../assets/app.manifest")
            .set("ProductName", "why-slow")
            .set(
                "FileDescription",
                "why-slow — Windows PC Lag & Bottleneck Diagnostics (GUI)",
            )
            .set("CompanyName", "Bl1tzK1ng (Open Source)")
            .set("LegalCopyright", "MIT License")
            .set("OriginalFilename", "why-slow-gui.exe");
        res.compile().expect("failed to compile Windows resources");
    }
}
