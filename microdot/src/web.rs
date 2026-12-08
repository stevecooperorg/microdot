use axum::{http::{header, Request, StatusCode}, middleware::{self, Next}, response::Response, Router};
use std::net::SocketAddr;
use std::path::Path;
use tower_http::services::ServeFile;
use askama::Template;
use axum::extract::ws::{WebSocket, WebSocketUpgrade, Message};
use axum::routing::get;
use std::sync::{Arc, Mutex};
use futures::{StreamExt, SinkExt};
use tokio::sync::mpsc::UnboundedReceiver;

#[derive(Template)]
#[template(path = "image_page.html")]
struct ImagePage {
    image_title: String,
    image_url: String,
}

impl ImagePage {
    pub fn new(image_title: impl Into<String>, image_url: impl Into<String>) -> Self {
        Self {
            image_title: image_title.into(),
            image_url: image_url.into(),
        }
    }
}

// Shared state for websocket clients
pub type Clients = Arc<Mutex<Vec<tokio::sync::mpsc::UnboundedSender<Message>>>>;

pub async fn run_web_server(
    port: u16,
    svg_path: &Path,
    html_path: &Path,
    json_path: &Path,
    mut reload_rx: UnboundedReceiver<()>,
) -> Result<(), anyhow::Error> {
    let svg_path = svg_path.to_path_buf();
    let json_path = json_path.to_path_buf();
    let html_path = html_path.to_path_buf();
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    
    eprintln!("Serving on http://localhost:{}", port);
    eprintln!("  http://localhost:{}/ serves the graph page", port);
    eprintln!("  http://localhost:{}/svg serves {}", port, svg_path.display());
    eprintln!("  http://localhost:{}/html serves the same page ({})", port, html_path.display());
    eprintln!("  http://localhost:{}/json serves {}", port, json_path.display());
    eprintln!("  http://localhost:{}/ws - WebSocket endpoint for hot reloading", port);

    let clients: Clients = Arc::new(Mutex::new(Vec::new()));

    let ws_clients = clients.clone();
    let ws_handler = get(move |ws: WebSocketUpgrade| {
        let ws_clients = ws_clients.clone();
        async move {
            ws.on_upgrade(move |socket| handle_socket(socket, ws_clients))
        }
    });

    let app = Router::new()
        .nest_service("/svg", ServeFile::new(svg_path))
        .nest_service("/json", ServeFile::new(json_path))
        .route("/", get(graph_page))
        .route("/html", get(graph_page))
        .route("/ws", ws_handler)
        .layer(middleware::from_fn(fresh_graph_response))
        .with_state(clients.clone())
        .fallback(|| async { (StatusCode::NOT_FOUND, "Not Found") });

    // Spawn a task to listen for reload events and broadcast to clients
    let clients_for_reload = clients.clone();
    tokio::spawn(async move {
        while reload_rx.recv().await.is_some() {
            broadcast_reload(&clients_for_reload);
        }
    });

    axum_server::bind(addr)
        .serve(app.into_make_service())
        .await
        .map_err(|e| e.into())
}

// Live diagrams may change several times within one filesystem timestamp.
async fn fresh_graph_response(mut request: Request<axum::body::Body>, next: Next) -> Response {
    let is_graph = request.uri().path() == "/svg";
    if is_graph {
        request.headers_mut().remove(header::IF_NONE_MATCH);
        request.headers_mut().remove(header::IF_MODIFIED_SINCE);
    }
    let mut response = next.run(request).await;
    if is_graph {
        response.headers_mut().insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    }
    response
}

async fn graph_page() -> impl axum::response::IntoResponse {
    let html = ImagePage::new("Microdot", "/svg");
    html.render().map(|html_content| {
        ([(axum::http::header::CONTENT_TYPE, "text/html")], html_content)
    })
        .map(|html_content| (StatusCode::OK, html_content))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn handle_socket(socket: WebSocket, clients: Clients) {
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    // Add this sender to the list
    {
        let mut clients = clients.lock().unwrap();
        clients.push(tx);
    }

    // Forward messages from server to client
    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let _ = sender.send(msg).await;
        }
    });

    // Handle incoming messages from client (currently just ignore them)
    let recv_task = tokio::spawn(async move {
        while let Some(Ok(_msg)) = receiver.next().await {
            // Ignore client messages for now
        }
    });

    let _ = tokio::join!(send_task, recv_task);
}

/// Broadcast a reload message to all websocket clients
pub fn broadcast_reload(clients: &Clients) {
    let clients = clients.lock().unwrap();
    for tx in clients.iter() {
        let _ = tx.send(Message::Text("reload-svg".to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::connect_async;
    use futures::StreamExt;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_websocket_communication() {
        // Create temporary directory for test files
        let temp_dir = tempdir().unwrap();
        let svg_path = temp_dir.path().join("test.svg");
        let html_path = temp_dir.path().join("test.html");
        let json_path = temp_dir.path().join("test.json");

        // Create some test content
        std::fs::write(&svg_path, "<svg>test</svg>").unwrap();
        std::fs::write(&html_path, "<html>test</html>").unwrap();
        std::fs::write(&json_path, r#"{"test": "data"}"#).unwrap();

        // Create reload channel
        let (reload_tx, reload_rx) = tokio::sync::mpsc::unbounded_channel();

        // Start web server on a fixed port for testing
        let port = 8081;
        let server_handle = tokio::spawn(async move {
            run_web_server(port, &svg_path, &html_path, &json_path, reload_rx).await
        });

        // Give server time to start
        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;

        // Connect WebSocket client
        let ws_url = format!("ws://localhost:{}/ws", port);
        let (ws_stream, _) = connect_async(ws_url).await.expect("Failed to connect");
        let (_, mut read) = ws_stream.split();

        // Wait a bit for connection to stabilize
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

        // Send a reload message through the channel
        let _ = reload_tx.send(());

        // Wait for the message to be received
        let message = tokio::time::timeout(
            tokio::time::Duration::from_secs(5),
            read.next()
        ).await.expect("Timeout waiting for message");

        // Verify the message
        if let Some(Ok(message)) = message {
            assert_eq!(message.to_text().unwrap(), "reload-svg");
        } else {
            panic!("Expected message, got: {:?}", message);
        }

        // Clean up
        server_handle.abort();
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }

    #[tokio::test]
    async fn test_static_file_serving() {
        // Create temporary directory for test files
        let temp_dir = tempdir().unwrap();
        let svg_path = temp_dir.path().join("test.svg");
        let html_path = temp_dir.path().join("test.html");
        let json_path = temp_dir.path().join("test.json");

        // Create some test content
        let svg_content = "<svg>test</svg>";
        let json_content = r#"{"test": "data"}"#;
        std::fs::write(&svg_path, svg_content).unwrap();
        std::fs::write(&html_path, "<html>test</html>").unwrap();
        std::fs::write(&json_path, json_content).unwrap();

        // Create reload channel
        let (_, reload_rx) = tokio::sync::mpsc::unbounded_channel();

        // Start web server
        let port = 8082;
        let server_handle = tokio::spawn(async move {
            run_web_server(port, &svg_path, &html_path, &json_path, reload_rx).await
        });

        // Give server time to start
        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;

        // Test that static files are served correctly
        let svg_response = reqwest::get(&format!("http://localhost:{}/svg", port))
            .await
            .expect("Failed to fetch SVG");
        assert_eq!(svg_response.status(), 200);
        let svg_text = svg_response.text().await.unwrap();
        assert_eq!(svg_text, svg_content);

        let client = reqwest::Client::new();
        let first = client.get(format!("http://localhost:{}/svg", port)).send().await.unwrap();
        assert_eq!(first.headers()[header::CACHE_CONTROL], "no-store");
        let etag = first.headers().get(header::ETAG).cloned();
        std::fs::write(temp_dir.path().join("test.svg"), "<svg>new!</svg>").unwrap();
        let mut request = client.get(format!("http://localhost:{}/svg", port))
            .header(header::IF_MODIFIED_SINCE, "Wed, 01 Jan 2099 00:00:00 GMT");
        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        let fresh = request.send().await.unwrap();
        assert_eq!(fresh.status(), StatusCode::OK);
        assert_eq!(fresh.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(fresh.text().await.unwrap(), "<svg>new!</svg>");

        let json_response = reqwest::get(&format!("http://localhost:{}/json", port))
            .await
            .expect("Failed to fetch JSON");
        assert_eq!(json_response.status(), 200);
        let json_text = json_response.text().await.unwrap();
        assert_eq!(json_text, json_content);

        let root_response = reqwest::get(&format!("http://localhost:{}/", port))
            .await
            .expect("Failed to fetch root");
        assert_eq!(root_response.status(), 200);
        let root_text = root_response.text().await.unwrap();

        let html_response = reqwest::get(&format!("http://localhost:{}/html", port))
            .await
            .expect("Failed to fetch HTML page");
        assert_eq!(html_response.status(), 200);
        let html_text = html_response.text().await.unwrap();
        assert_eq!(root_text, html_text);
        assert!(root_text.contains("/svg"));

        // Clean up
        server_handle.abort();
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }
}
