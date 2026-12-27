//! There is no recogniser that comes with these systems and works without a network.

pub fn is_supported() -> bool {
    false
}

pub struct Listener;

impl Listener {
    pub fn start(_: Vec<String>, _: f32, _: Option<String>, _: Box<dyn Fn(usize) + Send>) -> Self {
        Self
    }
}
