use corelib::facade::Square;
use serde::Serialize;

mod cli;

fn main() {
    corelib::parent::go();
    cli::run();
    let _ = std::mem::size_of::<Square>();
    println!("{}", vec![corelib::root_fn as fn()].len());
}
