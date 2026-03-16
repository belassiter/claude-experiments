use wasm_bindgen::prelude::*;
use rustfft::{FftPlanner, num_complex::Complex};
use std::f32::consts::PI;

fn a_weight(f: f32) -> f32 {
    let f2 = f * f;
    let c1 = 12200.0_f32.powi(2);
    let c2 = 20.6_f32.powi(2);
    let c3 = 107.7_f32.powi(2);
    let c4 = 737.9_f32.powi(2);
    
    let num = c1 * f2 * f2;
    let den = (f2 + c2) * ((f2 + c3) * (f2 + c4)).sqrt() * (f2 + c1);
    
    // Normalize to approx 1.0 at 1kHz. 
    // Actual A-weighting standard adds 2.0 dB at 1kHz which equates to multiplying by 1.2589
    (num / den) * 1.2589
}

#[wasm_bindgen]
pub fn compute_chromagram(
    samples: &[f32],
    sample_rate: f32,
    hps_enabled: bool,
    bins_per_octave: usize,
    hps_harmonics: usize,
    hps_falloff: f32,
    spectral_gate: f32,
    gaussian_focus: f32,
    a_weighting: bool,
    peak_picking: bool,
    mag_exponent: f32,
    blackman_harris: bool,
    azp_enabled: bool,
    parabolic_interpolation: bool
) -> Vec<f32> {
    let n = samples.len();
    if n < 2 {
        return vec![0.0; bins_per_octave];
    }

    // Zero-pad the input buffer up to the next power of two
    // If Automatic Zero-Padding is enabled, force high frequency domain resolution.
    let pad_size = if azp_enabled {
        (n.next_power_of_two() * 2).max(65536)
    } else {
        n.next_power_of_two()
    };
    let mut buffer = vec![Complex { re: 0.0, im: 0.0 }; pad_size];

    for i in 0..n {
        let x = 2.0 * PI * i as f32 / (n - 1) as f32;
        let window = if blackman_harris {
            0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos()
        } else {
            0.5 * (1.0 - x.cos())
        };
        buffer[i].re = samples[i] * window;
    }

    FftPlanner::<f32>::new().plan_fft_forward(pad_size).process(&mut buffer);

    let scale = 2.0 / n as f32;
    let half = pad_size / 2;
    
    // We create a continuous 10-octave log-frequency array.
    // C0 is ~16.35 Hz. 10 octaves cover up to ~16.7 kHz.
    let num_octaves = 10;
    let total_cents = bins_per_octave * num_octaves;
    let mut log_spectrum = vec![0.0; total_cents];

    let c0_freq = 440.0 * 2.0_f32.powf(-57.0 / 12.0);
    
    // Gaussian spread config
    let scale_cents = bins_per_octave as f32 / 1200.0;
    // Apply focus multiplier to the standard deviation
    let focus = gaussian_focus.max(0.01);
    let sigma_cents = (6.0 / focus) * scale_cents; 
    let window_cents = (25.0 * scale_cents / focus).ceil() as isize;

    for k in 1..half {
        let mut f_k = k as f32;
        let mut mag = buffer[k].norm() * scale;

        let prev_mag = if k > 0 { buffer[k - 1].norm() * scale } else { 0.0 };
        let next_mag = if k < half - 1 { buffer[k + 1].norm() * scale } else { 0.0 };

        let is_peak = k > 0 && k < half - 1 && mag > prev_mag && mag >= next_mag;

        if peak_picking && !is_peak {
            continue;
        }

        if parabolic_interpolation && is_peak {
            let alpha = prev_mag.ln().max(-100.0);
            let beta = mag.ln().max(-100.0);
            let gamma = next_mag.ln().max(-100.0);

            // Using denominator for logarithmic parabolic interpolation
            let denom = alpha - 2.0 * beta + gamma;
            if denom.abs() > 1e-8 {
                let p = 0.5 * (alpha - gamma) / denom;
                if p.is_finite() && p >= -1.0 && p <= 1.0 {
                    f_k += p;
                    // Interpolate peak magnitude
                    let p_mag = beta - 0.25 * (alpha - gamma) * p;
                    mag = p_mag.exp();
                }
            }
        }

        let freq = f_k * sample_rate / pad_size as f32;
        if freq < c0_freq {
            continue;
        }

        if mag_exponent != 1.0 {
            mag = mag.powf(mag_exponent);
        }

        if a_weighting {
            mag *= a_weight(freq);
        }

        if mag <= spectral_gate || mag <= 0.0001 {
            continue; 
        }

        let octaves_above_c0 = (freq / c0_freq).log2();
        let center_float = octaves_above_c0 * bins_per_octave as f32;
        let center_idx = center_float.round() as isize;

        if center_idx < 0 || center_idx >= total_cents as isize {
            continue;
        }

        if gaussian_focus > 0.0 {
            let start_idx = (center_idx - window_cents).max(0);
            let end_idx = (center_idx + window_cents).min(total_cents as isize - 1);

            for idx in start_idx..=end_idx {
                let diff = idx as f32 - center_float;
                let weight = (- (diff * diff) / (2.0 * sigma_cents * sigma_cents)).exp();
                log_spectrum[idx as usize] += mag * weight;
            }
        } else {
            log_spectrum[center_idx as usize] += mag;
        }
    }

    let mut hps_spectrum = log_spectrum.clone();
    if hps_enabled {
        let harmonics = hps_harmonics.max(1);
        if harmonics > 1 {
            for i in 0..total_cents {
                let mut intensity = log_spectrum[i];
                if intensity > 0.0 {
                    for h in 2..=harmonics {
                        let shift = (bins_per_octave as f32 * (h as f32).log2()).round() as usize;
                        let harm_idx = i + shift;
                        if harm_idx < total_cents {
                            let val = log_spectrum[harm_idx];
                            let weight = hps_falloff.powi((h - 1) as i32);
                            
                            // To avoid sub-harmonic ghosting, we attenuate instead of multiplying.
                            // The 'weight' defines what fraction of the fundamental we expect the harmonic to be.
                            let supported_intensity = if weight > 0.0 {
                                val / weight
                            } else {
                                intensity
                            };
                            
                            if supported_intensity < intensity {
                                intensity = supported_intensity;
                            }
                        }
                    }
                    hps_spectrum[i] = intensity;
                }
            }
        }
    }

    let mut chromagram = vec![0.0; bins_per_octave];
    // Fold the 10-octave continuous representation down into 1 octave
    for i in 0..total_cents {
        let bin = i % bins_per_octave;
        chromagram[bin] = f32::max(chromagram[bin], hps_spectrum[i]);
    }
    
    chromagram
}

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

/// Converts a linear frequency spectrum into a folded chromagram (pitch class profile).
/// Optionally applies Harmonic Product Spectrum (HPS) to emphasize fundamentals.
/// `bins_per_octave` defines the resolution (e.g., 12 for semitones, 1200 for cents).
/// Index 0 corresponds to C.
#[wasm_bindgen]
pub fn get_chromagram(
    mags: &[f32],
    sample_rate: f32,
    hps_enabled: bool,
    bins_per_octave: usize
) -> Vec<f32> {
    let half = mags.len();
    let n = half * 2;
    let mut chromagram = vec![0.0; bins_per_octave];

    if half == 0 {
        return chromagram;
    }

    // Number of harmonics to multiply for HPS
    const HARMONICS: usize = 4;
    
    // We create a continuous 10-octave log-frequency array.
    // C0 is ~16.35 Hz. 10 octaves cover up to ~16.7 kHz.
    let num_octaves = 10;
    let total_cents = bins_per_octave * num_octaves;
    let mut log_spectrum = vec![0.0; total_cents];

    let c0_freq = 440.0 * 2.0_f32.powf(-57.0 / 12.0);
    
    // Gaussian spread config
    let scale = bins_per_octave as f32 / 1200.0;
    let sigma_bins = 15.0 * scale; 
    let window_bins = (45.0 * scale).ceil() as isize;

    // Splat FFT energies into the continuous array
    for k in 1..half {
        let freq = k as f32 * sample_rate / n as f32;
        if freq < c0_freq {
            continue;
        }

        let mag = mags[k];
        if mag <= 0.0 {
            continue;
        }

        let octaves_above_c0 = (freq / c0_freq).log2();
        let center_float = octaves_above_c0 * bins_per_octave as f32;
        let center_idx = center_float.round() as isize;

        if center_idx < 0 || center_idx >= total_cents as isize {
            continue;
        }

        let start_idx = (center_idx - window_bins).max(0);
        let end_idx = (center_idx + window_bins).min(total_cents as isize - 1);

        for idx in start_idx..=end_idx {
            let diff = idx as f32 - center_float;
            let weight = (- (diff * diff) / (2.0 * sigma_bins * sigma_bins)).exp();
            log_spectrum[idx as usize] += mag * weight;
        }
    }

    // Apply HPS on the continuous log-frequency spectrum (if enabled)
    let mut hps_spectrum = log_spectrum.clone();
    if hps_enabled {
        for i in 0..total_cents {
            let mut intensity = log_spectrum[i];
            if intensity > 0.0 {
                for h in 2..=HARMONICS {
                    let shift = (bins_per_octave as f32 * (h as f32).log2()).round() as usize;
                    let harm_idx = i + shift;
                    if harm_idx < total_cents {
                        let val = log_spectrum[harm_idx];
                        if val < intensity {
                            intensity = val;
                        }
                    } else {
                        // If harmonic goes out of range, assume we don't penalize
                    }
                }
                hps_spectrum[i] = intensity;
            }
        }
    }

    // Fold the 10-octave continuous representation down into 1 octave
    for i in 0..total_cents {
        let bin = i % bins_per_octave;
        chromagram[bin] = f32::max(chromagram[bin], hps_spectrum[i]);
    }

    chromagram
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn test_get_spectrum_empty() {
        let mags = get_spectrum(&[]);
        assert!(mags.is_empty());
    }

    #[test]
    fn test_get_spectrum_sine_wave() {
        let sample_rate = 44100.0;
        let freq = 440.0; // A4
        let n = 8192;
        let mut samples = vec![0.0; n];
        for i in 0..n {
            samples[i] = (2.0 * PI * freq * i as f32 / sample_rate).sin();
        }

        let mags = get_spectrum(&samples);
        assert_eq!(mags.len(), n / 2);

        // Find the peak
        let (max_bin, max_val) = mags.iter().enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();

        let bin_freq = max_bin as f32 * sample_rate / n as f32;
        
        // Expected bin frequency should be close to 440 Hz
        assert!((bin_freq - freq).abs() < (sample_rate / n as f32)); // within 1 bin
        // Magnitude should be reasonably high since it's a pure sine wave and we windowed it
        assert!(*max_val > 0.4); 
    }

    #[test]
    fn test_get_chromagram() {
        let sample_rate = 44100.0;
        let n = 8192;
        let freq = 440.0; // A4, which is 9 semitones above C. 9 * 100 = 900 cents.
        
        // Create a fake spectrum with a peak at 440 Hz
        let mut mags = vec![0.0; n / 2];
        let peak_bin = (freq * n as f32 / sample_rate).round() as usize;
        mags[peak_bin] = 1.0;

        let bins_per_octave = 1200; // 1 cent resolution
        let chromagram = crate::get_chromagram(&mags, sample_rate, false, bins_per_octave);

        assert_eq!(chromagram.len(), bins_per_octave);
        
        // A4 is 900 cents above C. Since it's exactly 440, it should peak near index 900.
        let (max_bin, max_val) = chromagram.iter().enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();

        assert!(*max_val > 0.0);
        // Should be around index 900
        assert!((max_bin as isize - 900).abs() < 10, "Peak was at {}, expected near 900", max_bin);
    }
}
