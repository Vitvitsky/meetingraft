//! Один выбор на реплику. Никаких вставок слов между ответами моделей.
use super::*;
use glossary::GlossaryEngine;

pub(crate) const ID: &str = "hybrid-v4-turbo";
pub(super) const BASE: &str = "gigaam-v4";
pub(super) const SECOND: &str = "large-v3-turbo";

pub(super) fn select<'a>(engine: &GlossaryEngine, base: &'a str, second: &'a str) -> &'a str {
    let a = engine.normalize_caption(base);
    let b = engine.normalize_caption(second);
    let found = engine.mentions(&a);
    let extra = engine.mentions(&b);
    if extra.len() <= found.len()
        || !found
            .iter()
            .all(|(term, n)| extra.get(term).is_some_and(|count| count >= n))
    {
        return base;
    }
    let left = meetingraft_bench::wer::normalize(&a);
    let right = meetingraft_bench::wer::normalize(&b);
    if left
        .iter()
        .any(|w| w.chars().count() >= 3 && right.contains(w))
    {
        second
    } else {
        base
    }
}

// В Лаборатории используем уже посчитанные ответы, длительности суммируются.
pub(super) fn derive(run: &mut Run, engine: &GlossaryEngine) -> Result<(), String> {
    let index = |name: &str| run.models.iter().position(|m| m == name).ok_or(FILE);
    let (a, b) = (index(BASE)?, index(SECOND)?);
    let start = Instant::now();
    let mut time = Timing {
        load_ms: run.timings[a].load_ms + run.timings[b].load_ms,
        ..Default::default()
    };
    for (i, row) in run.rows.iter_mut().enumerate() {
        let began = Instant::now();
        let text = select(engine, &row.texts[a], &row.texts[b]).to_owned();
        row.texts.push(text);
        time.clip_us.push(
            run.timings[a].clip_us[i]
                + run.timings[b].clip_us[i]
                + began.elapsed().as_micros() as u64,
        );
        time.first_ms.push(None);
    }
    run.elapsed
        .push(run.elapsed[a] + run.elapsed[b] + start.elapsed().as_millis() as u64);
    run.timings.push(time);
    run.models.push(ID.into());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_add_terms_with_context() {
        let (terms, _) = glossary::parse_csv(
            "surface,canonical,language,scope\nэйрфлоу,Airflow,ru,global\nграфану,Grafana,ru,global",
        ).unwrap();
        let e = GlossaryEngine::from_terms(terms);
        let pick = |a: &str, b: &str| select(&e, a, b).to_string();
        assert_eq!(
            pick("были проблемы", "были проблемы с Airflow"),
            "были проблемы с Airflow"
        );
        assert_eq!(
            pick("проверить графану", "проверить Airflow"),
            "проверить графану"
        );
        assert_eq!(
            pick("проверить графану", "проверить Grafana и Airflow"),
            "проверить Grafana и Airflow"
        );
        assert_eq!(
            pick("проверить графану", "проверить графону"),
            "проверить графану"
        );
        assert_eq!(
            pick("проверить графану и Grafana", "проверить Grafana и Airflow"),
            "проверить графану и Grafana"
        );
        assert_eq!(
            pick("проверить графану", "проверить Grafana"),
            "проверить графану"
        );
        assert_eq!(pick("", "Airflow"), "");
        assert_eq!(pick("слово", "другое Airflow"), "слово");
        assert_eq!(pick("проверить", "проверить Airflower"), "проверить");
    }
}
