use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    thread,
};
pub fn start_web_html() {
    // Specify the base directory for serving files
    let base_dir = "./statics/webchat"; // Replace with your desired directory

    // Get the local IP address
    // let config = Conf::load();
    // let local_ip = get_local_ip();
    // let listener = TcpListener::bind(format!("{}:{}", local_ip, config.port_ws)).expect("Failed to bind address");
 
    // Bind to all interfaces and let the OS choose a dynamic port
    let listener = TcpListener::bind("0.0.0.0:0").expect("Failed to bind address");
    let local_addr = listener.local_addr().expect("Failed to get local address");
    let local_ip = get_local_ip();
    println!(
        "[Html Server] http://{}:{}/webchat.html",
        local_ip, local_addr.port(),
    );

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let base_dir_clone = base_dir.to_string(); // Clone for thread safety
                thread::spawn(move || handle_connection(stream, &base_dir_clone));
            }
            Err(e) => {
                eprintln!("Error accepting connection: {}", e);
            }
        }
    }
}

fn handle_connection(mut stream: TcpStream, base_dir: &str) {
    let mut buffer = [0; 1024];
    stream.read(&mut buffer).unwrap();

    let request = String::from_utf8_lossy(&buffer[..]);
    let (status_line, content_type, contents) = match parse_request(&request, base_dir) {
        Some((file_path, mime_type)) => {
            match fs::read(file_path) {
                Ok(contents) => ("HTTP/1.1 200 OK", mime_type, contents),
                Err(_) => respond_404(),
            }
        }
        None => respond_404(),
    };

    let response = format!(
        "{}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\r\n",
        status_line,
        content_type,
        contents.len()
    );
    stream.write_all(response.as_bytes()).unwrap();
    stream.write_all(&contents).unwrap();
}

fn parse_request(request: &str, base_dir: &str) -> Option<(String, String)> {
    // Extract the requested path from the HTTP request
    let request_line = request.lines().next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");

    if method != "GET" {
        return None;
    }

    // Construct the file path
    let mut file_path = Path::new(base_dir).join(Path::new(&path[1..])); // Remove leading '/'

    // Default to index.html for directories
    if file_path.is_dir() {
        file_path = file_path.join("index.html");
    }

    // Determine MIME type
    let extension = file_path.extension()?.to_str()?;
    let mime_type = match extension {
        "html" => "text/html",
        "css" => "text/css",
        "js" => "application/javascript",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };

    Some((file_path.to_str()?.to_string(), mime_type.to_string()))
}

fn respond_404() -> (&'static str, String, Vec<u8>) {
    let status_line = "HTTP/1.1 404 NOT FOUND";
    let content_type = "text/html".to_string(); // Convert to String
    let contents = b"<h1>404 Not Found</h1>".to_vec();
    (status_line, content_type, contents)
}

fn get_local_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            Ok(s.local_addr()?.ip().to_string())
        })
        .unwrap_or_else(|_| "0.0.0.0".into())
}