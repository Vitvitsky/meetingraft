//! Подавление акустической копии системного звука только на входе STT.
//! Один и тот же детектор для живых кадров и повторного прохода по записи.
const BLOCK: usize = 1600;
const DECIMATION: usize = 4;
const FRAME: usize = BLOCK / DECIMATION;
const HISTORY: usize = 1000; // 250 мс при 4 кГц
const FLOOR: f64 = 120.0;

#[derive(Default)]
pub(crate) struct EchoGuard {
    reference: Vec<f64>,
    delay: Option<usize>,
    misses: usize,
}

fn downsample(pcm: &[i16], out: &mut [f64]) {
    out.fill(0.0);
    for (sample, chunk) in out.iter_mut().zip(pcm.as_chunks::<4>().0) {
        *sample =
            (f64::from(chunk[0]) + f64::from(chunk[1]) + f64::from(chunk[2]) + f64::from(chunk[3]))
                * 0.25;
    }
}

fn power(x: &[f64]) -> f64 {
    x.iter().map(|a| a * a).sum::<f64>()
}

impl EchoGuard {
    /// Слоты привязаны к общим часам и содержат 100 мс моно PCM 16 кГц.
    pub(crate) fn filter(&mut self, mic: &mut [i16], system: &[i16]) -> bool {
        self.reference.resize(HISTORY + FRAME, 0.);
        self.reference.copy_within(FRAME.., 0);
        downsample(system, &mut self.reference[HISTORY..]);
        self.misses += 1;
        if self.misses > 5 {
            self.delay = None;
        }
        if mic.len() < BLOCK / 2 {
            return false;
        }
        let mut signal = [0.0; FRAME];
        downsample(mic, &mut signal);
        let x = &signal[..mic.len().min(BLOCK) / DECIMATION];
        let energy = power(x);
        if energy < FLOOR * FLOOR * x.len() as f64 {
            return false;
        }
        let mut sums = [0.; HISTORY + FRAME + 1];
        for (i, s) in self.reference.iter().enumerate() {
            sums[i + 1] = sums[i] + s * s;
        }
        if sums[HISTORY + FRAME] < FLOOR * FLOOR * x.len() as f64 {
            return false;
        }
        // Сравниваем и инвертированный сигнал. Громкость воспроизведения
        // и полярность микрофона не должны определять автора реплики.
        let score = |lag: usize, stride: usize| {
            let pos = HISTORY - lag;
            let y = &self.reference[pos..pos + x.len()];
            let p = sums[pos + x.len()] - sums[pos];
            if p < FLOOR * FLOOR * x.len() as f64 || energy > p * 9.0 {
                return 0.;
            }
            let mut dot = 0.;
            let mut i = 0;
            while i < x.len() {
                dot += x[i] * y[i];
                i += stride;
            }
            (dot * stride as f64).abs() / (energy * p).sqrt()
        };
        let mut best = 0.;
        let mut delay = 0;
        if let Some(last) = self.delay {
            for d in last.saturating_sub(12)..=(last + 12).min(HISTORY) {
                let c = score(d, 1);
                if c > best {
                    delay = d;
                    best = c;
                }
            }
        }
        if best < 0.45 {
            let mut rough = 0.;
            let mut candidate = 0;
            for d in 0..=HISTORY {
                let c = score(d, 4);
                if c > rough {
                    rough = c;
                    candidate = d;
                }
            }
            let c = score(candidate, 1);
            if c > best {
                delay = candidate;
                best = c;
            }
        }
        let tracked = self.delay.is_some_and(|last| last.abs_diff(delay) <= 12);
        if best < if tracked { 0.32 } else { 0.48 } {
            return false;
        }
        if best >= 0.48 {
            self.delay = Some(delay);
        }
        self.misses = 0;

        // Не глушим весь кадр при перебивании. Сохраняем участки,
        // где у микрофона есть собственный сильный сигнал.
        let reference = &self.reference[HISTORY - delay..];
        let mut suppressed = 0;
        for (i, chunk) in mic.chunks_mut(320).enumerate() {
            let start = i * 80;
            let end = (start + chunk.len() / 4).min(x.len());
            if end <= start {
                continue;
            }
            let a = &x[start..end];
            let b = &reference[start..end];
            let (m, s) = (power(a), power(b));
            let dot = a.iter().zip(b).map(|(u, v)| u * v).sum::<f64>();
            if m > 9. * s || (m > 1.5 * s && dot.abs() < 0.22 * (m * s).sqrt()) {
                continue;
            }
            chunk.fill(0);
            suppressed += chunk.len();
        }
        suppressed * 2 >= mic.len()
    }
}

/// Фильтруется только рабочая копия микрофона. Сдвиг старта сохраняется,
/// пропуски на концах не растягивают и не укорачивают дорожки.
pub fn suppress_echo(
    mic: &mut [i16],
    mic_ms: u64,
    system: &[i16],
    system_ms: u64,
    mut cancelled: impl FnMut() -> bool,
) -> bool {
    let mut guard = EchoGuard::default();
    let mut reference = [0i16; BLOCK];
    let offset = (i128::from(mic_ms) - i128::from(system_ms)) * 16;
    for (i, chunk) in mic.chunks_mut(BLOCK).enumerate() {
        if cancelled() {
            return false;
        }
        let start = offset + (i * BLOCK) as i128;
        if start + BLOCK as i128 <= 0 {
            continue;
        }
        if start >= system.len() as i128 + 4000 {
            break;
        }
        reference.fill(0);
        let left = start.max(0) as usize;
        let right = ((start + BLOCK as i128) as usize).min(system.len());
        if right > left {
            let j = (-start).max(0) as usize;
            reference[j..j + right - left].copy_from_slice(&system[left..right]);
        }
        guard.filter(chunk, &reference);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChannelMixer;
    use domain::AudioChannel;

    fn noise(mut seed: u32, n: usize) -> Vec<i16> {
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed as i32 >> 19) as i16
            })
            .collect()
    }

    #[test]
    fn inverted_echo_with_different_starts_preserves_local_intro() {
        let system = noise(9, BLOCK * 8);
        let intro = noise(11, (1807 + 50 - 60) * 16);
        let mut mic = intro.clone();
        mic.extend(system.iter().map(|x| -x / 2));
        assert!(suppress_echo(&mut mic, 60, &system, 1807, || false));
        assert_eq!(&mic[..intro.len()], &intro);
        assert!(mic[intro.len() + BLOCK..].iter().all(|&x| x == 0));
    }

    #[test]
    fn independent_sources_and_cancellation() {
        let system = noise(8, BLOCK * 10);
        let mut mic = noise(4, system.len());
        let original = mic.clone();
        assert!(suppress_echo(&mut mic, 0, &system, 0, || false));
        assert_eq!(mic, original);
        assert!(!suppress_echo(&mut mic, 0, &original, 0, || true));
        assert_eq!(mic, original);
    }

    #[test]
    fn local_interruption_survives_echo() {
        let system = noise(9, BLOCK);
        let mut mic = system.clone();
        mic[640..960].fill(3600);
        let mut guard = EchoGuard::default();
        assert!(guard.filter(&mut mic, &system));
        assert_eq!(&mic[640..960], &[3600; 320]);
        assert_eq!(&mic[..640], &[0; 640]);
    }

    #[test]
    fn timed_slots_join_offsets_without_losing_tail() {
        let mut mixer = ChannelMixer::new();
        mixer.set_system_expected(true);
        let system = noise(7, BLOCK * 4);
        for (i, chunk) in system.as_chunks::<BLOCK>().0.iter().enumerate() {
            mixer.push_timed(AudioChannel::System, chunk, 7 + i as u64 * 100);
            mixer.push_timed(AudioChannel::Mic, chunk, 57 + i as u64 * 100);
            let frames = mixer.drain();
            assert_eq!(frames.len(), 1);
            assert_eq!(frames[0].dominant, AudioChannel::System);
        }
        let tail = mixer.flush();
        assert_eq!(tail[0].pcm.len(), 57 * 16);
        assert_eq!(mixer.late_chunks(), 0);
        mixer.reset();
        mixer.set_system_expected(false);
        mixer.push_timed(AudioChannel::Mic, &system[BLOCK * 3..], 0);
        let fresh = mixer.drain();
        assert_eq!(fresh[0].dominant, AudioChannel::Mic);
        assert!(fresh[0].pcm.iter().any(|&v| v != 0));
    }

    #[test]
    fn follows_changing_delay_and_leaves_silence_alone() {
        let system = noise(21, BLOCK * 8);
        let mut guard = EchoGuard::default();
        for (i, chunk) in system.as_chunks::<BLOCK>().0.iter().enumerate() {
            let delay = if i < 4 { 46 * 16 } else { 70 * 16 };
            let mut mic = [0; BLOCK];
            if i != 0 {
                let start = i * BLOCK - delay;
                mic.copy_from_slice(&system[start..start + BLOCK]);
            }
            assert_eq!(guard.filter(&mut mic, chunk), i != 0);
            assert!(mic.iter().all(|&x| x == 0));
        }
    }

    #[test]
    fn dual_capture_does_not_amplify_room_noise() {
        let mut mixer = ChannelMixer::new();
        mixer.set_system_expected(true);
        for i in 0..10 {
            mixer.push_timed(AudioChannel::Mic, &[230; BLOCK], i * 100);
            mixer.push_timed(AudioChannel::System, &[0; BLOCK], i * 100);
            let frames = mixer.drain();
            assert_eq!(frames[0].pcm, [230; BLOCK]);
        }
    }
}
