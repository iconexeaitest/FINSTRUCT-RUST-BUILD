use std::path::PathBuf;

fn data_folder() -> PathBuf {
    if let Some(p) = std::env::var_os("FINSTRUCT_DATA") {
        return p.into();
    }
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| ".".into());
    base.join("FinStruct")
}

fn open_browser(address: &str) {
    let _ = if cfg!(windows) {
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", address]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(address).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(address).spawn()
    };
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("FinStruct could not start. {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let port: u16 = std::env::var("FINSTRUCT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(7118);
    let folder = data_folder();
    let listener =
        tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|_| format!("Port {port} is in use. FinStruct may already be running at http://127.0.0.1:{port}"))?;
    std::fs::create_dir_all(&folder).map_err(|e| format!("The folder {} could not be made: {e}", folder.display()))?;
    // There is no Credential Manager outside Windows, so a developer gives the key each time.
    #[cfg(not(windows))]
    if let Ok(key) = std::env::var("FINSTRUCT_DB_KEY") {
        finstruct::secrets::put("database_key", &key)?;
    }
    let app = finstruct::web::App::new(finstruct::db::open(&folder.join("finstruct.db"))?, port);
    let address = format!("http://127.0.0.1:{port}");
    println!("FinStruct is open at {address}\nData: {}\nClose this window to stop it.", folder.display());
    if std::env::var_os("FINSTRUCT_NO_BROWSER").is_none() {
        open_browser(&address);
    }
    axum::serve(listener, finstruct::web::router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| e.to_string())
}
