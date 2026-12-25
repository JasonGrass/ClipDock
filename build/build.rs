fn main() {
    println!("cargo:rerun-if-changed=assets/ClipDock.ico");
    println!("cargo:rerun-if-changed=assets/windows.rc");
    embed_resource::compile("assets/windows.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Windows 资源编译失败");
}
