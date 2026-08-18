pub mod corn_chat_text;
pub mod corn_chat_web;
pub mod corn_config;
pub mod corn_web_files;
pub mod corn_web_html;

pub use corn_chat_text::start_chat_server;
pub use corn_chat_web::start_chat_web;
pub use corn_config::*;
pub use corn_web_files::start_web_server;
pub use corn_web_html::start_web_html;
