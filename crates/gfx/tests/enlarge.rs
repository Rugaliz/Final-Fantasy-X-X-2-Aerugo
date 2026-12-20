//! Textures enlarged on the graphics card. Skips (with a note) without a usable Vulkan device.

use aerugo_gfx::enlarge::Enlarger;
use aerugo_gfx::{Context, ContextOptions, TexFormat, Texture, TextureDesc, validation_error_count};

/// A slanted bar on grey, its edges smoothed, at a size (sides of one): the truth an enlargement can be held against.
fn bar(size: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let (u, v) = ((x as f32 + 0.5) / size as f32 - 0.5, (y as f32 + 0.5) / size as f32 - 0.5);
            let d = (u * 0.342 + v * 0.94).abs() - 0.2;
            // One texel of a 64 texture wide, whatever the size.
            let k = (0.5 - d * 64.0).clamp(0.0, 1.0);
            let c = (40.0 + 180.0 * k) as u8;
            out.extend([c, c / 2, 255 - c, c]);
        }
    }
    out
}

/// The plain enlargement (what the sampler does between texels).
fn bilinear(a: &[u8], size: i32) -> Vec<u8> {
    let at = |x: i32, y: i32, c: usize| {
        f32::from(a[((y.clamp(0, size - 1) * size + x.clamp(0, size - 1)) * 4) as usize + c])
    };
    let mut out = Vec::new();
    for y in 0..size * 2 {
        for x in 0..size * 2 {
            let (u, v) = ((x as f32 + 0.5) / 2.0 - 0.5, (y as f32 + 0.5) / 2.0 - 0.5);
            let (i, j) = (u.floor() as i32, v.floor() as i32);
            let (f, g) = (u - i as f32, v - j as f32);
            for c in 0..4 {
                let top = at(i, j, c) * (1.0 - f) + at(i + 1, j, c) * f;
                let low = at(i, j + 1, c) * (1.0 - f) + at(i + 1, j + 1, c) * f;
                out.push((top * (1.0 - g) + low * g).round() as u8);
            }
        }
    }
    out
}

fn off(a: &[u8], b: &[u8]) -> f64 {
    let sum: f64 = a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2)).sum();
    (sum / a.len() as f64).sqrt()
}

#[test]
fn an_edge_is_followed_and_the_texture_itself_stays() {
    let ctx = match Context::new_headless(&ContextOptions {
        validation: true,
        preferred_gpu: None,
        deep_colour: false,
    }) {
        Ok(ctx) => ctx,
        Err(e) => {
            eprintln!("skipping: no usable Vulkan device ({e:#})");
            return;
        }
    };
    let mut enlarger = Enlarger::new(&ctx).expect("the enlarger");
    let small = bar(64);
    let level_1: Vec<u8> = small.chunks_exact(4).take(32 * 32).flatten().copied().collect();
    let desc = TextureDesc {
        format: TexFormat::Rgba8,
        width: 64,
        height: 64,
        levels: 2,
        layers: 1,
        cube: false,
        data: vec![&small, &level_1],
        name: "bar",
    };
    let source = Texture::create(&ctx, &desc).expect("the source");
    let mut big = enlarger.enlarged(&ctx, source, 2, "bar").expect("enlarged");
    assert_eq!((big.width, big.height, big.levels), (256, 256, 4));
    // Its own levels are beneath, as they were.
    assert_eq!(big.read_level(&ctx, 2).unwrap(), small);
    assert_eq!(big.read_level(&ctx, 3).unwrap(), level_1);
    let (twice, truth, plain) = (big.read_level(&ctx, 1).unwrap(), bar(128), bilinear(&small, 64));
    let (ours, theirs) = (off(&twice, &truth), off(&plain, &truth));
    eprintln!("off the truth at twice the size: {ours:.2}, a plain enlargement {theirs:.2}");
    assert!(ours < theirs * 0.8, "{ours} against {theirs}");
    let four = off(&big.read_level(&ctx, 0).unwrap(), &bar(256));
    let plain_four = off(&bilinear(&plain, 128), &bar(256));
    eprintln!("at four times: {four:.2}, plain {plain_four:.2}");
    assert!(four < plain_four * 0.8, "{four} against {plain_four}");
    // SAFETY: every use has been waited for.
    unsafe {
        big.destroy(&ctx);
        enlarger.destroy(&ctx);
    }
    assert_eq!(validation_error_count(), 0);
}
