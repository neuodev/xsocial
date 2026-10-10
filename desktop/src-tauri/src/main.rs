// Prevents an extra console window on Windows in release builds. Do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // `xsocial --mcp` is Claude Desktop starting the MCP bridge, not the user opening the app.
    if std::env::args().any(|arg| arg == xsocial_lib::MCP_FLAG) {
        return match xsocial_lib::run_mcp_bridge() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("xsocial --mcp: {error}");
                ExitCode::FAILURE
            }
        };
    }
    // Chrome starting the native messaging host for the Xsocial extension's side panel.
    if xsocial_lib::is_chrome_host() {
        return match xsocial_lib::run_chrome_host() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("xsocial (chrome host): {error}");
                ExitCode::FAILURE
            }
        };
    }
    xsocial_lib::run();
    ExitCode::SUCCESS
}
