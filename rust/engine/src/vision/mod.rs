//! Understanding pictures on this computer: where the person is, faces, hands and bodies.
//! The models are small, come with the app and run on the processor (`docs/architecture.md`).

pub mod body;
pub mod face;
pub mod gesture;
pub mod hand;
pub mod net;
pub mod person;
pub mod view;

/// Numbers between 0 and 1 from what a model says.
pub(crate) fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-60.0, 60.0)).exp())
}

/// The middles of the places a detector looks at, `(grid, how many at each place)` for each layer.
pub(crate) fn anchors(layers: &[(usize, usize)]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for &(n, each) in layers {
        for y in 0..n {
            for x in 0..n {
                let at = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                out.extend(std::iter::repeat_n(at, each));
            }
        }
    }
    out
}
