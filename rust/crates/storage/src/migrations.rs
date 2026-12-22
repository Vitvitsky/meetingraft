//! Миграции схемы SQLite по `PRAGMA user_version` (ADR-006).
//!
//! Шаг N приводит базу к версии N. Шаг 1 — базовая схема фаз 0–6; он
//! написан через `CREATE TABLE IF NOT EXISTS`, поэтому база, созданная до
//! появления версионирования (`user_version = 0`, таблицы уже на месте),
//! поднимается без потери данных.

use rusqlite::Connection;

use crate::AudioManifestError;

/// Шаги миграции; индекс + 1 = версия схемы, к которой шаг приводит.
const STEPS: &[&str] = &[
    // 1 — базовая схема (фазы 0–6).
    "
    CREATE TABLE IF NOT EXISTS sessions (
        id TEXT PRIMARY KEY NOT NULL,
        started_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS audio_manifest (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id TEXT NOT NULL,
        channel TEXT NOT NULL,
        seq INTEGER NOT NULL,
        path TEXT NOT NULL,
        sample_rate INTEGER NOT NULL,
        frame_count INTEGER NOT NULL,
        timestamp_ms INTEGER NOT NULL,
        UNIQUE(session_id, channel, seq)
    );
    CREATE TABLE IF NOT EXISTS caption_events (
        id TEXT PRIMARY KEY NOT NULL,
        session_id TEXT NOT NULL,
        text TEXT NOT NULL,
        phase TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS final_transcripts (
        meeting_id TEXT NOT NULL,
        version INTEGER NOT NULL,
        body_markdown TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL,
        PRIMARY KEY (meeting_id, version)
    );
    CREATE TABLE IF NOT EXISTS artifacts (
        id TEXT PRIMARY KEY NOT NULL,
        meeting_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        template_id TEXT NOT NULL,
        body_markdown TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS glossary_terms (
        id TEXT PRIMARY KEY NOT NULL,
        surface TEXT NOT NULL,
        canonical TEXT NOT NULL,
        language TEXT NOT NULL,
        scope TEXT NOT NULL,
        meeting_id TEXT,
        updated_at_ms INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX IF NOT EXISTS idx_glossary_unique
        ON glossary_terms(surface, language, scope, ifnull(meeting_id, ''));
    CREATE TABLE IF NOT EXISTS speakers (
        id TEXT PRIMARY KEY NOT NULL,
        meeting_id TEXT NOT NULL,
        display_name TEXT NOT NULL,
        sort_index INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_speakers_meeting
        ON speakers(meeting_id, sort_index);
    ",
    // 2 — канал говорящего в caption_events (ADR-009). Существующие записи
    // сделаны только с микрофона, поэтому DEFAULT 'mic' корректен.
    "
    ALTER TABLE caption_events ADD COLUMN channel TEXT NOT NULL DEFAULT 'mic';
    ",
    // 3 — название и время окончания встречи. Пустое название допустимо:
    // fallback рисует презентационный слой.
    "
    ALTER TABLE sessions ADD COLUMN title TEXT NOT NULL DEFAULT '';
    ALTER TABLE sessions ADD COLUMN ended_at_ms INTEGER;
    ",
    // 4 — полнотекстовый поиск. unicode61 нормально режет русский текст;
    // backfill поднимает уже накопленные материалы.
    "
    CREATE VIRTUAL TABLE meeting_fts USING fts5(
        meeting_id UNINDEXED,
        kind UNINDEXED,
        ref_id UNINDEXED,
        body,
        tokenize = 'unicode61 remove_diacritics 2'
    );
    INSERT INTO meeting_fts (meeting_id, kind, ref_id, body)
        SELECT session_id, 'caption', id, text
        FROM caption_events WHERE phase = 'final';
    INSERT INTO meeting_fts (meeting_id, kind, ref_id, body)
        SELECT meeting_id, 'final', CAST(version AS TEXT), body_markdown
        FROM final_transcripts;
    INSERT INTO meeting_fts (meeting_id, kind, ref_id, body)
        SELECT meeting_id, 'artifact', id, body_markdown
        FROM artifacts;
    ",
    // 5 — сегменты финального транскрипта (Phase 10). Истина живёт здесь,
    // а body_markdown остаётся рендером: Phase 11 привяжет спикера к
    // сегменту, и по markdown это было бы невозможно без парсинга
    // собственного формата обратно. speaker_id заводится сразу пустым,
    // чтобы схему потом не менять.
    "
    CREATE TABLE IF NOT EXISTS final_segments (
        meeting_id TEXT NOT NULL,
        version INTEGER NOT NULL,
        idx INTEGER NOT NULL,
        start_ms INTEGER NOT NULL,
        end_ms INTEGER NOT NULL,
        channel TEXT NOT NULL,
        speaker_id TEXT NOT NULL DEFAULT '',
        text TEXT NOT NULL,
        PRIMARY KEY (meeting_id, version, idx)
    );
    ",
    // 6 — признак ручной правки спикера (Phase 11). Без него массовое
    // назначение по каналу затирало бы точечные исправления, и человек
    // терял бы свою работу молча.
    "
    ALTER TABLE final_segments
        ADD COLUMN speaker_pinned INTEGER NOT NULL DEFAULT 0;
    ",
    // 7 — вид записи глоссария (Epic 19). Подсказка идёт только в
    // initial_prompt, замена ещё и переписывает готовый текст.
    // Умолчание 1 = Replacement: существующие термины писал человек
    // руками, и менять их поведение миграцией нельзя.
    "
    ALTER TABLE glossary_terms
        ADD COLUMN kind INTEGER NOT NULL DEFAULT 1;
    ",
    // 8 — журнал ручных правок текста (Epic 19). Отдельно от сегментов:
    // пересбор создаёт новую версию с другой нарезкой, и правка,
    // лежащая в таблице сегментов, потерялась бы вместе со старой.
    //
    // Ключ места — `(channel, start_ms, end_ms)` плюс `applied_version`, и
    // он **договорённость трёх слоёв, а не ограничение схемы**. Ни
    // уникального индекса, ни внешнего ключа на сегменты здесь нет и не
    // будет:
    //
    //  - уникальным ключ быть не может. Пересбор пересаживает журнал на
    //    новую нарезку по перекрытию времени, и слияние двух правленых
    //    сегментов в один даёт им общее место законно. Кто из них
    //    побеждает, решает `SegmentEdit::precedence`, а не база;
    //  - внешнего ключа не на что вешать: сегменты живут по версиям и
    //    исчезают с пересбором, журнал — нет, в этом и смысл разделения.
    //
    // Держится договорённость единственным помощником
    // `domain::edits_by_position`: через него идут все три места, где
    // правка сопоставляется с сегментом (чтение сегментов, ручная правка,
    // массовая замена по термину). Появится четвёртое, считающее ключ
    // самостоятельно, — расхождение будет тихим, база о нём не скажет.
    "
    CREATE TABLE IF NOT EXISTS segment_edits (
        id TEXT PRIMARY KEY NOT NULL,
        meeting_id TEXT NOT NULL,
        channel TEXT NOT NULL,
        start_ms INTEGER NOT NULL,
        end_ms INTEGER NOT NULL,
        original_text TEXT NOT NULL,
        edited_text TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL,
        applied_version INTEGER
    );
    CREATE INDEX IF NOT EXISTS idx_segment_edits_meeting
        ON segment_edits(meeting_id, applied_version);
    ",
    // 9 — формат файла чанка (Epic 22). Умолчание `pcm_s16le` — это и есть
    // отсутствие миграции данных: всё уже записанное описывается верно, а
    // сами файлы не трогаются.
    //
    // Колонка на строку, а не настройка на базу: в одной сессии могут
    // соседствовать пачки разных форматов, и это не случайность, а рабочий
    // путь отката при отказе кодера.
    "
    ALTER TABLE audio_manifest ADD COLUMN codec TEXT NOT NULL DEFAULT 'pcm_s16le';
    ",
    // 10 — из чего собран артефакт (Epic 8). Тело Final переписывается на
    // месте семью операциями — правкой текста и назначением спикеров, —
    // и собранный раньше Brief расходился с транскриптом молча. NULL
    // означает «собран до того, как приложение начало это отслеживать»:
    // выдать неизвестное за устаревшее значило бы соврать в другую
    // сторону.
    //
    // Порядок относительно шага 9 не переставлять: `codec` уже уехал в
    // `main` и мог примениться к настоящим базам. Поменяв их местами, мы
    // получили бы базу на версии 9 с колонкой `codec`, которой шаг 10
    // попытался бы добавить её второй раз — и миграция упала бы совсем.
    "
    ALTER TABLE artifacts ADD COLUMN source_version INTEGER;
    ALTER TABLE artifacts ADD COLUMN source_fingerprint TEXT;
    ",
    // 11 — когда у встречи удалили аудио (Epic 22). NULL — не удаляли.
    //
    // Без метки отсутствие записи неотличимо от её отсутствия по другой
    // причине: встреча, где не запустился микрофон, и встреча, где человек
    // сам удалил запись полгода спустя, выглядели бы одинаково. Тот, кто
    // не понимает, куда делась запись, решит, что программа её потеряла.
    "
    ALTER TABLE sessions ADD COLUMN audio_deleted_at_ms INTEGER;
    ",
    // 12 — откуда правка: рука человека или замена всюду (Epic 19).
    //
    // Раньше они были неотличимы, и одно нажатие «заменять всюду»
    // навсегда закрывало свои позиции от следующих замен: правило
    // пропуска смотрело на сам факт правки. Признак разделяет две вещи,
    // которые вести себя должны по-разному — ручную трогать нельзя
    // ничем, свою собственную замена вправе пересчитать.
    //
    // Умолчание `human` для уже лежащих строк выбрано в безопасную
    // сторону. Среди них есть и массовые, но выдать ручную за массовую —
    // значит позволить переписать её молча, а массовую за ручную — всего
    // лишь не тронуть лишнего.
    "
    ALTER TABLE segment_edits ADD COLUMN origin TEXT NOT NULL DEFAULT 'human';
    ",
    // 13 — сведены ли метки каналов к общему времени (Epic 25).
    //
    // До этой правки каждый канал считал от своего первого буфера и
    // помечал его нулём, а поднимаются они не одновременно: на встрече
    // `6CE19EC5` разница стартов была 1150 мс. Любое сравнение дорожек
    // такой записи смещено на неизвестную величину.
    //
    // Умолчание 0 — не осторожность, а единственная правда: восстановить
    // сдвиг задним числом нечем. Нигде он не записан, а оценка по
    // огибающей — догадка, и на записи без общего звука (наушники) не
    // работает вовсе. Поставить старым записям 1 значило бы соврать, а
    // подогнать их метки — совершить тот самый молчаливый подлог, из-за
    // которого разбор занял неделю.
    "
    ALTER TABLE sessions ADD COLUMN channel_clock_unified INTEGER NOT NULL DEFAULT 0;
    ",
    // 14 — источник подписи говорящего и слепки голоса (ADR-013).
    //
    // `speaker_pinned` был булевым «поставлено рукой», и его хватало на
    // два источника. Со слепками их три, порядок между ними жёсткий
    // (человек → канал → слепок), и булевым он не выражается.
    //
    // **Старым строкам источник не угадывается, а выводится точно.**
    // Признак и был ровно тем, чем стал бы `human`, а непустое имя без
    // него могло появиться только массовым назначением по каналу —
    // третьего пути записи в схеме не существовало. Поэтому здесь нет
    // умолчания «в безопасную сторону», как в шаге 12: там выбор был
    // между двумя возможными правдами, здесь правда одна.
    //
    // Помеченная строка становится `human` независимо от имени: пустое
    // имя при поднятом признаке — это человек, снявший подпись, и защиту
    // от перезаписи он заслужил ровно так же, как поставивший её.
    //
    // Старый столбец уносится тем же шагом. Оставить его значило бы
    // держать два источника истины про одно и то же — рассинхрон
    // молчаливый, база о нём не скажет, а поймается он тогда же, когда и
    // всё такое: месяцы спустя, на чьей-то потерянной правке.
    "
    ALTER TABLE final_segments ADD COLUMN speaker_source TEXT NOT NULL DEFAULT '';
    UPDATE final_segments SET speaker_source = 'human'
        WHERE speaker_pinned = 1;
    UPDATE final_segments SET speaker_source = 'channel'
        WHERE speaker_pinned = 0 AND speaker_id <> '';
    ALTER TABLE final_segments DROP COLUMN speaker_pinned;

    CREATE TABLE IF NOT EXISTS voiceprints (
        meeting_id TEXT NOT NULL,
        speaker_id TEXT NOT NULL,
        model_id TEXT NOT NULL,
        vector BLOB NOT NULL,
        samples INTEGER NOT NULL,
        seconds REAL NOT NULL,
        updated_at_ms INTEGER NOT NULL,
        PRIMARY KEY (meeting_id, speaker_id)
    );
    ",
    // 15 — запомненные голоса: слепки **между** встречами (ADR-013,
    // задача 7 плана).
    //
    // Отдельная таблица, а не флаг у `voiceprints`, и разница не в полях.
    // Слепок при встрече — рабочая величина: сложился при пересчёте, умер
    // вместе со встречей. Этот — биометрический идентификатор: по нему
    // человека узнают в любой другой записи, и он переживает удаление
    // аудио, из которого посчитан. Свести их «чтобы не дублировать»
    // значило бы стереть само различие, ради которого хранилища и
    // разведены: удаление встречи обязано уносить первое и не трогать
    // второе.
    //
    // `app_settings` заводится здесь же и ровно ради одного признака:
    // «запоминать голоса» выключено по умолчанию, и умолчание должно
    // пережить перезапуск. Настройки приложения живут в Swift и в памяти;
    // для биометрии этого мало — там признак обязан лежать рядом с
    // данными, которыми он управляет, иначе включённость и наличие
    // векторов разъезжаются.
    "
    CREATE TABLE IF NOT EXISTS app_settings (
        key TEXT PRIMARY KEY NOT NULL,
        value TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS known_voices (
        id TEXT PRIMARY KEY NOT NULL,
        display_name TEXT NOT NULL,
        model_id TEXT NOT NULL,
        vector BLOB NOT NULL,
        samples INTEGER NOT NULL,
        seconds REAL NOT NULL,
        source_meeting_id TEXT NOT NULL,
        updated_at_ms INTEGER NOT NULL
    );
    ",
    // Шаг 31: отклонённые кандидаты в термины (Phase 13).
    //
    // Без этой таблицы очередь предлагала бы один и тот же мусор после
    // каждой встречи и становилась бы непригодной за два захода.
    //
    // Ключ в нижнем регистре: решение человека принято про слово, а не
    // про его написание в конкретной реплике. Автоудаления у таблицы
    // нет — молча терять решения человека нельзя, — поэтому снятие
    // отклонения существует отдельной операцией.
    "
    CREATE TABLE IF NOT EXISTS dismissed_candidates (
        surface TEXT PRIMARY KEY NOT NULL,
        dismissed_at_ms INTEGER NOT NULL
    );
    ",
    // Шаг 32: заметки (голосовые и текстовые).
    "
    CREATE TABLE IF NOT EXISTS notes (
        id TEXT PRIMARY KEY NOT NULL,
        title TEXT NOT NULL DEFAULT '',
        body_markdown TEXT NOT NULL,
        created_at_ms INTEGER NOT NULL,
        updated_at_ms INTEGER NOT NULL
    );
    ",
];

/// Версия схемы, к которой приводит полный набор шагов.
pub fn schema_version() -> u32 {
    STEPS.len() as u32
}

/// Схема шага 1 — то, как выглядит база, созданная до версионирования.
#[cfg(test)]
pub(crate) fn baseline_schema() -> &'static str {
    STEPS[0]
}

/// Текущая версия схемы в базе.
fn current_version(conn: &Connection) -> Result<u32, AudioManifestError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(version.max(0) as u32)
}

/// Привести схему к `schema_version()`; уже применённые шаги пропускаются.
///
/// `PRAGMA journal_mode` сюда не входит: он не выполняется внутри
/// транзакции и остаётся заботой `AudioManifestStore::open`.
pub fn migrate(conn: &Connection) -> Result<(), AudioManifestError> {
    let current = current_version(conn)?;
    for (index, step) in STEPS.iter().enumerate() {
        let version = index as u32 + 1;
        if version <= current {
            continue;
        }
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(step)?;
        // user_version не принимает параметр; значение — внутренний u32.
        tx.execute_batch(&format!("PRAGMA user_version = {version}"))?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .expect("sqlite_master readable")
            > 0
    }

    /// База, созданная до появления колонки, обязана подняться так, чтобы
    /// её чанки описывались честно: до сжатия формат был только сырой PCM.
    ///
    /// Соврав здесь, мы отдадим старый файл декодеру FLAC.
    #[test]
    fn migration_marks_existing_chunks_as_raw_pcm() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(baseline_schema()).expect("baseline");
        conn.execute(
            "INSERT INTO audio_manifest
             (session_id, channel, seq, path, sample_rate, frame_count, timestamp_ms)
             VALUES ('s1', 'mic', 0, 'sessions/s1/mic/000000.pcm', 16000, 32000, 0)",
            [],
        )
        .expect("legacy row");

        migrate(&conn).expect("migrate");

        let codec: String = conn
            .query_row(
                "SELECT codec FROM audio_manifest WHERE seq = 0",
                [],
                |row| row.get(0),
            )
            .expect("codec");
        assert_eq!(
            codec, "pcm_s16le",
            "старая строка описана неверно — её файл прочитают как FLAC"
        );
    }

    /// База, заведённая до признака источника, поднимается так, что её
    /// правки считаются ручными.
    ///
    /// Массовые среди них тоже есть, и они станут неприкасаемыми — но
    /// ошибка в эту сторону стоит лишней несделанной замены, а в
    /// обратную стоила бы молча переписанной ручной работы.
    #[test]
    fn migration_marks_existing_edits_as_human() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        // Схема на шаг раньше признака: последний шаг и есть проверяемый.
        for (index, step) in STEPS.iter().take(STEPS.len() - 1).enumerate() {
            conn.execute_batch(step).expect("шаг схемы");
            conn.execute_batch(&format!("PRAGMA user_version = {}", index + 1))
                .expect("версия");
        }
        conn.execute(
            "INSERT INTO segment_edits
             (id, meeting_id, channel, start_ms, end_ms, original_text,
              edited_text, created_at_ms, applied_version)
             VALUES ('e1', 'm1', 'mic', 0, 1000, 'интра ру', 'intra.ru', 5, 1)",
            [],
        )
        .expect("строка до миграции");

        migrate(&conn).expect("migrate");

        let origin: String = conn
            .query_row(
                "SELECT origin FROM segment_edits WHERE id = 'e1'",
                [],
                |row| row.get(0),
            )
            .expect("origin");
        assert_eq!(
            origin, "human",
            "старая правка описана как массовая — её перепишет первая же замена"
        );
    }

    #[test]
    fn migrate_new_database_creates_schema_and_sets_version() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        assert_eq!(current_version(&conn).expect("version"), 0);

        migrate(&conn).expect("migrate");

        assert_eq!(current_version(&conn).expect("version"), schema_version());
        for table in [
            "sessions",
            "audio_manifest",
            "caption_events",
            "final_transcripts",
            "artifacts",
            "glossary_terms",
            "speakers",
        ] {
            assert!(table_exists(&conn, table), "нет таблицы {table}");
        }
    }

    #[test]
    fn migrate_is_idempotent() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        migrate(&conn).expect("first migrate");
        migrate(&conn).expect("second migrate");
        assert_eq!(current_version(&conn).expect("version"), schema_version());
    }

    /// База до версионирования: таблицы есть, `user_version` нулевой.
    fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
        conn.prepare(&format!("PRAGMA table_info({table})"))
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get::<_, String>(1))
                    .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
            })
            .expect("table_info readable")
            .iter()
            .any(|name| name == column)
    }

    /// Существующая встреча после миграции считается неудалённой.
    ///
    /// Выдать неизвестное за «удалили» — соврать в другую сторону, как и с
    /// `source_version` артефактов: человек увидел бы, что запись стёрли,
    /// хотя её никто не трогал.
    #[test]
    fn migration_leaves_existing_meetings_marked_as_not_deleted() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(baseline_schema()).expect("baseline");
        conn.execute(
            "INSERT INTO sessions (id, started_at_ms) VALUES ('m1', 1)",
            [],
        )
        .expect("legacy row");

        migrate(&conn).expect("migrate");

        let deleted: Option<i64> = conn
            .query_row(
                "SELECT audio_deleted_at_ms FROM sessions WHERE id = 'm1'",
                [],
                |row| row.get(0),
            )
            .expect("column");
        assert_eq!(deleted, None, "старая встреча помечена удалённой");
    }

    /// Старая запись обязана остаться со **несведёнными** метками.
    ///
    /// Это единственно возможная правда: сдвиг её каналов нигде не
    /// записан, и восстановить его нечем. Поставив таким записям 1,
    /// миграция объявила бы смещённое сравнение достоверным — то есть
    /// сделала бы ровно то, из-за чего разбор занял неделю.
    #[test]
    fn migration_leaves_existing_meetings_with_unaligned_channel_clocks() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(baseline_schema()).expect("baseline");
        conn.execute(
            "INSERT INTO sessions (id, started_at_ms) VALUES ('m1', 1)",
            [],
        )
        .expect("legacy row");

        migrate(&conn).expect("migrate");

        let unified: i64 = conn
            .query_row(
                "SELECT channel_clock_unified FROM sessions WHERE id = 'm1'",
                [],
                |row| row.get(0),
            )
            .expect("column");
        assert_eq!(unified, 0, "старой записи приписали общее время каналов");
    }

    /// База, уже поднятая до версии 9 предыдущей сборкой, обязана
    /// домигрировать до конца.
    ///
    /// Так выглядит машина человека, который поставил сборку с FLAC раньше,
    /// чем сборку с метками артефактов. Шаги 9 и 10 добавились в разных
    /// ветках, и порядок между ними менять нельзя: если колонка `codec`
    /// станет шагом 10, эта база попробует добавить её второй раз,
    /// миграция упадёт, и приложение вообще не откроет базу.
    ///
    /// Состояние версии 9 здесь записано явно, а не выведено из `STEPS`:
    /// это исторический факт о том, что оставила та сборка, и он не должен
    /// меняться вместе с текущим списком шагов. Ни один тест «с нуля»
    /// такого не увидит — все они мигрируют от пустой базы.
    #[test]
    fn a_database_already_at_step_nine_migrates_the_rest_of_the_way() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(baseline_schema()).expect("baseline");
        for step in &STEPS[1..8] {
            conn.execute_batch(step).expect("шаги 2..8");
        }
        conn.execute_batch(
            "ALTER TABLE audio_manifest ADD COLUMN codec TEXT NOT NULL DEFAULT 'pcm_s16le';
             PRAGMA user_version = 9;",
        )
        .expect("состояние, оставленное сборкой с FLAC");

        migrate(&conn).expect("домигрировать поверх версии 9");

        assert_eq!(current_version(&conn).expect("version"), schema_version());
        assert!(
            has_column(&conn, "artifacts", "source_version"),
            "артефакты остались без source_version"
        );
        assert!(
            has_column(&conn, "artifacts", "source_fingerprint"),
            "артефакты остались без source_fingerprint"
        );
    }

    /// Поднять базу до версии 13 — состояния, в котором сегменты ещё
    /// помечены булевым `speaker_pinned`.
    fn migrate_to_version_13(conn: &Connection) {
        for (index, step) in STEPS.iter().enumerate().take(13) {
            conn.execute_batch(step)
                .unwrap_or_else(|error| panic!("шаг {} не применился: {error}", index + 1));
        }
        conn.execute_batch("PRAGMA user_version = 13")
            .expect("версия 13");
    }

    /// Источник подписи у старых строк **выводится**, а не угадывается:
    /// помеченная рукой становится `human`, непустое имя без пометки —
    /// `channel`, отсутствие имени — отсутствием источника.
    ///
    /// Соврав здесь в сторону `channel`, мы отдали бы ручную работу под
    /// перезапись первым же массовым назначением — молча и навсегда.
    #[test]
    fn migration_derives_the_label_source_of_existing_segments() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        migrate_to_version_13(&conn);
        for (idx, speaker, pinned) in [
            (0_i64, "", 0_i64),
            (1, "sp-anna", 0),
            (2, "sp-peter", 1),
            // Человек снял подпись: имя пусто, но признак поднят.
            (3, "", 1),
        ] {
            conn.execute(
                "INSERT INTO final_segments
                 (meeting_id, version, idx, start_ms, end_ms, channel, speaker_id,
                  speaker_pinned, text)
                 VALUES ('m1', 1, ?1, 0, 100, 'mic', ?2, ?3, 'реплика')",
                rusqlite::params![idx, speaker, pinned],
            )
            .expect("строка версии 13");
        }

        migrate(&conn).expect("миграция 14");

        let mut statement = conn
            .prepare("SELECT idx, speaker_source FROM final_segments ORDER BY idx")
            .expect("запрос");
        let sources: Vec<(i64, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("чтение")
            .map(|row| row.expect("строка"))
            .collect();
        assert_eq!(
            sources,
            vec![
                (0, String::new()),
                (1, "channel".to_owned()),
                (2, "human".to_owned()),
                (3, "human".to_owned()),
            ]
        );
    }

    /// Старого столбца после миграции быть не должно: два признака про
    /// одно и то же разъезжаются молча, и база об этом не скажет.
    #[test]
    fn migration_takes_the_old_pinned_column_away() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        migrate_to_version_13(&conn);

        migrate(&conn).expect("миграция 14");

        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('final_segments')")
            .expect("pragma")
            .query_map([], |row| row.get(0))
            .expect("чтение")
            .map(|row| row.expect("строка"))
            .collect();
        assert!(
            !columns.iter().any(|name| name == "speaker_pinned"),
            "столбец остался: {columns:?}"
        );
        assert!(columns.iter().any(|name| name == "speaker_source"));
    }

    #[test]
    fn migrate_legacy_database_keeps_rows() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(STEPS[0]).expect("legacy schema");
        conn.execute(
            "INSERT INTO sessions (id, started_at_ms) VALUES (?1, ?2)",
            rusqlite::params!["legacy-session", 42_i64],
        )
        .expect("insert legacy row");
        assert_eq!(current_version(&conn).expect("version"), 0);

        migrate(&conn).expect("migrate legacy");

        assert_eq!(current_version(&conn).expect("version"), schema_version());
        let started: i64 = conn
            .query_row(
                "SELECT started_at_ms FROM sessions WHERE id = ?1",
                ["legacy-session"],
                |row| row.get(0),
            )
            .expect("legacy row survived");
        assert_eq!(started, 42);
    }

    #[test]
    fn existing_glossary_terms_become_replacements() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(baseline_schema()).expect("baseline");
        conn.execute(
            "INSERT INTO glossary_terms
             (id, surface, canonical, language, scope, meeting_id, updated_at_ms)
             VALUES ('t1', 'униффи', 'UniFFI', 'ru', 'global', NULL, 0)",
            [],
        )
        .expect("insert");

        migrate(&conn).expect("migrate");

        let kind: i64 = conn
            .query_row("SELECT kind FROM glossary_terms WHERE id = 't1'", [], |r| {
                r.get(0)
            })
            .expect("kind");
        assert_eq!(kind, 1, "существующий термин остаётся заменой");
    }
}
