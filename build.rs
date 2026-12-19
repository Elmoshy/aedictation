fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("Assets/app.ico");
        res.set_manifest_file("app.manifest");
        res.set("ProductName", "AEDictation");
        res.set("FileDescription", "Fast Arabic and English voice typing for Windows");
        res.set("CompanyName", "AEDictation");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "AEDictation.exe");
        res.set("InternalName", "AEDictation");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to compile Windows resources: {}", e);
        }
    }
}
