fn main() {
    println!("cargo:rerun-if-changed=AndroidManifest.xml");
    println!("cargo:rerun-if-changed=build.rs");
    let manifest = std::fs::read_to_string("AndroidManifest.xml").unwrap();
    let version = manifest.split_once("android:versionName=\"").unwrap().1.split('"').next().unwrap();
    println!("cargo:rustc-env=ANDROID_VERSION={version}");
    println!("cargo:rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
}
