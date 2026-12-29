//! Замена surface-форм с сохранением canonical-регистра.

use domain::{GlossaryKind, GlossaryTerm};

/// Заменяет surface-фразы терминов указанного вида.
///
/// Вид обязателен: замена без разбора вида — это ровно тот дефект, ради
/// которого виды и заведены (Epic 19). Подсказка, применённая к готовому
/// тексту, переписала бы его так же безусловно, как замена.
pub(super) fn normalize_with_kind(
    text: &str,
    terms: &[GlossaryTerm],
    index: &Index,
    kind: GlossaryKind,
) -> String {
    if terms.is_empty() {
        return text.to_owned();
    }

    let mut output = String::with_capacity(text.len());
    let mut cursor = 0;

    while cursor < text.len() {
        if let Some((end, canonical)) = index.at(text, cursor).find_map(|i| {
            let term = &terms[i];
            if term.kind != kind {
                return None;
            }
            match_end(text, cursor, &term.surface).map(|end| (end, &term.canonical))
        }) {
            output.push_str(canonical);
            cursor = end;
        } else {
            let character = text[cursor..]
                .chars()
                .next()
                .expect("курсор всегда указывает внутрь строки");
            output.push(character);
            cursor += character.len_utf8();
        }
    }

    output
}

/// Порядок внутри группы сохраняет приоритет длинных форм.
#[derive(Debug, Clone)]
pub(super) struct Index(std::collections::HashMap<char, Vec<usize>>);

impl Index {
    pub(super) fn new<'a>(forms: impl Iterator<Item = &'a str>) -> Self {
        let mut map = std::collections::HashMap::<char, Vec<usize>>::new();
        for (i, form) in forms.enumerate() {
            if let Some(key) = form.chars().next().and_then(|c| c.to_lowercase().next()) {
                map.entry(key).or_default().push(i);
            }
        }
        Self(map)
    }
    pub(super) fn at(&self, text: &str, start: usize) -> impl Iterator<Item = usize> + '_ {
        let key = text[start..]
            .chars()
            .next()
            .and_then(|c| c.to_lowercase().next());
        key.filter(|_| is_left_boundary(text, start))
            .and_then(|k| self.0.get(&k))
            .into_iter()
            .flatten()
            .copied()
    }
}

pub(super) fn match_end(text: &str, start: usize, surface: &str) -> Option<usize> {
    if surface.is_empty() || !is_left_boundary(text, start) {
        return None;
    }

    let end = consume_characters(text, start, surface.chars().count())?;
    let candidate = &text[start..end];
    if lowercase(candidate) != lowercase(surface) || !is_right_boundary(text, end) {
        return None;
    }

    Some(end)
}

fn consume_characters(text: &str, start: usize, count: usize) -> Option<usize> {
    let mut end = start;
    let mut characters = text[start..].chars();
    for _ in 0..count {
        end += characters.next()?.len_utf8();
    }
    Some(end)
}

fn is_left_boundary(text: &str, position: usize) -> bool {
    text[..position]
        .chars()
        .next_back()
        .is_none_or(is_separator)
}

fn is_right_boundary(text: &str, position: usize) -> bool {
    text[position..].chars().next().is_none_or(is_separator)
}

fn is_separator(character: char) -> bool {
    !character.is_ascii_alphabetic() && !is_cyrillic(character)
}

fn is_cyrillic(character: char) -> bool {
    matches!(character, '\u{0400}'..='\u{052f}' | '\u{2de0}'..='\u{2dff}' | '\u{a640}'..='\u{a69f}')
}

fn lowercase(value: &str) -> String {
    value.chars().flat_map(char::to_lowercase).collect()
}
