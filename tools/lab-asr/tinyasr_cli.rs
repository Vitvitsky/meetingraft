// SPDX-License-Identifier: GPL-3.0-or-later
//! Автономный фильтр WAV → TSV. Запускается также из терминала без Desktop.
use std::{
    fs,
    io::{self, Read, Write},
};
use tinyasr::{Event, Files, Models, Session, Transcription, Word};

fn recognize(
    models: &Models,
    lang: &str,
    pcm: &[f32],
    live: bool,
) -> Result<(usize, Vec<Word>), String> {
    if !live {
        let mut pass = Transcription::new(models, lang, 4)?;
        pass.push(pcm);
        pass.finish();
        return Ok((0, pass.flatten().collect()));
    }
    let mut pass = Session::new(models, lang, Default::default())?;
    let mut first = 0;
    let mut cursor = 0;
    let mut words = vec![];
    for packet in pcm.chunks(1600) {
        cursor += packet.len();
        for e in pass.push(packet) {
            match e {
                Event::Commit(ws) => words.extend(ws),
                Event::Partial { open, tail }
                    if first == 0 && (!open.is_empty() || !tail.is_empty()) =>
                {
                    first = cursor / 16
                }
                _ => {}
            }
            if first == 0 && !words.is_empty() {
                first = cursor / 16
            }
        }
    }
    for e in pass.finish() {
        if let Event::Commit(ws) = e {
            words.extend(ws)
        }
    }
    Ok((first, words))
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::current_exe()?.parent().unwrap().to_owned();
    let mut models = Models::load(Files {
        asr: &fs::read(dir.join("model.tzf"))?,
        vad: &fs::read(dir.join("vad.onnx"))?,
    })?;
    models.set_threads(4);
    let mut args = std::env::args().skip(1);
    let mut lang = String::from("ru");
    let mut live = false;
    let mut timed = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--language" => lang = args.next().ok_or("Нет кода языка")?,
            "--stream" => live = true,
            "--words" => timed = true,
            _ => return Err("Параметры: --language ru|en [--stream] [--words]".into()),
        }
    }
    let mut input = io::stdin().lock();
    println!("READY");
    io::stdout().flush()?;
    let mut h = [0; 44];
    while input.read(&mut h[..1])? != 0 {
        input.read_exact(&mut h[1..])?;
        let size = u32::from_le_bytes(h[40..].try_into()?) as usize;
        if &h[..4] != b"RIFF"
            || &h[8..16] != b"WAVEfmt "
            || h[20..24] != [1, 0, 1, 0]
            || h[24..28] != 16000u32.to_le_bytes()
            || h[34..36] != [16, 0]
            || &h[36..40] != b"data"
            || !(2..=960000).contains(&size)
            || size % 2 != 0
        {
            return Err("Нужен WAV PCM16, моно 16 кГц до 30 секунд".into());
        }
        let mut data = vec![0; size];
        input.read_exact(&mut data)?;
        let pcm = data
            .chunks_exact(2)
            .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.)
            .collect::<Vec<_>>();
        let (first, words) = recognize(&models, &lang, &pcm, live)?;
        if timed {
            // Отдельные поля TSV: середина слова в мс, признак склейки и текст.
            let mut line = String::from("WORDS");
            for w in words {
                let ms = (((w.start + w.end) * 500.0) as usize).min((pcm.len() - 1) / 16);
                let text = w.text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    line.push_str(&format!("\t{ms}\t{}\t{text}", u8::from(w.join)));
                }
            }
            println!("{line}");
            io::stdout().flush()?;
            continue;
        }
        let mut text = String::new();
        for w in words {
            if !w.join && !text.is_empty() {
                text.push(' ')
            }
            text.push_str(&w.text);
        }
        println!(
            "{first}\t{}",
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        );
        io::stdout().flush()?;
    }
    Ok(())
}
