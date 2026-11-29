pub mod a;
pub mod b;
pub mod facade;
pub mod inline_host;
pub mod parent;
#[path = "special/renamed.rs"]
pub mod renamed;

pub fn root_fn() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_root() {
        root_fn();
    }
}
