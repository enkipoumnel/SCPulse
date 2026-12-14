use scpulse_core::EqSettings;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

/// Center frequencies for the 5-band EQ: Sub-Bass, Bass, Mids, Presence, Treble.
pub const EQ_BAND_FREQS: [f32; 5] = [60.0, 230.0, 910.0, 3_600.0, 14_000.0];

/// Lock-free atomic EQ parameters shared between the UI/controller thread and the real-time
/// WASAPI playback thread (0 allocations, 0 mutexes, instant <1ms response).
pub struct SharedEqParams {
    enabled: AtomicBool,
    bands_x10: [AtomicI32; 5],
    version: AtomicU64,
}

impl Default for SharedEqParams {
    fn default() -> Self {
        Self::from_settings(&EqSettings::default())
    }
}

impl SharedEqParams {
    pub fn from_settings(settings: &EqSettings) -> Self {
        let params = Self {
            enabled: AtomicBool::new(false),
            bands_x10: [
                AtomicI32::new(0),
                AtomicI32::new(0),
                AtomicI32::new(0),
                AtomicI32::new(0),
                AtomicI32::new(0),
            ],
            version: AtomicU64::new(1),
        };
        params.update(settings);
        params
    }

    pub fn update(&self, settings: &EqSettings) {
        self.enabled.store(settings.enabled, Ordering::Relaxed);
        for (slot, &db) in self.bands_x10.iter().zip(settings.bands_db.iter()) {
            let clamped = (db.clamp(-12.0, 12.0) * 10.0).round() as i32;
            slot.store(clamped, Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    #[inline]
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn snapshot(&self) -> (bool, [f32; 5]) {
        let enabled = self.enabled.load(Ordering::Relaxed);
        let mut bands = [0.0f32; 5];
        for (dst, slot) in bands.iter_mut().zip(self.bands_x10.iter()) {
            *dst = (slot.load(Ordering::Relaxed) as f32) * 0.1;
        }
        (enabled, bands)
    }
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    // Independent Direct Form II Transposed delay lines for up to 2 stereo channels
    z1: [f32; 2],
    z2: [f32; 2],
}

impl Biquad {
    const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }

    fn set_low_shelf(&mut self, sample_rate: f32, freq: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 {
            self.set_identity_coeffs();
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq / sample_rate).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * (2.0_f32).sqrt(); // S = 1 (Butterworth shelf)
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
        self.apply_normalized(b0, b1, b2, a0, a1, a2);
    }

    fn set_high_shelf(&mut self, sample_rate: f32, freq: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 {
            self.set_identity_coeffs();
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq / sample_rate).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * (2.0_f32).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
        self.apply_normalized(b0, b1, b2, a0, a1, a2);
    }

    fn set_peaking(&mut self, sample_rate: f32, freq: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 {
            self.set_identity_coeffs();
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq / sample_rate).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        self.apply_normalized(b0, b1, b2, a0, a1, a2);
    }

    fn set_identity_coeffs(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    fn apply_normalized(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv = 1.0 / a0;
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }

    #[inline]
    fn process(&mut self, x: f32, ch: usize) -> f32 {
        let c = ch & 1;
        let y = self.b0 * x + self.z1[c];
        self.z1[c] = self.b1 * x - self.a1 * y + self.z2[c];
        self.z2[c] = self.b2 * x - self.a2 * y;
        y
    }
}

/// Real-time 5-band stereo biquad filter bank with zero-overhead bypass and soft headroom limiter.
pub struct EqFilterBank {
    sample_rate: f32,
    active: bool,
    last_version: u64,
    bands: [Biquad; 5],
}

impl EqFilterBank {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000) as f32,
            active: false,
            last_version: 0,
            bands: [Biquad::identity(); 5],
        }
    }

    #[inline]
    pub fn sync_if_needed(&mut self, shared: &SharedEqParams) {
        let v = shared.version();
        if v == self.last_version {
            return;
        }
        self.last_version = v;
        let (enabled, gains) = shared.snapshot();
        let any_gain = gains.iter().any(|g| g.abs() >= 0.05);
        self.active = enabled && any_gain;
        if !self.active {
            return;
        }
        let sr = self.sample_rate;
        // Shelf corners at 85 Hz / 10 kHz so the 60 Hz and 14 kHz bands receive near-full gain
        self.bands[0].set_low_shelf(sr, 85.0, gains[0]);
        self.bands[1].set_peaking(sr, EQ_BAND_FREQS[1], 1.0, gains[1]);
        self.bands[2].set_peaking(sr, EQ_BAND_FREQS[2], 1.0, gains[2]);
        self.bands[3].set_peaking(sr, EQ_BAND_FREQS[3], 1.0, gains[3]);
        self.bands[4].set_high_shelf(sr, 10_000.0, gains[4]);
    }

    #[inline]
    pub fn process_sample(&mut self, sample: f32, channel: usize) -> f32 {
        if !self.active {
            return sample;
        }
        let mut s = sample;
        for b in &mut self.bands {
            s = b.process(s, channel);
        }
        // Soft headroom limiter prevents harsh digital clipping on +12 dB Bass Boost
        if s > 0.96 {
            0.96 + 0.04 * ((s - 0.96) / 0.04).tanh()
        } else if s < -0.96 {
            -0.96 + 0.04 * ((s + 0.96) / 0.04).tanh()
        } else {
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_returns_bit_exact_samples() {
        let shared = SharedEqParams::default();
        let mut bank = EqFilterBank::new(44_100);
        bank.sync_if_needed(&shared);
        assert_eq!(bank.process_sample(0.42, 0), 0.42);
        assert_eq!(bank.process_sample(-0.77, 1), -0.77);
    }

    #[test]
    fn bass_boost_amplifies_60hz_and_soft_limiter_clamps_peaks() {
        let shared = SharedEqParams::from_settings(&EqSettings {
            enabled: true,
            preset: "Bass Boost".into(),
            bands_db: [8.0, 0.0, 0.0, 0.0, 0.0],
        });
        let mut bank = EqFilterBank::new(44_100);
        bank.sync_if_needed(&shared);

        let mut peak_out = 0.0f32;
        for i in 0..4410 {
            let x = 0.25 * (2.0 * PI * 60.0 * (i as f32) / 44_100.0).sin();
            let y = bank.process_sample(x, 0);
            if i > 1000 {
                peak_out = peak_out.max(y.abs());
            }
        }
        assert!(peak_out > 0.45, "expected 60Hz boost, got peak {peak_out}");
        assert!(bank.process_sample(5.0, 0) <= 1.0);
        assert!(bank.process_sample(-5.0, 0) >= -1.0);
    }
}
