//! Две расшифровки одного звука. Работает только на новом проходе,
//! до нумерации реплик. Оригиналы дорожек не изменяются.
use crate::dedup::words;
use domain::{AudioChannel, SegmentEdit, TranscriptSegment};

/// Обе дорожки записаны с частотой 16 кГц. Метки реплик уже приведены
/// ко времени встречи, ноль PCM у каждой дорожки свой.
pub fn remove_mic_echo(
    mic: &mut Vec<TranscriptSegment>,
    system: &[TranscriptSegment],
    mic_pcm: &[i16],
    system_pcm: &[i16],
    mic_start_ms: u64,
    system_start_ms: u64,
    edits: &[SegmentEdit],
) -> usize {
    if mic.is_empty() || system.is_empty() {
        return 0;
    }
    let start = mic_start_ms.max(system_start_ms);
    let aligned =
        |offset: u64| usize::try_from((start - offset).saturating_mul(16)).unwrap_or(usize::MAX);
    let Some(left) = mic_pcm.get(aligned(mic_start_ms)..) else {
        return 0;
    };
    let Some(right) = system_pcm.get(aligned(system_start_ms)..) else {
        return 0;
    };
    let len = left.len().min(right.len());
    let m = envelope(&left[..len]);
    let s = envelope(&right[..len]);
    let reference: Vec<_> = system
        .iter()
        .map(|line| (line, words(&line.text)))
        .collect();
    let before = mic.len();
    mic.retain(|line| {
        if line.start_ms < start
            || line.end_ms <= line.start_ms
            || edits.iter().any(|e| {
                e.channel == AudioChannel::Mic
                    && e.start_ms < line.end_ms
                    && e.end_ms > line.start_ms
            })
        {
            return true;
        }
        let from = ((line.start_ms - start) / 10) as usize;
        let to = ((line.end_ms - start) / 10) as usize;
        if to > m.len() {
            return true;
        }
        let tokens = words(&line.text);
        if tokens.is_empty() {
            return true;
        }
        // Границы фраз у движка гуляют. Одной микрофонной реплике
        // могут соответствовать несколько соседних системных.
        let nearby: Vec<_> = reference
            .iter()
            .filter(|(other, _)| {
                other.start_ms < line.end_ms.saturating_add(1000)
                    && other.end_ms.saturating_add(1000) > line.start_ms
            })
            .flat_map(|(_, w)| w.iter())
            .collect();
        let Some((lag, correlation)) = echo_delay(&m, &s, from, to) else {
            return true;
        };
        let exact = nearby
            .windows(tokens.len())
            .any(|part| part.iter().copied().eq(tokens.iter()));
        // Короткий ответ легко принять за одно слово из чужой фразы.
        if tokens.len() == 1
            && (correlation < 0.92
                || to - from < 50
                || !reference.iter().any(|(other, w)| {
                    *w == tokens && other.start_ms < line.end_ms && other.end_ms > line.start_ms
                }))
        {
            return true;
        }
        if !exact && (correlation < 0.85 || !near_match(&tokens, &nearby)) {
            return true;
        }
        !same_waveform(left, right, from * 160, to * 160, lag * 160)
    });
    before - mic.len()
}

// Ищем целую реплику внутри нескольких соседних фраз. Свободны
// только края системного текста. Учитываем ошибки в каждом слове микрофона.
fn near_match(local: &[String], remote: &[&String]) -> bool {
    if local.len() < 5 || remote.is_empty() {
        return false;
    }
    // Пропуск отрицания или подмена числа меняют смысл даже при
    // совпадении остальных слов. Для таких слов цена ошибки выше допуска.
    let budget = local.len() / 5;
    const NEGATIONS: &[&str] = &[
        "не", "нет", "ни", "без", "no", "not", "never", "sin", "nunca", "dont", "didnt", "wont",
        "cant", "isnt", "wasnt", "couldnt", "shouldnt", "wouldnt", "hasnt", "havent", "doesnt",
        "arent", "werent",
    ];
    let cost = |word: &str| {
        if word.chars().any(char::is_numeric) || NEGATIONS.contains(&word) {
            budget + 1
        } else {
            1
        }
    };
    let remote_cost: Vec<_> = remote.iter().map(|w| cost(w)).collect();
    let mut row = vec![0usize; remote.len() + 1];
    for word in local {
        let mut diagonal = row[0];
        let drop_cost = cost(word);
        row[0] += drop_cost;
        for (j, other) in remote.iter().enumerate() {
            let above = row[j + 1];
            let replace = if word == *other {
                0
            } else {
                drop_cost.max(remote_cost[j])
            };
            row[j + 1] = (diagonal + replace)
                .min(above + drop_cost)
                .min(row[j] + remote_cost[j]);
            diagonal = above;
        }
    }
    row.into_iter().any(|d| d <= budget)
}

// Огибающая по 10 мс устойчива к инверсии фазы и окраске динамиков.
fn envelope(pcm: &[i16]) -> Vec<f64> {
    pcm.as_chunks::<160>()
        .0
        .iter()
        .map(|frame| {
            let power = frame
                .iter()
                .map(|&x| i64::from(x) * i64::from(x))
                .sum::<i64>();
            (power as f64 / 160.).sqrt()
        })
        .collect()
}

// Задержка плавает. Проверяем локально в направлении система → микрофон.
// Тишина, постоянный фон и совпадение только по времени не подтверждают эхо.
fn echo_delay(mic: &[f64], system: &[f64], from: usize, to: usize) -> Option<(usize, f64)> {
    if to - from < 30 {
        return None;
    }
    let x = &mic[from..to];
    let n = x.len() as f64;
    let sum = x.iter().sum::<f64>();
    let vx = x.iter().map(|a| a * a).sum::<f64>() - sum * sum / n;
    if vx < n * 30. * 30. {
        return None;
    }
    (1..=25.min(from))
        .filter_map(|lag| {
            let y = &system[from - lag..to - lag];
            let sy = y.iter().sum::<f64>();
            let yy = y.iter().map(|a| a * a).sum::<f64>();
            let vy = yy - sy * sy / n;
            if yy < n * 120. * 120. || vy < n * 30. * 30. {
                return None;
            }
            let cov = x.iter().zip(y).map(|(a, b)| a * b).sum::<f64>() - sum * sy / n;
            let corr = cov / (vx * vy).sqrt();
            (corr >= 0.75).then_some((lag, corr))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

// После грубой оценки по огибающей уточняем сдвиг до сэмпла в пределах
// одного кадра. Проверяем разреженную выборку, чтобы не умножать всю
// часовую запись на число задержек. Инверсия полярности допустима.
fn same_waveform(mic: &[i16], system: &[i16], from: usize, to: usize, lag: usize) -> bool {
    let step = ((to - from) / 400).max(1);
    let x = &mic[from..to];
    let xx = x
        .iter()
        .step_by(step)
        .map(|&v| f64::from(v).powi(2))
        .sum::<f64>();
    if xx == 0. {
        return false;
    }
    (lag.saturating_sub(160).max(1)..=(lag + 160).min(from).min(4000)).any(|delay| {
        let y = &system[from - delay..to - delay];
        let mut yy = 0.;
        let mut xy = 0.;
        for (&a, &b) in x.iter().zip(y).step_by(step) {
            yy += f64::from(b).powi(2);
            xy += f64::from(a) * f64::from(b);
        }
        yy > 0. && xy.abs() >= 0.3 * (xx * yy).sqrt()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::EditOrigin;

    // Микрофон начинается раньше на 1,344 с. Сигнал меняет амплитуду,
    // отражение инвертировано и задержано на нецелое число кадров.
    fn tracks() -> (Vec<i16>, Vec<i16>) {
        let mut seed = 42u32;
        let system: Vec<_> = (0..48000)
            .map(|i| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed as i16) / (3 + (i / 160 % 11) as i16)
            })
            .collect();
        let mut mic = vec![0; 1344 * 16 + 813];
        mic.extend(system.iter().map(|&x| -x / 2));
        (mic, system)
    }

    fn filter(mic: &[i16], system: &[i16], text: &str, edits: &[SegmentEdit]) -> usize {
        let mut lines = vec![TranscriptSegment::new(2000, 3900, text)];
        let remote = [
            TranscriptSegment::new(1900, 2650, "Проверим"),
            TranscriptSegment::new(2650, 3900, "новый API."),
        ];
        remove_mic_echo(&mut lines, &remote, mic, system, 77, 1421, edits)
    }

    #[test]
    fn joins_adjacent_system_lines_and_accounts_for_track_start() {
        let (mic, system) = tracks();
        assert_eq!(filter(&mic, &system, "проверим новый api!", &[]), 1);
        assert_eq!(filter(&mic, &system, "Проверим новый API завтра", &[]), 0);
        assert_eq!(filter(&mic, &system, "новый", &[]), 0);
        assert_eq!(filter(&mic, &system, "Не согласен", &[]), 0);
    }

    #[test]
    fn fuzzy_match_respects_numbers_and_negation() {
        let remote = words("we will deploy the service at 12 today");
        let matches = |line: &str| near_match(&words(line), &remote.iter().collect::<Vec<_>>());
        assert!(matches("we will deploy this service at 12 today"));
        assert!(!matches("we will not deploy the service at 12 today"));
        assert!(!matches("we will deploy the service at 15 today"));
        assert!(!matches("deploy the update today"));
    }

    #[test]
    fn matching_words_and_volume_alone_are_not_enough() {
        let (mic, mut system) = tracks();
        for frame in system.chunks_mut(160) {
            frame.reverse();
        }
        assert_eq!(filter(&mic, &system, "проверим новый api", &[]), 0);
        system.fill(0);
        assert_eq!(filter(&mic, &system, "проверим новый api", &[]), 0);
        assert_eq!(filter(&mic, &[], "проверим новый api", &[]), 0);
    }

    #[test]
    fn keeps_edited_mic_audio_and_non_overlapping_repetitions() {
        let (mic, system) = tracks();
        let edit = SegmentEdit {
            id: "e".into(),
            meeting_id: "meeting".into(),
            channel: AudioChannel::Mic,
            start_ms: 2100,
            end_ms: 3100,
            original_text: "новый api".into(),
            edited_text: "новый API".into(),
            created_at_ms: 0,
            applied_version: Some(1),
            origin: EditOrigin::Human,
        };
        assert_eq!(filter(&mic, &system, "проверим новый api", &[edit]), 0);
        let mut local = vec![TranscriptSegment::new(2000, 3900, "новый api")];
        let remote = [TranscriptSegment::new(5500, 7000, "новый api")];
        assert_eq!(
            remove_mic_echo(&mut local, &remote, &mic, &system, 77, 1421, &[]),
            0
        );
    }
}
