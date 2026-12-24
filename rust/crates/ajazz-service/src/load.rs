//! How busy this computer is: processor and memory use in percent.

use std::time::Duration;
use sysinfo::{System, MINIMUM_CPU_UPDATE_INTERVAL};

/// Part of `total` that `used` makes up, in whole percent. `None` when
/// the total is not known.
fn percent(used: u64, total: u64) -> Option<u8> {
    let share = used.saturating_mul(100).checked_div(total)?;
    u8::try_from(share.min(100)).ok()
}

/// Processor and memory use in percent, or `None` when this system does
/// not tell. Takes about a fifth of a second, because the processor use
/// is measured between two moments.
pub fn computer_load(wait: &dyn Fn(Duration)) -> Option<(u8, u8)> {
    let mut system = System::new().ok()?;
    system.refresh_cpu_usage();
    wait(MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    system.refresh_memory();
    // Rounded and limited to 0..=100, so the cast cannot lose anything.
    let processor = system.global_cpu_usage().round().clamp(0.0, 100.0) as u8;
    let total = system.total_memory();
    // "Available" also counts memory that is only kept for reuse.
    let used = total.saturating_sub(system.available_memory());
    Some((processor, percent(used, total)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_is_limited_and_needs_a_total() {
        assert_eq!(percent(1, 3), Some(33));
        assert_eq!(percent(5, 4), Some(100));
        assert_eq!(percent(0, 0), None);
    }

    #[test]
    fn this_computer_gives_its_load() {
        let (processor, memory) = computer_load(&std::thread::sleep).unwrap();
        assert!(processor <= 100 && (1..=100).contains(&memory));
    }
}
