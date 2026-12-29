//! Ручная работа важнее гипотезы распознавателя. Защищаем границы вместе с текстом.
use crate::{overlap_ms, word_count, word_overlap};
use domain::{AudioChannel, FinalSegment, SpeakerSource};
use std::collections::HashSet;

pub fn order_rows(rows: &mut [FinalSegment]) {
    rows.sort_by_key(|r| (r.start_ms, r.channel == AudioChannel::System, r.end_ms));
    for (i, row) in rows.iter_mut().enumerate() {
        row.index = i as u32;
    }
}

pub fn preserve_manual(old: &[FinalSegment], mut fresh: Vec<FinalSegment>) -> Vec<FinalSegment> {
    let mut protected: Vec<_> = old
        .iter()
        .filter(|r| r.text_edited || r.speaker_source == SpeakerSource::Human)
        .collect();
    protected.sort_by_key(|r| r.start_ms);
    // Не переносим имя на смешанную или чужую реплику. При сомнении
    // оставляем оба фрагмента на проверку, в том числе при исчезновении эха.
    fresh.retain(|n| {
        let mut covered = 0;
        let mut cursor = n.start_ms;
        for r in &protected {
            if n.channel != r.channel {
                continue;
            }
            if n.position() == r.position() {
                return false;
            }
            let end = n.end_ms.min(r.end_ms);
            covered += end.saturating_sub(cursor.max(r.start_ms));
            cursor = cursor.max(end);
        }
        covered == 0 || u128::from(covered) * 10 < u128::from(n.duration_ms()) * 9
    });
    fresh.extend(protected.into_iter().cloned());
    order_rows(&mut fresh);
    fresh
}

/// Подсказка на микрофонной копии. Одна строка Whisper может содержать
/// несколько реплик с системной дорожки. Короткого «да» недостаточно.
pub fn duplicate_candidates(rows: &[FinalSegment]) -> HashSet<u32> {
    let system: Vec<_> = rows
        .iter()
        .filter(|r| r.channel == AudioChannel::System)
        .collect();
    let mut flagged = HashSet::new();
    let mut start = 0;
    for mic in rows
        .iter()
        .filter(|r| r.channel == AudioChannel::Mic && word_count(&r.text) >= 4)
    {
        while start < system.len() && system[start].end_ms <= mic.start_ms {
            start += 1;
        }
        let mut joined = String::new();
        for other in system[start..]
            .iter()
            .take_while(|r| r.start_ms < mic.end_ms)
        {
            if overlap_ms(mic, other) < 150 {
                continue;
            }
            if word_count(&other.text) >= 4 && word_overlap(&mic.text, &other.text) >= 0.72 {
                flagged.insert(mic.index);
                break;
            }
            joined.push(' ');
            joined.push_str(&other.text);
        }
        if word_count(&joined) >= 4 && word_overlap(&mic.text, &joined) >= 0.67 {
            flagged.insert(mic.index);
        }
    }
    flagged
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::TranscriptSegment;

    #[test]
    fn combined_echo_only() {
        let seg = TranscriptSegment::new;
        let rows = crate::merge_channels(
            vec![
                seg(
                    300,
                    3900,
                    "А задание уже готово? Да, всё можно отправлять сегодня",
                ),
                seg(4000, 5000, "Да"),
                seg(6000, 8000, "Да всё можно отправлять сегодня"),
                seg(9000, 11000, "Другая мысль по следующему проекту"),
            ],
            vec![
                seg(0, 1700, "А задание уже готово?"),
                seg(1700, 3800, "Да, это всё можно отправлять сегодня"),
                seg(4000, 5000, "Да"),
                seg(9000, 11000, "Да всё можно отправлять сегодня"),
            ],
        );
        assert_eq!(duplicate_candidates(&rows), HashSet::from([1]));
    }

    #[test]
    fn overlapping_marks_count_once() {
        let mut old = crate::merge_channels(
            vec![
                TranscriptSegment::new(0, 500, "раз"),
                TranscriptSegment::new(200, 600, "два"),
            ],
            vec![],
        );
        for row in &mut old {
            row.speaker_source = SpeakerSource::Human;
        }
        let fresh =
            crate::merge_channels(vec![TranscriptSegment::new(0, 1000, "раз два три")], vec![]);
        assert_eq!(preserve_manual(&old, fresh).len(), 3);
    }

    #[test]
    fn manual_survives_shift_and_missing_echo() {
        let mut old = crate::merge_channels(
            vec![TranscriptSegment::new(0, 900, "правка")],
            vec![TranscriptSegment::new(0, 1200, "ответ")],
        );
        old[0].text_edited = true;
        old[1].speaker_source = SpeakerSource::Human;
        old[1].speaker_id = "s".into();
        let fresh = crate::merge_channels(
            vec![],
            vec![TranscriptSegment::new(20, 1220, "иная гипотеза")],
        );
        assert_eq!(preserve_manual(&old, fresh), old);
    }
}
