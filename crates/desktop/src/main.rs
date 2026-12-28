//! The FinStruct program: one window of its own (Tauri 2). The window's requests are answered inside the program,
//! so no address or port is open and no browser is used.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod ask;

use finstruct::{place, web::App, window::Door};
use std::sync::Arc;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const SCHEME: &str = "finstruct";
const NO_WEBVIEW: &str = "Windows needs the Microsoft Edge WebView2 Runtime to show the FinStruct window. Windows 11 has it. \
On Windows 10, install it from microsoft.com (search for WebView2 Runtime), then start FinStruct again";

fn main() {
    if let Err(e) = start() {
        ask::tell(&e);
        std::process::exit(1);
    }
}

fn start() -> Result<(), String> {
    // These would let another program steer the window or look into it.
    #[cfg(not(feature = "driven"))]
    for (name, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().to_uppercase().starts_with("WEBVIEW2_")) {
        std::env::remove_var(name);
    }
    tauri::webview_version().map_err(|_| NO_WEBVIEW)?;
    #[cfg(not(windows))]
    if let Ok(key) = std::env::var("FINSTRUCT_DB_KEY") {
        finstruct::secrets::put("database_key", &key)?;
    }
    let home = place::usual();
    find_data(&home)?;
    let db = place::open(&home)?;
    let app = App::in_window(db, home, Box::new(|| ask::folder("Choose the folder")), Box::new(ask::show));

    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol(SCHEME, |ctx, ask, reply| {
            let door = ctx.app_handle().state::<Arc<Door>>().inner().clone();
            tauri::async_runtime::spawn(async move { reply.respond(door.answer(ask).await) });
        })
        .setup(move |shell| {
            let downloads = shell.path().download_dir().or_else(|_| shell.path().home_dir())?;
            // The test on Windows drives the page and cannot answer a window of the system.
            let save: Option<finstruct::window::Save> = if cfg!(feature = "driven") { None } else { Some(Box::new(ask::save)) };
            shell.manage(Arc::new(Door::new(app, downloads, save)));
            let address = format!("{SCHEME}://localhost/").parse()?;
            let window = WebviewWindowBuilder::new(shell, "main", WebviewUrl::CustomProtocol(address));
            #[cfg(all(windows, feature = "driven"))]
            let window = window.additional_browser_args("--disable-features=msSmartScreenProtection --remote-debugging-port=9222");
            window
                .title("FinStruct 4.0")
                .inner_size(1440.0, 900.0)
                .min_inner_size(900.0, 600.0)
                .center()
                // WebView2 would keep what is typed in a store of its own, outside the encrypted data.
                .general_autofill_enabled(false)
                // Files are dropped on C2 by the page itself.
                .disable_drag_drop_handler()
                // The window shows FinStruct and nothing else.
                .on_navigation(|to| to.scheme() == SCHEME || to.host_str() == Some("finstruct.localhost"))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|e| e.to_string())
}

/// When the chosen folder does not show its data, a person connects the drive or says where the folder is now.
fn find_data(home: &std::path::Path) -> Result<(), String> {
    while place::missing(home) {
        let place = place::chosen(home);
        match ask::look_again(&place) {
            Some(true) => {}
            Some(false) => {
                if let Some(folder) = ask::folder("Where is the FinStruct data now?").filter(|f| place::holds_data(f)) {
                    // Version 3 data would be remembered and then refused at every start.
                    place::try_open(&folder)?;
                    place::remember(home, &folder)?;
                }
            }
            None => return Err("The data was not found. Nothing was changed".into()),
        }
    }
    Ok(())
}
