//! Validate supplied managed JSON without touching records or printing private material text.
fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(root) = args.next() else {
        eprintln!("Expected one managed data directory");
        std::process::exit(2)
    };
    if args.next().is_some() {
        eprintln!("Expected one managed data directory");
        std::process::exit(2);
    }
    match studyapp_window_lib::validate_managed_data(std::path::Path::new(&root)) {
        Ok((datasets, items)) => {
            println!("{{\"datasets\":{datasets},\"items\":{items},\"valid\":true}}")
        }
        Err(_) => {
            eprintln!("Managed material validation failed; no material text was logged");
            std::process::exit(1);
        }
    }
}
