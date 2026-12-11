//! Seconds since the program started, on desktop and in the browser (where `std::time::Instant` isn't available).

#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

#[cfg(target_arch = "wasm32")]
pub fn now() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now() / 1000.0).unwrap_or(0.0)
}

/// Today's date as days since 1970-01-01 in the player's local time zone where known (UTC on desktop).
#[cfg(not(target_arch = "wasm32"))]
pub fn today() -> i64 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    secs.div_euclid(86_400)
}

#[cfg(target_arch = "wasm32")]
pub fn today() -> i64 {
    let d = js_sys::Date::new_0();
    let local_ms = d.get_time() - d.get_timezone_offset() * 60_000.0;
    (local_ms / 86_400_000.0).floor() as i64
}
