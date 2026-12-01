//! Current capacity of tracks: IPC-2152 (the fit of its figure 5-2 without
//! modifiers, conservative for every layer) and the older IPC-2221 formula
//! for outer and inner layers.
//!
//! Cross-sections are in square mils, currents in amperes and temperature
//! rises in kelvin, as in the standards.

/// Cross-section (mil²) that carries `current` at a temperature rise
/// (IPC-2152).
#[must_use]
pub fn ipc2152_area(current: f64, rise: f64) -> f64 {
    (117.555 * rise.powf(-0.913) + 1.15) * current.powf(0.84 * rise.powf(-0.108) + 1.159)
}

/// Current a cross-section (mil²) carries at a temperature rise (IPC-2152).
#[must_use]
pub fn ipc2152_current(area: f64, rise: f64) -> f64 {
    (area / (117.555 * rise.powf(-0.913) + 1.15)).powf(1.0 / (0.84 * rise.powf(-0.108) + 1.159))
}

/// Cross-section (mil²) that carries `current` at a temperature rise
/// (IPC-2221, outer or inner layer).
#[must_use]
pub fn ipc2221_area(current: f64, rise: f64, outer: bool) -> f64 {
    (current / (ipc2221_k(outer) * rise.powf(0.44))).powf(1.0 / 0.725)
}

/// Current a cross-section (mil²) carries at a temperature rise (IPC-2221).
#[must_use]
pub fn ipc2221_current(area: f64, rise: f64, outer: bool) -> f64 {
    ipc2221_k(outer) * rise.powf(0.44) * area.powf(0.725)
}

const fn ipc2221_k(outer: bool) -> f64 {
    if outer { 0.048 } else { 0.024 }
}

/// The temperature rise (K) of a cross-section (mil²) carrying `current`
/// (IPC-2152), found by bisection; at most 1000 K.
#[must_use]
pub fn ipc2152_rise(current: f64, area: f64) -> f64 {
    if current <= 0.0 {
        return 0.0;
    }
    // The area needed falls as the allowed rise grows.
    let (mut low, mut high) = (0.01_f64, 1000.0_f64);
    if ipc2152_area(current, high) > area {
        return high;
    }
    for _ in 0..60 {
        let mid = (low * high).sqrt();
        if ipc2152_area(current, mid) > area {
            low = mid;
        } else {
            high = mid;
        }
    }
    high
}

/// Nanometres in a mil.
const NM_PER_MIL: f64 = 25_400.0;

/// The track width (nm) that carries `current` within a temperature rise
/// on copper of a thickness (nm), after IPC-2152.
#[must_use]
pub fn track_width(current: f64, rise: f64, thickness: f64) -> f64 {
    ipc2152_area(current, rise) / (thickness / NM_PER_MIL) * NM_PER_MIL
}

/// The cross-section (mil²) of a track of a width and copper thickness
/// (both nm).
#[must_use]
pub fn area(width: f64, thickness: f64) -> f64 {
    (width / NM_PER_MIL) * (thickness / NM_PER_MIL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc2152_round_trips_and_matches_known_values() {
        // 1 A within 10 K on 35 µm copper needs about 0.3 mm (IPC-2152
        // figure 5-2 without modifiers).
        let width = track_width(1.0, 10.0, 35_000.0);
        assert!((280_000.0..330_000.0).contains(&width), "{width}");
        let a = area(width, 35_000.0);
        assert!((ipc2152_current(a, 10.0) - 1.0).abs() < 1e-9);
        assert!((ipc2152_rise(1.0, a) - 10.0).abs() < 1e-6);
        // A narrower track gets warmer.
        assert!(ipc2152_rise(1.0, area(150_000.0, 35_000.0)) > 20.0);
        assert!((ipc2221_current(ipc2221_area(2.0, 10.0, true), 10.0, true) - 2.0).abs() < 1e-9);
    }
}
