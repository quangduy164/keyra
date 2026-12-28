fn main() -> std::io::Result<()> {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    println!("cargo:rerun-if-changed=assets/keyra.ico");
    println!("cargo:rerun-if-changed=assets/keyra-off.ico");
    winresource::WindowsResource::new()
        .set("ProductName", "Keyra")
        .set("FileDescription", "Keyra")
        .set_icon("assets/keyra.ico")
        .set_icon_with_id("assets/keyra-off.ico", "2")
        .compile()
}
