
#[cfg(test)]
pub fn noted_in(memory: &mut crate::adapters::AdapterMemory) -> String {
    let all = memory.slot::<AllLeftOver>("left-over-tabs");
    all.0.values().map(|left| format!("{:?}", left.was_pin)).collect()
}
