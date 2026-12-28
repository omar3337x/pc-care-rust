//! Embeds pccare.rc (app manifest + version info) into the .exe.
//! embed-resource picks the right tool: RC.EXE on the MSVC toolchain, windres on GNU.

fn main() {
    println!("cargo:rerun-if-changed=pccare.rc");
    println!("cargo:rerun-if-changed=pccare.manifest");

    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }

    embed_resource::compile("pccare.rc", embed_resource::ParamsIncludeDirs(&["."]))
        .manifest_required()
        .unwrap();
}
