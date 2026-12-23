fn main() {
    println!("cargo:rerun-if-changed=assets/rustify.ico");
    winresource::WindowsResource::new().set_icon("assets/rustify.ico").set("ProductName", "Rustify").set("FileDescription", "Rustify").compile().expect("the icon");
}
