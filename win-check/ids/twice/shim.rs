
#[cfg(test)]
pub(super) fn left_over_from(_: &str, _: &str) -> LeftOver {
    LeftOver::default()
}
#[cfg(test)]
pub(super) fn noted_pins(_: &mut crate::adapters::AdapterMemory) -> usize {
    0
}
