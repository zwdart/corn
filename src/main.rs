use std::thread;
use corn::start_chat_server;
use corn::start_web_server;

fn main() {
    println!("Hello, world!");
    thread::spawn(||{
        start_chat_server();
    });

    // start a new thread
    let handle = thread::spawn(||{
        start_web_server();
    });
    // Waiting for the child thread to complete 
    // (If not set, the main thread may finish execution before the child thread even starts, causing the child thread's logic to never execute)
    handle.join().unwrap();
}
