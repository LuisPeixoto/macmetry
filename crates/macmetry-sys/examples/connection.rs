//! Prints how this Mac is connected: `cargo run --example connection`. The output names the router and DNS servers.

fn main() {
    println!("{:#?}", macmetry_sys::connection::read().expect("the network state"));
}
