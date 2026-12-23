fn main() {
    // 为自定义命令 xm_host_msg 自动生成权限 allow-xm_host_msg（Tauri 2 capability 需要显式授权）。
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["xm_host_msg"])),
    )
    .expect("failed to run tauri-build");
}
