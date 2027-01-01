//! Writes `data/shadow.bin`, the crown shadow of the default teeth, which `CrownShadow` reads in place of working it
//! out: `cargo run -p frg-mouth --release --example bake_shadow -- crates/frg-mouth/data/shadow.bin`. Run it again when
//! the crowns, their placing or the shadow change; until then the changed teeth are worked out as they are met.

use frg_mouth::{CrownShadow, Dentition, ShadowParams, TeethParams};

fn main() -> Result<(), String> {
    let out = std::env::args().nth(1).ok_or("name the file to write")?;
    let teeth = Dentition::build(&TeethParams::default())?;
    let made = CrownShadow::worked_out(&teeth, &ShadowParams::default()).to_bytes();
    std::fs::write(&out, &made).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {} bytes", made.len());
    Ok(())
}
