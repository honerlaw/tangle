pub mod alias_user;
pub mod consumer;
pub mod gen;
pub mod globs;
pub mod hop1;
pub mod hop2;
pub mod imported_root;
pub mod latin;
pub mod linked;
pub mod loopy;
pub mod loopy2;
pub mod missing_user;
pub mod shapes;
pub mod turbo;

#[path = "impls/a_impl.rs"]
/// A doc comment between the attribute and the item.
pub mod a;

#[path = "nested"]
pub mod host {
    pub mod leaf;
}

pub use crate::shapes as sh;

pub fn uses_deps() {
    custom::f();
    xx::g();
}
