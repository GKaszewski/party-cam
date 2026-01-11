use std::{env, net::SocketAddr, path::PathBuf, sync::Arc};

use axum::{
    Router,
    body::Bytes,
    extract::{Path, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use base64::Engine;

use image::{GrayImage, Luma};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
struct AppState {
    upload_dir: PathBuf,
    password: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let host = env::var("SERVER_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port = env::var("SERVER_PORT").unwrap_or_else(|_| "3000".to_string());
    let password = env::var("GALLERY_PASSWORD").expect("GALLERY_PASSWORD must be set");
    let upload_dir =
        PathBuf::from(env::var("UPLOAD_DIR").unwrap_or_else(|_| "./uploads".to_string()));

    tokio::fs::create_dir_all(&upload_dir).await?;
    let state = Arc::new(AppState {
        upload_dir,
        password,
    });

    let app = Router::new()
        .route("/upload", post(upload_handler))
        .nest("/gallery", protected_routes(state.clone()))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", host, port).parse()?;
    tracing::info!("🚀 Server running on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

fn protected_routes(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(gallery_view))
        .route("/data", get(gallery_data))
        .route("/img/{filename}", get(serve_image))
        .route_layer(middleware::from_fn_with_state(state, basic_auth))
}

async fn upload_handler(
    State(state): State<Arc<AppState>>,
    body: Bytes,
) -> Result<StatusCode, StatusCode> {
    let timestamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let filename = format!("capture_{}.png", timestamp);
    let path = state.upload_dir.join(&filename);
    let path_clone = path.clone();

    tracing::info!("Receiving upload: {} bytes", body.len());

    tokio::task::spawn_blocking(move || convert_and_save(&body, &path))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|e| {
            tracing::error!("Failed to process image: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    tracing::info!("Saved: {:?}", path_clone);
    Ok(StatusCode::OK)
}

async fn gallery_view() -> Html<&'static str> {
    Html(include_str!("gallery.html"))
}

async fn gallery_data(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let mut entries = tokio::fs::read_dir(&state.upload_dir).await.unwrap();
    let mut images = Vec::new();

    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if let Some(ext) = path.extension() {
            if ext == "png" {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    images.push(name.to_string());
                }
            }
        }
    }

    images.sort_by(|a, b| b.cmp(a));
    axum::Json(images)
}

async fn serve_image(
    State(state): State<Arc<AppState>>,
    Path(filename): Path<String>,
) -> impl IntoResponse {
    let path = state.upload_dir.join(&filename);
    match tokio::fs::read(&path).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/png")], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn basic_auth(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    // Check for "Authorization" header
    if let Some(auth_header) = req.headers().get("Authorization") {
        if let Ok(auth_str) = auth_header.to_str() {
            if auth_str.starts_with("Basic ") {
                let payload = &auth_str[6..]; // Remove "Basic "
                if let Ok(decoded) = base64::prelude::BASE64_STANDARD.decode(payload) {
                    if let Ok(cred) = String::from_utf8(decoded) {
                        if let Some((_user, pass)) = cred.split_once(':') {
                            if pass == state.password {
                                return next.run(req).await;
                            }
                        }
                    }
                }
            }
        }
    }

    // Return 401 Challenge if auth fails
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Basic realm=\"PartyCam\"")],
        "Unauthorized",
    )
        .into_response()
}

fn convert_and_save(data: &[u8], path: &PathBuf) -> anyhow::Result<()> {
    // Dimensions from ESP32 code (240x320)
    let width = 240;
    let height = 320;

    let mut img = GrayImage::new(width, height);

    // Unpack bits
    // The ESP32 code: bitmap[y * rowBytes + (x / 8)] |= (1 << (7 - (x % 8)));
    // We reverse this logic.
    let row_bytes = (width + 7) / 8;

    for y in 0..height {
        for x in 0..width {
            let byte_index = (y * row_bytes + (x / 8)) as usize;
            if byte_index < data.len() {
                let byte = data[byte_index];
                let bit = (byte >> (7 - (x % 8))) & 1;

                // 1 = Black (Heat), 0 = White
                // In PNG Gray8: 0 = Black, 255 = White.
                // So if bit is 1, we want 0 (Black).
                let pixel_val = if bit == 1 { 0 } else { 255 };
                img.put_pixel(x, y, Luma([pixel_val]));
            }
        }
    }

    img.save(path)?;
    Ok(())
}
