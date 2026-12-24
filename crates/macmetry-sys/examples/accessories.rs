//! Lists Thunderbolt devices and accessory batteries: `cargo run --example accessories`.

use macmetry_sys::accessories;

fn main() {
    println!("thunderbolt {:?}", accessories::thunderbolt());
    println!("batteries {:?}", accessories::batteries());
}
