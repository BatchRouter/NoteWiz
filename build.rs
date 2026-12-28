fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/notewiz.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/notewiz.ico")
            .set("CompanyName", "BatchRouter")
            .set("ProductName", "NoteWiz")
            .set("FileDescription", "NoteWiz")
            .compile()
            .expect("Windows resource");
    }
}
