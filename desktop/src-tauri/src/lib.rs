// The app's entry point, shared by the desktop binary (main.rs) and the mobile targets.
// Rust commands the frontend calls with `invoke` are registered in `generate_handler!`.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
