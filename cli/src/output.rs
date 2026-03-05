pub fn print_line(message: &str) {
    println!("{message}");
}

pub fn print_error(err: &dyn std::error::Error) {
    eprintln!("Error: {err}");
}
