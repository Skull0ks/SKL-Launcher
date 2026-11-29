fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("ProductName", "SKL Launcher");
        res.set("FileDescription", "SKL Launcher");
        res.set("CompanyName", "Skull0ks");
        res.set("LegalCopyright", "Skull0ks");
        res.set("OriginalFilename", "SKL Launcher.exe");
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=winresource failed: {}", e);
        }
    }
}
