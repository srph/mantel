fn main() {
    // GPUI looks for the window icon at resource id 1.
    println!("cargo:rerun-if-changed=assets/tick.rc");
    println!("cargo:rerun-if-changed=assets/tick.ico");
    embed_resource::compile("assets/tick.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
