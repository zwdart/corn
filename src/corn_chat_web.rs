use std::fs;
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

use crate::Conf;

pub fn start_chat_web() {
    // Bind to all interfaces and let the OS choose a dynamic port
    let config = Conf::load();
    let local_ip = get_local_ip();
    let listener = TcpListener::bind(format!("{}:{}", local_ip, config.port_ws))
        .expect("Failed to bind address");
    let local_addr = listener.local_addr().expect("Failed to get local address");
    println!(
        "[WebSocket Server] ws://{}:{}/ws",
        local_ip,
        local_addr.port()
    );

    let clients: Arc<Mutex<HashMap<usize, TcpStream>>> = Arc::new(Mutex::new(HashMap::new()));

    for (id, stream) in listener.incoming().enumerate() {
        match stream {
            Ok(stream) => {
                let clients_clone = Arc::clone(&clients);
                thread::spawn(move || {
                    handle_client(stream, clients_clone, id);
                });
            }
            Err(e) => {
                eprintln!("Error accepting connection: {}", e);
            }
        }
    }
}

fn handle_client(mut stream: TcpStream, clients: Arc<Mutex<HashMap<usize, TcpStream>>>, id: usize) {
    let client_ip = stream
        .peer_addr()
        .map_or("Unknown".to_string(), |addr| addr.ip().to_string());

    if let Err(e) = perform_websocket_handshake(&mut stream) {
        eprintln!("WebSocket handshake failed: {}", e);
        return;
    }

    clients
        .lock()
        .unwrap()
        .insert(id, stream.try_clone().unwrap());

    loop {
        // Read the frame header (first 2 bytes)
        let mut header_buffer = [0; 2];
        if let Err(e) = stream.read_exact(&mut header_buffer) {
            println!("Error reading frame header: {}", e);
            break;
        }

        // Parse the payload length
        let _fin = header_buffer[0] & 0x80 != 0;
        let _opcode = header_buffer[0] & 0x0F;
        let _mask = header_buffer[1] & 0x80 != 0;
        let mut payload_len = (header_buffer[1] & 0x7F) as usize;

        if payload_len == 126 {
            let mut len_buffer = [0; 2];
            if let Err(e) = stream.read_exact(&mut len_buffer) {
                println!("Error reading extended payload length: {}", e);
                break;
            }
            payload_len = u16::from_be_bytes(len_buffer) as usize;
        } else if payload_len == 127 {
            let mut len_buffer = [0; 8];
            if let Err(e) = stream.read_exact(&mut len_buffer) {
                println!("Error reading extended payload length: {}", e);
                break;
            }
            payload_len = u64::from_be_bytes(len_buffer) as usize;
        }

        // Read the masking key (4 bytes)
        let mut masking_key = [0; 4];
        if let Err(e) = stream.read_exact(&mut masking_key) {
            println!("Error reading masking key: {}", e);
            break;
        }

        // Read the payload
        let mut payload = vec![0; payload_len];
        if let Err(e) = stream.read_exact(&mut payload) {
            println!("Error reading payload: {}", e);
            break;
        }

        // Unmask the payload
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= masking_key[i % 4];
        }

        if let Ok(message) = String::from_utf8(payload) {
            println!("Received message: {}", message);
            let updated_message = add_ip_to_json(&message, &client_ip);
            log_message(&updated_message);
            broadcast_message(&updated_message, &clients, id);
        }
    }

    clients.lock().unwrap().remove(&id);
}

fn add_ip_to_json(json_str: &str, ip: &str) -> String {
    let mut username = String::new();
    let mut content = String::new();
    let mut timestamp = String::new();

    for part in json_str.split(',') {
        if part.contains("\"username\"") {
            username = part
                .split(':')
                .nth(1)
                .unwrap_or("")
                .trim_matches('"')
                .to_string();
        } else if part.contains("\"content\"") {
            content = extract_substring_from_colon(part);
        } else if part.contains("\"timestamp\"") {
            timestamp = extract_substring_from_colon(part).replace("\"}", "");
        }
    }

    format!(
        r#"{{"username":"{}","content":"{}","timestamp":"{}","ip":"{}"}}"#,
        username, content, timestamp, ip
    )
}

fn extract_substring_from_colon(input: &str) -> String {
    if let Some(pos) = input.find(':') {
        input[pos + 1..].to_string().trim_matches('"').to_string()
    } else {
        String::new()
    }
}

fn perform_websocket_handshake(stream: &mut TcpStream) -> io::Result<()> {
    let mut buffer = [0; 2048];
    let size = stream.read(&mut buffer)?;

    let request = String::from_utf8_lossy(&buffer[..size]);
    if !request.contains("Upgrade: websocket") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Not a WebSocket request",
        ));
    }

    let key = request
        .lines()
        .find(|line| line.starts_with("Sec-WebSocket-Key"))
        .and_then(|line| line.split(": ").nth(1))
        .ok_or(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Missing Sec-WebSocket-Key",
        ))?;

    let guid = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    let combined = format!("{}{}", key, guid);
    let accept_key = base64_encode(sha1_hash(&combined));

    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\n\r\n",
        accept_key
    );
    stream.write_all(response.as_bytes())?;
    Ok(())
}

fn sha1_hash(input: &str) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(input.as_bytes());
    hasher.finalize()
}

fn base64_encode(input: [u8; 20]) -> String {
    const BASE64_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::new();
    let mut buffer = 0;
    let mut bits_left = 0;

    for byte in input.iter() {
        buffer = (buffer << 8) | *byte as u32;
        bits_left += 8;

        while bits_left >= 6 {
            bits_left -= 6;
            let index = ((buffer >> bits_left) & 0x3F) as usize;
            output.push(BASE64_CHARS[index] as char);
        }
    }

    if bits_left > 0 {
        let index = ((buffer << (6 - bits_left)) & 0x3F) as usize;
        output.push(BASE64_CHARS[index] as char);
    }

    while !output.len().is_multiple_of(4) {
        output.push('=');
    }

    output
}

struct Sha1 {
    h0: u32,
    h1: u32,
    h2: u32,
    h3: u32,
    h4: u32,
    bytes_processed: u64,
    buffer: [u8; 64],
    buffer_len: usize,
}

impl Sha1 {
    fn new() -> Self {
        Sha1 {
            h0: 0x67452301,
            h1: 0xEFCDAB89,
            h2: 0x98BADCFE,
            h3: 0x10325476,
            h4: 0xC3D2E1F0,
            bytes_processed: 0,
            buffer: [0; 64],
            buffer_len: 0,
        }
    }

    fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.buffer[self.buffer_len] = byte;
            self.buffer_len += 1;

            if self.buffer_len == 64 {
                self.process_block();
                self.buffer_len = 0;
            }

            self.bytes_processed += 1;
        }
    }

    fn finalize(mut self) -> [u8; 20] {
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;

        while self.buffer_len != 56 {
            if self.buffer_len == 64 {
                self.process_block();
                self.buffer_len = 0;
            }
            self.buffer[self.buffer_len] = 0;
            self.buffer_len += 1;
        }

        let bit_length = self.bytes_processed * 8;
        self.buffer[56..64].copy_from_slice(&bit_length.to_be_bytes());
        self.process_block();

        let mut result = [0u8; 20];
        result[0..4].copy_from_slice(&self.h0.to_be_bytes());
        result[4..8].copy_from_slice(&self.h1.to_be_bytes());
        result[8..12].copy_from_slice(&self.h2.to_be_bytes());
        result[12..16].copy_from_slice(&self.h3.to_be_bytes());
        result[16..20].copy_from_slice(&self.h4.to_be_bytes());
        result
    }

    fn process_block(&mut self) {
        let mut words = [0u32; 80];
        for (i, word) in words.iter_mut().enumerate().take(16) {
            *word = u32::from_be_bytes([
                self.buffer[i * 4],
                self.buffer[i * 4 + 1],
                self.buffer[i * 4 + 2],
                self.buffer[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
        }

        let mut a = self.h0;
        let mut b = self.h1;
        let mut c = self.h2;
        let mut d = self.h3;
        let mut e = self.h4;

        for (i, &word) in words.iter().enumerate() {
            let (f, k) = if i < 20 {
                ((b & c) | ((!b) & d), 0x5A827999)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9EBA1)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1BBCDC)
            } else {
                (b ^ c ^ d, 0xCA62C1D6)
            };

            let temp = (a.rotate_left(5))
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        self.h0 = self.h0.wrapping_add(a);
        self.h1 = self.h1.wrapping_add(b);
        self.h2 = self.h2.wrapping_add(c);
        self.h3 = self.h3.wrapping_add(d);
        self.h4 = self.h4.wrapping_add(e);
    }
}

fn broadcast_message(
    message: &str,
    clients: &Arc<Mutex<HashMap<usize, TcpStream>>>,
    _sender_id: usize,
) {
    let clients = clients.lock().unwrap();

    for (id, mut client_stream) in clients.iter() {
        // Encode the entire message in a single frame
        let frame = encode_websocket_frame(message);

        // Send the frame to the client
        if let Err(e) = client_stream.write_all(&frame) {
            eprintln!("Error sending frame to client {}: {}", id, e);
        }
    }
}

fn encode_websocket_frame(message: &str) -> Vec<u8> {
    let payload = message.as_bytes();
    let payload_len = payload.len();

    let mut frame = Vec::new();

    // Set the opcode and FIN bit (always final frame for this implementation)
    let opcode = 0x01; // Text frame
    let fin_bit = 0x80; // Final frame
    frame.push(fin_bit | opcode);

    // Set the payload length
    if payload_len <= 125 {
        frame.push(payload_len as u8);
    } else if payload_len <= 65535 {
        frame.push(126); // Indicates extended payload length (2 bytes)
        frame.extend_from_slice(&(payload_len as u16).to_be_bytes());
    } else {
        frame.push(127); // Indicates extended payload length (8 bytes)
        frame.extend_from_slice(&(payload_len as u64).to_be_bytes());
    }

    // Add the payload
    frame.extend_from_slice(payload);
    frame
}

fn log_message(message: &str) {
    let log_file_path = "./runtime/chat";
    let _ = fs::create_dir_all(log_file_path);

    let max_log_length = 100;
    let chunks: Vec<&[u8]> = message.as_bytes().chunks(max_log_length).collect();

    if let Err(e) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(log_file_path.to_owned() + "/chat_web_log.txt")
        .and_then(|mut file| {
            for (i, chunk) in chunks.iter().enumerate() {
                let chunk_str = String::from_utf8_lossy(chunk);
                writeln!(file, "[Part {}/{}] {}", i + 1, chunks.len(), chunk_str)?;
            }
            Ok(())
        })
    {
        eprintln!("Failed to write log: {}", e);
    }
}

fn get_local_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            Ok(s.local_addr()?.ip().to_string())
        })
        .unwrap_or_else(|_| "0.0.0.0".into())
}
