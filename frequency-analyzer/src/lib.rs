use wasm_bindgen::prelude::*;
use rustfft::{FftPlanner, num_complex::Complex};
use std::f32::consts::PI;

/// Applies a Hann window and returns the one-sided magnitude spectrum
/// (bins 0 … N/2−1), normalized so a full-amplitude sine yields ≈ 1.0.
/// The frequency of bin k is:  freq = k × sample_rate / N.
#[wasm_bindgen]
pub fn get_spectrum(samples: &[f32]) -> Vec<f32> {
    let n = samples.len();
    if n < 2 {
        return vec![];
    }

    let mut buffer: Vec<Complex<f32>> = samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let window = 0.5 * (1.0 - (2.0 * PI * i as f32 / (n - 1) as f32).cos());
            Complex { re: s * window, im: 0.0 }
        })
        .collect();

    FftPlanner::<f32>::new()
        .plan_fft_forward(n)
        .process(&mut buffer);

    let scale = 2.0 / n as f32;
    buffer[0..n / 2].iter().map(|c| c.norm() * scale).collect()
}

/// Finds the fundamental frequency (pitch) from a one-sided magnitude spectrum
/// using the Harmonic Product Spectrum (HPS) method.
///
/// `mags` is the slice returned by `get_spectrum` (length = N/2).
/// The search is restricted to the musical range 16 Hz – 2048 Hz.
///
/// HPS multiplies the spectrum by progressively downsampled copies of itself.
/// Harmonics of the fundamental all reinforce at f0, so the product peaks there
/// even when the fundamental is weaker than its overtones.
#[wasm_bindgen]
pub fn find_fundamental(mags: &[f32], sample_rate: f32) -> f32 {
    const HARMONICS: usize = 5;
    let half = mags.len();
    let n    = half * 2;

    let min_bin = ((16.0   * n as f32 / sample_rate).ceil()  as usize).max(1);
    // Constrain max_bin so every harmonic product index stays in-bounds.
    let max_bin = ((2048.0 * n as f32 / sample_rate).floor() as usize)
        .min(half / HARMONICS);

    if min_bin > max_bin {
        return 0.0;
    }

    let peak_bin = (min_bin..=max_bin)
        .map(|k| {
            let hps: f32 = (1..=HARMONICS)
                .map(|h| mags[(k * h).min(half - 1)])
                .product();
            (k, hps)
        })
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(k, _)| k)
        .unwrap_or(min_bin);

    peak_bin as f32 * sample_rate / n as f32
}
