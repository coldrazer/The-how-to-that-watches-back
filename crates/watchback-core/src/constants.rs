//! Every tunable engine and frame constant from `docs/02-architecture.md`.

pub const VERIFY_INTERVAL_MS: u64 = 2_500;
pub const CONFIRM_DELAY_MS: u64 = 700;
pub const PASS_STREAK: u32 = 2;
pub const MISTAKE_STREAK: u32 = 2;
pub const INSTANT_P: f64 = 0.95;
pub const DEFAULT_THRESHOLD: f64 = 0.75;
pub const THRESHOLD_MIN: f64 = 0.60;
pub const THRESHOLD_MAX: f64 = 0.90;
pub const WEAK_SEPARATION: f64 = 0.40;
pub const IN_VIEW_MIN: f64 = 0.40;
pub const NOT_IN_VIEW_STREAK: u32 = 3;
pub const NOT_IN_VIEW_COOLDOWN_MS: u64 = 20_000;
pub const MISTAKE_COOLDOWN_MS: u64 = 15_000;
pub const MAX_SPOKEN_PER_MISTAKE: u32 = 2;
pub const STUCK_FACTOR: u64 = 2;
pub const STUCK_MIN_MS: u64 = 30_000;
pub const SESSION_MAX_MS: u64 = 480_000;

pub const FRAME_WIDTH: u32 = 640;
pub const FRAME_HEIGHT: u32 = 360;
pub const FRAME_QUALITY: f32 = 0.7;
pub const FRAME_MAX_BYTES: usize = 48_000;
pub const LIVE_FRAME_INTERVAL_MS: u64 = 1_000;
