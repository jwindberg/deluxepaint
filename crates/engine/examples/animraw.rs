//! Prints an ANIM's stored header: `cargo run -p dpaint-engine --example animraw FILE`
fn main() {
    let d = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let a = dpaint_engine::anim::read_anim_raw(&d).unwrap();
    let f = &a.first;
    println!("depth {} colors {} camg {:?} masking {} transparent {} ham {} ehb {}", f.depth, f.colors.len(), f.camg, f.masking, f.transparent, dpaint_engine::iff::is_ham(f), dpaint_engine::iff::is_ehb(f));
}
