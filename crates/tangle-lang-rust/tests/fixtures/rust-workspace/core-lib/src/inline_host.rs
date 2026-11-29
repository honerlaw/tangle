pub mod inner {
    pub mod deep;
}

pub fn host() {
    inner::deep::deep();
}
