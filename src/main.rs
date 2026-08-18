use corn::start_chat_server;
use corn::start_chat_web;
use corn::start_web_server;
use std::thread;

fn main() {
    println!("Hello, world!");

    // Spawn threads and collect their handles
    let chat_server_handle = thread::spawn(|| {
        start_chat_server();
    });

    let chat_web_handle = thread::spawn(|| {
        start_chat_web();
    });

    let web_html_handle = thread::spawn(|| {
        corn::start_web_html();
    });

    let web_server_handle = thread::spawn(|| {
        start_web_server();
    });

    // Wait for all threads to complete
    chat_server_handle.join().unwrap();
    chat_web_handle.join().unwrap();
    web_html_handle.join().unwrap();
    web_server_handle.join().unwrap();
}
