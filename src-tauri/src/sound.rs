//! Звук: приведение к нужной частоте и перевод в 16 бит.

/// Сводит каналы: `out_channels` равен 1 (среднее) или 2.
pub fn remix(samples: &[f32], channels: usize, out_channels: usize) -> Vec<f32> {
    if channels == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(samples.len() / channels * out_channels);
    for frame in samples.chunks_exact(channels) {
        if out_channels == 1 {
            out.push(frame.iter().sum::<f32>() / channels as f32);
        } else {
            out.push(frame[0]);
            out.push(frame[1.min(channels - 1)]);
        }
    }
    out
}

/// Линейная передискретизация, переживающая границы между кусками.
pub struct Resampler {
    step: f64,
    channels: usize,
    position: f64,
    tail: Vec<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32, channels: usize) -> Self {
        Self {
            step: f64::from(from) / f64::from(to),
            channels,
            position: 0.0,
            tail: Vec::new(),
        }
    }

    pub fn push(&mut self, samples: &[f32]) -> Vec<f32> {
        self.tail.extend_from_slice(samples);
        let frames = self.tail.len() / self.channels;
        let mut out = Vec::new();
        while (self.position as usize) + 1 < frames {
            let index = self.position as usize;
            let part = (self.position - index as f64) as f32;
            for channel in 0..self.channels {
                let a = self.tail[index * self.channels + channel];
                let b = self.tail[(index + 1) * self.channels + channel];
                out.push(a + (b - a) * part);
            }
            self.position += self.step;
        }
        // Прочитанное отбрасывается, последний кадр остаётся для следующего куска.
        let used = (self.position as usize).min(frames.saturating_sub(1));
        self.tail.drain(..used * self.channels);
        self.position -= used as f64;
        out
    }
}

pub fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_to_mono_and_stereo() {
        assert_eq!(remix(&[1.0, 0.0, 0.5, 0.5], 2, 1), [0.5, 0.5]);
        assert_eq!(remix(&[0.25, 0.75], 1, 2), [0.25, 0.25, 0.75, 0.75]);
    }

    #[test]
    fn chunked_resampling_keeps_the_length() {
        let mut resampler = Resampler::new(48_000, 16_000, 1);
        let total: usize = (0..100).map(|_| resampler.push(&[0.5; 480]).len()).sum();
        assert!((15_999..=16_000).contains(&total), "{total}");
    }
}
