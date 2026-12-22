//! The development server: the same screens in a browser, for work on the program and for its tests.
//! The program for users is `crates/desktop`, which opens no address.
use finstruct::{place, web};

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("FinStruct could not start. {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let port: u16 = std::env::var("FINSTRUCT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(7118);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|_| format!("Port {port} is in use"))?;
    // There is no Credential Manager outside Windows, so a developer gives the key each time.
    #[cfg(not(windows))]
    if let Ok(key) = std::env::var("FINSTRUCT_DB_KEY") {
        finstruct::secrets::put("database_key", &key)?;
    }
    let home = place::usual();
    let app = web::App::served(place::open(&home)?, home.clone(), port);
    println!("FinStruct is open at http://127.0.0.1:{port}\nData: {}", place::chosen(&home).display());
    axum::serve(listener, web::router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| e.to_string())
}
