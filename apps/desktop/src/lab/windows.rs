//! Неперекрывающиеся окна на часах каждого канала. Строки и эталоны
//! по-прежнему привязаны к общей нарезке по паузам.
use super::*;

pub(super) fn width(model: &str) -> Option<u64> {
    match model {
        "tinyasr-15s" | "gigaam-v4-15s" => Some(15000),
        "tinyasr-30s" | "gigaam-v4-30s" => Some(30000),
        _ => None,
    }
}

pub(super) struct Window {
    pub(super) channel: AudioChannel,
    pub(super) start: u64,
    pub(super) end: u64,
}

pub(super) fn plan(
    db: &LibrarySnapshot,
    id: &str,
    clips: &[Clip],
    width: u64,
    preview: bool,
) -> Result<Vec<Window>, String> {
    let mut result = vec![];
    for (channel, offset, end) in db.track_ranges(id).map_err(|_| AUDIO)? {
        let until = if preview {
            let Some(last) = clips
                .iter()
                .filter(|c| c.channel == channel && c.start < end && c.end > offset)
                .map(|c| c.end)
                .max()
            else {
                continue;
            };
            last.min(end)
        } else {
            end
        };
        let mut start = offset;
        while start < until {
            let end = (start + width).min(until);
            result.push(Window {
                channel,
                start,
                end,
            });
            start = end;
        }
    }
    if result.is_empty() {
        return Err(AUDIO.into());
    }
    Ok(result)
}

impl Window {
    pub(super) fn decode(
        &self,
        worker: &external::Worker,
        lab: &Lab,
        db: &LibrarySnapshot,
        id: &str,
        rows: &mut [Row],
        timing: &mut Timing,
    ) -> Result<(), String> {
        let clip = db
            .audio_range(id, self.channel, self.start, self.end)
            .map_err(|_| AUDIO)?;
        if clip.sample_rate != RATE || (clip.pcm.len() as u64).div_ceil(16) != self.end - self.start
        {
            return Err(AUDIO.into());
        }
        let began = Instant::now();
        let line = worker.request(lab, &clip.pcm)?;
        timing.clip_us.push(began.elapsed().as_micros() as u64);
        timing.window_audio_ms += self.end - self.start;
        timing.outside += self.assign(&line, rows)?;
        Ok(())
    }

    pub(super) fn assign(&self, line: &str, rows: &mut [Row]) -> Result<usize, String> {
        const ERROR: &str = "Некорректные метки слов. Обновите фильтр для окон.";
        let mut fields = line.split('\t');
        if fields.next() != Some("WORDS") {
            return Err(ERROR.into());
        }
        let mut outside = 0;
        let first = rows.partition_point(|r| r.start.saturating_add(30000) <= self.start);
        let last = rows.partition_point(|r| r.start < self.end);
        while let Some(ms) = fields.next() {
            let offset = ms.parse::<u64>().map_err(|_| ERROR)?;
            if offset >= self.end - self.start {
                return Err(ERROR.into());
            }
            let at = self.start + offset;
            let join = match fields.next() {
                Some("0") => false,
                Some("1") => true,
                _ => return Err(ERROR.into()),
            };
            let text = fields
                .next()
                .filter(|s| !s.trim().is_empty())
                .ok_or(ERROR)?;
            let Some(row) = rows[first..last]
                .iter_mut()
                .find(|r| r.channel == self.channel.code() && r.start <= at && at < r.end)
            else {
                outside += 1;
                continue;
            };
            let out = row.texts.last_mut().ok_or(ERROR)?;
            if !join && !out.is_empty() {
                out.push(' ');
            }
            out.push_str(text);
        }
        Ok(outside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_follow_channel_and_half_open_boundaries() {
        let row = |channel: &str, start, end| Row {
            channel: channel.into(),
            start,
            end,
            texts: vec!["base".into(), String::new()],
            choice: None,
        };
        let mut rows = [
            row("mic", 14000, 16000),
            row("system", 14000, 18000),
            row("mic", 16000, 17000),
        ];
        let w = Window {
            channel: AudioChannel::Mic,
            start: 15000,
            end: 30000,
        };
        Window {
            channel: AudioChannel::Mic,
            start: 0,
            end: 15000,
        }
        .assign("WORDS\t14999\t0\tа", &mut rows)
        .unwrap();
        assert_eq!(
            w.assign(
                "WORDS\t0\t0\tб\t999\t1\t!\t1000\t0\tв\t2000\t0\tг",
                &mut rows
            )
            .unwrap(),
            1
        );
        assert_eq!(rows[0].texts, ["base", "а б!"]);
        assert_eq!(rows[1].texts[1], "");
        assert_eq!(rows[2].texts[1], "в");
        for invalid in ["0\tbad", "WORDS\t3", "WORDS\t15000\t0\tx"] {
            assert!(w.assign(invalid, &mut rows).is_err());
        }
    }
}
