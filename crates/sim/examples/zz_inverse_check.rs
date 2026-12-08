//! Scratch: the rewritten engine inverse against its previous form.
type Mat = [f32; 16];
fn d(x: f32) -> f64 {
    f64::from(x)
}
include!(
    "/tmp/claude-1000/-home-rugaliz91-git-FF-X-project/41394c65-6e92-4e12-af15-a5c9743c0711/scratchpad/old_inv.rs"
);
fn main() {
    let mut seed = 12345u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 400.0
    };
    let mut differ = 0;
    for _ in 0..20000 {
        let m: Mat = std::array::from_fn(|_| next());
        let a = aerugo_sim::chr::elements::vu0_inverse(&m);
        let b = old_inverse(&m);
        if a.iter().zip(&b).any(|(x, y)| x.to_bits() != y.to_bits()) {
            differ += 1;
        }
    }
    println!("matrices whose inverse differs bit-wise: {differ} of 20000");
}
