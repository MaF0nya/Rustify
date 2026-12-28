/// The newer common controls of Windows, for the window of `fall`.
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=assets/rustify.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    // Cargo knows no number of four parts: the hotfix 1.2.3.1 is written `1.2.3+1` there
    let version = std::env::var("CARGO_PKG_VERSION").unwrap().replace('+', ".");
    println!("cargo:rustc-env=RUSTIFY_VERSION={version}");
    winresource::WindowsResource::new().set_icon("assets/rustify.ico").set("ProductName", "Rustify").set("FileDescription", "Rustify").set("ProductVersion", &version).set("FileVersion", &version).set_manifest(MANIFEST).compile().expect("the icon");
}
