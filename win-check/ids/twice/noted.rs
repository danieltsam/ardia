
fn noted(m: &Mac) -> String {
    super::removed_pins::noted_in(&mut m.engine.memory.lock())
}
