use std::{
    fs::{self}, // , File, Metadata
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    // time::{SystemTime, UNIX_EPOCH},
};

struct Config {
    port: u16,
    root_dir: PathBuf,
}

impl Config {
    fn load() -> Self {
        let config_str = fs::read_to_string("./assets/config.toml")
            .unwrap_or_else(|_| String::from("[server]\nport = 0\nroot_dir = \"./\""));

        let port = config_str
            .lines()
            .find(|l| l.trim().starts_with("port ="))
            .and_then(|l| l.split('=').nth(1))
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);

        let root_dir = config_str
            .lines()
            .find(|l| l.trim().starts_with("root_dir ="))
            .and_then(|l| l.split('=').nth(1))
            .map(|s| s.trim().trim_matches('"').trim())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("./"));

        Self { port, root_dir }
    }
}

use crate::corn_chat_text::log_str;

const WEB_LOG_DIR: &str = "./runtime/web/";

/// 将百分号编码的字符串解码
fn url_decode(encoded: &str) -> String {
    let mut result = Vec::new();
    let mut chars = encoded.chars();

    while let Some(c) = chars.next() {
        match c {
            '%' => {
                // 读取接下来的两个十六进制字符
                let hex1 = chars.next();
                let hex2 = chars.next();

                match (hex1, hex2) {
                    (Some(h1), Some(h2)) => {
                        let hex_str = format!("{}{}", h1, h2);
                        match u8::from_str_radix(&hex_str, 16) {
                            Ok(byte) => result.push(byte),
                            Err(_) => {
                                // 如果不是有效的十六进制，原样保留
                                result.extend_from_slice(&[b'%', h1 as u8, h2 as u8]);
                            }
                        }
                    }
                    _ => {
                        // 如果没有足够的字符，原样保留 %
                        result.push(b'%');
                        if let Some(h1) = hex1 {
                            result.push(h1 as u8);
                        }
                        if let Some(h2) = hex2 {
                            result.push(h2 as u8);
                        }
                    }
                }
            }
            '+' => result.push(b' '), // 在查询字符串中，+ 通常表示空格
            c => result.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }

    // 尝试将字节转换为字符串
    String::from_utf8_lossy(&result).to_string()
}

/// 安全地规范化路径，防止路径穿越
fn normalize_path(path_str: &str) -> String {
    use std::path::Component;

    let path = std::path::Path::new(path_str);
    let mut normalized = std::path::PathBuf::new();

    for component in path.components() {
        match component {
            Component::Normal(c) => normalized.push(c),
            Component::ParentDir => { /* 忽略上级目录 */ }
            _ => {} // 忽略其他组件
        }
    }

    normalized.to_string_lossy().replace('\\', "/")
}

/// Start the file web server.
///
/// # Examples
///
///
/// ```
/// use corn::start_web_server;
///
/// fn main() {
///     println!("Hello, world!");
///     start_web_server()
/// }
/// ```
pub fn start_web_server() {
    let config = Config::load();
    fs::create_dir_all(&config.root_dir).unwrap();

    let local_ip = get_local_ip();
    let listener = TcpListener::bind((local_ip.clone(), config.port)).unwrap();
    let port = listener.local_addr().unwrap().port();

    let log_msg = format!(
        "[Web Server] http://{}:{}\n[Web Dir]: {:?}\n",
        local_ip, port, config.root_dir
    );
    log_str(WEB_LOG_DIR, &log_msg);

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let root_dir = config.root_dir.clone();
                std::thread::spawn(move || handle_connection(stream, root_dir));
            }
            Err(e) => eprintln!("connect failed: {}", e),
        }
    }
}

fn get_local_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            Ok(s.local_addr()?.ip().to_string())
        })
        .unwrap_or_else(|_| "0.0.0.0".into())
}

fn handle_connection(mut stream: TcpStream, root_dir: PathBuf) {
    let mut buffer = [0; 1024];
    let bytes_read = stream.read(&mut buffer).unwrap_or(0);
    let request = String::from_utf8_lossy(&buffer[..bytes_read]);

    let path = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");

    // 解码整个路径
    let decoded_path = url_decode(path);

    match decoded_path.as_str() {
        "/" => serve_directory_listing(&mut stream, &root_dir, ""),
        p if p.starts_with("/browse/") => {
            let requested_path = &p[8..];
            let normalized_path = normalize_path(&url_decode(requested_path)); // 同时进行 URL 解码和路径规范化
            serve_directory_listing(&mut stream, &root_dir, &normalized_path);
        }
        p if p.starts_with("/download/") => {
            let requested_path = &p[10..];
            let normalized_path = normalize_path(&url_decode(requested_path)); // 同时进行 URL 解码和路径规范化
            serve_file(&mut stream, &root_dir, &normalized_path);
        }
        _ => not_found(&mut stream),
    }
}

fn serve_directory_listing(stream: &mut TcpStream, root_dir: &Path, relative_path: &str) {
    let current_path = root_dir.join(relative_path);
    let entries = match fs::read_dir(&current_path) {
        Ok(e) => e,
        Err(_) => return not_found(stream),
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let metadata = entry.metadata().unwrap();

        if metadata.is_dir() {
            let full_relative_path = if relative_path.is_empty() {
                name.clone()
            } else {
                format!("{}/{}", relative_path.trim_end_matches('/'), name)
            };

            dirs.push(format!(
                "<li><a href='/browse/{}/' class='dir'>📁 {}/</a></li>",
                full_relative_path, name
            ));
        } else {
            let full_relative_path = if relative_path.is_empty() {
                name.clone()
            } else {
                format!("{}/{}", relative_path.trim_end_matches('/'), name)
            };

            files.push(format!(
                "<li><a href='/download/{}' class='file'>📄 {}</a> ({} bytes)</li>",
                full_relative_path,
                name,
                metadata.len()
            ));
        }
    }

    let breadcrumbs = generate_breadcrumbs(relative_path);
    let html = format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <meta charset="UTF-8">
    <title>File List - {}</title>
    <style>
        body {{ font-family: Arial, sans-serif; margin: 20px; }}
        .breadcrumbs {{ margin-bottom: 20px; }}
        ul {{ list-style: none; padding: 0; }}
        li {{ padding: 8px; border-bottom: 1px solid #eee; }}
        a {{ color: #0066cc; text-decoration: none; }}
        a:hover {{ text-decoration: underline; }}
        .dir {{ color: #009933; }}
        .file {{ color: #0066cc; }}
    </style>
</head>
<body>
    <h1>File List</h1>
    <div class="breadcrumbs">{}</div>
    <ul>
        {}
        {}
    </ul>
</body>
</html>"#,
        relative_path,
        breadcrumbs,
        dirs.join("\n"),
        files.join("\n")
    );

    send_response(stream, "200 OK", &html);
}

fn generate_breadcrumbs(relative_path: &str) -> String {
    let parts = relative_path
        .split('/')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>();
    let mut crumbs = vec!["<a href='/'>root dir</a>".to_string()];
    let mut current_path = String::new();

    for (i, part) in parts.iter().enumerate() {
        current_path.push_str(part);
        current_path.push('/');
        if i < parts.len() - 1 {
            crumbs.push(format!("<a href='/browse/{}'>{}</a>", current_path, part));
        } else {
            crumbs.push(part.to_string());
        }
    }

    crumbs.join(" / ")
}

fn serve_file(stream: &mut TcpStream, root_dir: &Path, file_path: &str) {
    // 使用 join 来安全地构建路径
    let path = root_dir.join(file_path);

    // 确保路径在允许的根目录内（防止路径穿越）
    if !path.starts_with(root_dir) {
        return not_found(stream);
    }

    if !path.exists() {
        eprintln!("File does not exist: {:?}", path); // 添加调试日志
        return not_found(stream);
    }

    let filename = path.file_name().unwrap().to_string_lossy();
    let content = match fs::read(&path) {
        Ok(data) => data,
        Err(e) => {
            eprintln!("Failed to read file {:?}: {}", path, e);
            return send_response(stream, "500 Internal Server Error", "Unable to read file");
        }
    };

    // 设置正确的 Content-Type，对于 txt 文件可以设置为文本类型
    let content_type = if file_path.ends_with(".txt") {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    };

    let response = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Disposition: attachment; filename=\"{}\"\r\n\
         Content-Type: {}\r\n\
         Content-Length: {}\r\n\r\n",
        filename,
        content_type,
        content.len()
    );

    let peer_addr = stream.peer_addr().unwrap();

    if stream.write_all(response.as_bytes()).is_ok() && stream.write_all(&content).is_ok() {
        let log_msg = format!("[File sent][{:?}] {}\n", peer_addr, filename);
        log_str(WEB_LOG_DIR, &log_msg);
    }
}

fn not_found(stream: &mut TcpStream) {
    send_response(stream, "404 Not Found", "Page not found");
}

fn send_response(stream: &mut TcpStream, status: &str, content: &str) {
    let response = format!(
        "HTTP/1.1 {}\r\nContent-Length: {}\r\n\r\n{}",
        status,
        content.len(),
        content
    );
    stream.write_all(response.as_bytes()).unwrap();
}
