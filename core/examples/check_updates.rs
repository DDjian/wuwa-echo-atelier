use echo_core::update;
fn main() {
    if !update::check_sources(
        std::path::Path::new("."),
        &update::Sources::default(),
        |s| println!("{s}"),
    ) {
        std::process::exit(1);
    }
}
