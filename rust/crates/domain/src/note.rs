/// Голосовая или текстовая заметка.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body_markdown: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}
