// Windows: embed the exe icon, version info and an application manifest
// (Common Controls v6, for the system file dialogs).
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");
        res.set("ProductName", "CleanNet");
        res.set("FileDescription", "CleanNet");
        res.set("OriginalFilename", "cleannet.exe");
        res.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" />
    </dependentAssembly>
  </dependency>
</assembly>"#,
        );
        res.compile().expect("failed to embed Windows resources");
    }
    println!("cargo:rerun-if-changed=icons/icon.ico");
}
