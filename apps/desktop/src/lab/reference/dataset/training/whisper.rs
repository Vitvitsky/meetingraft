use super::*;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use whisper_rs::{WhisperContext, WhisperContextParameters};

const FORMAT: &str = "Нужна многоязычная модель Whisper GGML F16 без квантования.";
const DECODE: &str = "Не удалось обучить декодер на этой реплике.";
const TOKENS: &str = "Эталон слишком длинный или не кодируется целиком. Проверьте текст реплики.";

// В GGML параметры записаны последовательно. Ищем их по имени и проверяем
// форму, чтобы никогда не записывать веса по смещению от другой модели.
struct Layout {
    width: usize,
    vocab: usize,
    bias: u64,
    embedding: u64,
}
fn layout(path: &Path) -> Option<Layout> {
    let mut f = BufReader::new(fs::File::open(path).ok()?);
    let len = f.get_ref().metadata().ok()?.len();
    fn word(f: &mut impl Read) -> Option<usize> {
        let mut b = [0; 4];
        f.read_exact(&mut b).ok()?;
        Some(u32::from_le_bytes(b) as usize)
    }
    let h = (0..12).map(|_| word(&mut f)).collect::<Option<Vec<_>>>()?;
    let (width, vocab) = (h[7], h[1]);
    if h[0] != 0x67676d6c
        || h[11] != 1
        || !matches!((width, vocab), (512 | 768, 51865) | (1280, 51866))
    {
        return None;
    }
    let m = word(&mut f)?;
    if m != h[10] || !matches!(m, 80 | 128) || word(&mut f)? != 201 {
        return None;
    }
    f.seek_relative((m * 201 * 4) as i64).ok()?;
    let n = word(&mut f)?;
    if n > vocab {
        return None;
    }
    for _ in 0..n {
        let bytes = word(&mut f)?;
        f.seek_relative(bytes as i64).ok()?;
    }
    let mut bias = None;
    let mut embedding = None;
    while f.stream_position().ok()? < len {
        let d = word(&mut f)?;
        let l = word(&mut f)?;
        let t = word(&mut f)?;
        if !(1..=4).contains(&d) || l > 256 || t > 1 {
            return None;
        }
        let dims = (0..d).map(|_| word(&mut f)).collect::<Option<Vec<_>>>()?;
        let size = dims
            .iter()
            .try_fold(if t == 1 { 2usize } else { 4 }, |s, &v| s.checked_mul(v))?;
        let mut name = vec![0; l];
        f.read_exact(&mut name).ok()?;
        let offset = f.stream_position().ok()?;
        match name.as_slice() {
            b"decoder.ln.bias" if t == 0 && dims == [width] && bias.is_none() => {
                bias = Some(offset)
            }
            b"decoder.token_embedding.weight"
                if t == 1 && dims == [width, vocab] && embedding.is_none() =>
            {
                embedding = Some(offset)
            }
            _ => {}
        }
        let end = offset.checked_add(size as u64)?;
        if end > len {
            return None;
        }
        f.seek(SeekFrom::Start(end)).ok()?;
    }
    Some(Layout {
        width,
        vocab,
        bias: bias?,
        embedding: embedding?,
    })
}

pub(super) fn supported(path: &Path) -> bool {
    layout(path).is_some()
}

fn half(bits: u16) -> f32 {
    let sign = (bits as u32 & 0x8000) << 16;
    let exp = (bits >> 10) & 31;
    let frac = (bits & 1023) as u32;
    match exp {
        0 => f32::from_bits(sign | 0x3f800000) * frac as f32 / 16777216.0,
        31 => f32::NAN,
        _ => f32::from_bits(sign | ((u32::from(exp) + 112) << 23) | (frac << 13)),
    }
}

// Производная кросс-энтропии по логитам при подаче подтверждённых токенов.
fn accumulate(sum: &mut [f64], logits: &[f32], target: usize) -> Result<f64, String> {
    if target >= sum.len() || logits.len() != sum.len() {
        return Err(DECODE.into());
    }
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let z: f64 = logits.iter().map(|x| f64::from(*x - max).exp()).sum();
    if !z.is_finite() || z <= 0.0 {
        return Err(DECODE.into());
    }
    for (s, x) in sum.iter_mut().zip(logits) {
        *s += f64::from(*x - max).exp() / z;
    }
    sum[target] -= 1.0;
    Ok(z.ln() + f64::from(max - logits[target]))
}

fn gradient(
    ctx: &WhisperContext,
    pcm: &[i16],
    text: &str,
    lang: &str,
    sum: &mut [f64],
    job: &Job,
) -> Result<(f64, usize), String> {
    let language = whisper_rs::get_lang_id(lang).ok_or(DECODE)?;
    let prefix = [
        ctx.token_sot(),
        ctx.token_lang(language),
        ctx.token_transcribe(),
        ctx.token_not(),
    ];
    let text = format!(" {}", text.trim());
    let mut tokens = ctx
        .tokenize(&text, ctx.n_text_ctx() as usize)
        .map_err(|_| TOKENS)?;
    if tokens.is_empty() || tokens.len() + prefix.len() >= ctx.n_text_ctx() as usize {
        return Err(TOKENS.into());
    }
    let mut bytes = Vec::new();
    for &token in &tokens {
        if token < 0 || token >= ctx.token_eot() {
            return Err(TOKENS.into());
        }
        bytes.extend_from_slice(ctx.token_to_bytes(token).map_err(|_| TOKENS)?);
    }
    if bytes != text.as_bytes() {
        return Err(TOKENS.into());
    }
    tokens.push(ctx.token_eot());
    let mut state = ctx.create_state().map_err(|_| DECODE)?;
    let samples = pcm
        .iter()
        .map(|x| f32::from(*x) / 32768.0)
        .collect::<Vec<_>>();
    state.pcm_to_mel(&samples, 4).map_err(|_| DECODE)?;
    state.encode(0, 4).map_err(|_| DECODE)?;
    let mut loss = 0.0;
    // get_logits возвращает первую позицию. Передаём по одному токену с KV-кэшем.
    for (i, &token) in prefix.iter().chain(&tokens[..tokens.len() - 1]).enumerate() {
        job.check()?;
        state.decode(&[token], i, 4).map_err(|_| DECODE)?;
        if i + 1 >= prefix.len() {
            let target = tokens[i + 1 - prefix.len()];
            loss += accumulate(
                sum,
                state.get_logits().map_err(|_| DECODE)?,
                target as usize,
            )?;
        }
    }
    Ok((loss, tokens.len()))
}

// Логиты Whisper = E · (нормированный выход + b). E заморожена.
// Суммируем градиенты по словарю до умножения на Eᵀ, матрицу читаем один раз.
fn update(path: &Path, l: &Layout, sum: &[f64], count: usize, job: &Job) -> Result<(), String> {
    let mut f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| SAVE_MODEL)?;
    f.seek(SeekFrom::Start(l.embedding)).map_err(|_| FORMAT)?;
    let mut grad = vec![0.0; l.width];
    let mut row = vec![0; l.width * 2];
    let table = (0..=u16::MAX).map(half).collect::<Vec<_>>();
    for &s in sum {
        job.check()?;
        f.read_exact(&mut row).map_err(|_| FORMAT)?;
        for (g, x) in grad.iter_mut().zip(row.as_chunks::<2>().0.iter()) {
            *g += s * f64::from(table[u16::from_le_bytes([x[0], x[1]]) as usize]);
        }
    }
    let norm = grad.iter().map(|x| x * x).sum::<f64>().sqrt();
    if !norm.is_finite() || norm == 0.0 || count == 0 {
        return Err(DECODE.into());
    }
    let step = (1.0 / count as f64).min(0.5 / norm);
    let mut bytes = vec![0; l.width * 4];
    f.seek(SeekFrom::Start(l.bias)).map_err(|_| FORMAT)?;
    f.read_exact(&mut bytes).map_err(|_| FORMAT)?;
    let mut changed = false;
    for (b, g) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(grad) {
        let old = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let new = old - (step * g) as f32;
        if !new.is_finite() {
            return Err(DECODE.into());
        }
        changed |= old != new;
        b.copy_from_slice(&new.to_le_bytes());
    }
    if !changed {
        return Err("Градиент слишком мал, веса не изменились.".into());
    }
    f.seek(SeekFrom::Start(l.bias)).map_err(|_| SAVE_MODEL)?;
    f.write_all(&bytes)
        .and_then(|_| f.sync_all())
        .map_err(|_| SAVE_MODEL.into())
}

pub(super) fn epoch(
    path: &Path,
    db: &LibrarySnapshot,
    train: &[&Item],
    lang: &str,
    job: &Job,
    apply: bool,
) -> Result<f64, String> {
    let l = layout(path).ok_or(FORMAT)?;
    let ctx = WhisperContext::new_with_params(path, WhisperContextParameters::default())
        .map_err(|_| FORMAT)?;
    let mut sum = vec![0.0; l.vocab];
    let (mut loss, mut count) = (0.0, 0);
    for item in train {
        job.check()?;
        let pcm = audio(db, item)?;
        let (value, n) = gradient(&ctx, &pcm.pcm, &item.reference.text, lang, &mut sum, job)?;
        count += n;
        loss += value;
        job.advance();
    }
    drop(ctx);
    if apply {
        update(path, &l, &sum, count, job)?;
    }
    Ok(loss / count as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probability_gradient_and_half() {
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0xc000), -2.0);
        assert_eq!(half(1), 2.0_f32.powi(-24));
        let mut g = [0.0; 2];
        let loss = accumulate(&mut g, &[0.0, 0.0], 1).unwrap();
        assert_eq!(g, [0.5, -0.5]);
        assert!((loss - 2f64.ln()).abs() < 1e-8);
        assert!(accumulate(&mut g, &[0.0, 1.0], 1).unwrap() < loss);
    }
}
