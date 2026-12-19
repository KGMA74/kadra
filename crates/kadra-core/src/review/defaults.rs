use super::Limits;

impl Default for Limits {
    fn default() -> Self {
        Self {
            min_contrast: 4.5,
            large_contrast: 3.0,
            large_text_px: 96.0,
            voice_margin_db: 8.0,
            max_peak_dbtp: -1.0,
            min_text_px: 42.0,
            safe_bottom: 0.80,
            safe_right: 0.88,
            max_families: 2,
            max_accents: 2,
            static_shot_s: 3.0,
            hook_s: 1.5,
            dead_time_s: 0.6,
        }
    }
}
