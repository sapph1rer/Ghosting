
impl Profile { pub fn demo(name: &str, jpg: &[u8]) -> Self { Profile { name: name.into(), photo: b64(jpg) } } }
