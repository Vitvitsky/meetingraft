import { SummaryCompare } from "./SummaryCompare";
import { CitedText } from "./Daily";
import { Summaries } from "./Summaries";
import { Dictionary } from "./Dictionary";
import { Lab } from "./Lab";
import { Transcript } from "./Transcript";
import { Recording, RecordButton, useRecording } from "./Recording";
import { invoke } from "./bridge";
import { Models } from "./Models";
import { useEffect, useState, type ReactNode } from "react";
import {
  AudioLines,
  Boxes,
  BookOpen,
  LockKeyhole,
  RefreshCw,
  FileText,
  FilePenLine,
  FlaskConical,
  NotebookPen,
  PanelsTopLeft,
} from "lucide-react";
import { Badge, Button, MeetingRow, SearchField, Feedback } from "../src";
import { Cover } from "../src/Hybrid";
import "./library.css";

interface Meeting {
  id: string;
  title: string;
  startedAt: number;
  duration: number | null;
  hasFinal: boolean;
  hasAudio?: boolean;
  editableVersion?: number | null;
  artifactCount: number;
  audioDeleted: boolean;
}
interface Detail {
  channels: string[];
  documents: {
    version?: number | null;
    artifact?: string;
    fingerprint?: string;
    created?: number;
    title: string;
    body: string;
    stale: boolean;
    playback?: number | null;
    brief_version?: number | null;
    template?: string | null;
  }[];
}

const day = new Intl.DateTimeFormat("ru-RU", {
  day: "numeric",
  month: "long",
  year: "numeric",
});
const time = new Intl.DateTimeFormat("ru-RU", {
  hour: "2-digit",
  minute: "2-digit",
});
const title = (m: Meeting) =>
  m.title.trim() || "Встреча в " + time.format(m.startedAt);
function duration(ms: number | null) {
  if (ms === null) return "Без времени окончания";
  const seconds = Math.floor(ms / 1000);
  return [
    Math.floor(seconds / 3600),
    Math.floor(seconds / 60) % 60,
    seconds % 60,
  ]
    .slice(seconds >= 3600 ? 0 : 1)
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
}
function Details({
  meeting: m,
  preferred,
  models,
  added,
  edit,
}: {
  meeting: Meeting;
  preferred?: number | null;
  models: () => void;
  added: () => void;
  edit: (version: number) => void;
}) {
  const [notice, setNotice] = useState(false);
  const [saved, savedId] = useState("");
  const [detail, setDetail] = useState<Detail>();
  const [error, setError] = useState(false);
  const [index, select] = useState(0);
  useEffect(() => {
    let current = true;
    invoke<Detail>("library_detail", { id: m.id })
      .then((result) => {
        if (!current) return;
        setDetail(result);
        const first = result.documents.findIndex((d) =>
          saved
            ? d.artifact === saved
            : preferred != null
              ? d.version === preferred
              : d.body.trim(),
        );
        select(Math.max(0, first));
      })
      .catch(() => {
        if (current) setError(true);
      });
    return () => {
      current = false;
    };
  }, [m.id, preferred, saved]);
  const doc = detail?.documents[index];
  const newest = detail?.documents.find(
    (d) => d.version != null && d.fingerprint,
  );
  function onSaved(key: string | null) {
    added();
    setNotice(!key);
    if (key) savedId(key);
  }
  return (
    <section
      className="library-detail"
      data-ready={!!detail}
      aria-label="Выбранная встреча"
    >
      <Cover>
        <b>
          {day.format(m.startedAt)}　·　{time.format(m.startedAt)}
        </b>
      </Cover>
      <h2>{title(m)}</h2>
      <div className="flex items-center flex-wrap gap-2">
        <time>{duration(m.duration)}</time>
        {m.audioDeleted ? (
          <Badge>Запись удалена</Badge>
        ) : (
          detail &&
          (detail.channels.length ? (
            detail.channels.map((ch) => (
              <Badge key={ch}>
                {ch === "mic"
                  ? "Микрофон"
                  : ch === "system"
                    ? "Система"
                    : "Другой канал"}
              </Badge>
            ))
          ) : (
            <Badge>Нет аудиодорожек</Badge>
          ))
        )}
      </div>
      {error ? (
        <Feedback
          error
          message="Не удалось загрузить встречу. Обновите список."
        />
      ) : !detail ? (
        <Feedback message="Загрузка встречи…" />
      ) : !doc ? (
        <Feedback message="Нет сохранённого текста" />
      ) : (
        <>
          <select
            aria-label="Материал встречи"
            value={index}
            onChange={(e) => select(Number(e.target.value))}
          >
            {detail.documents.map((d, i) => (
              <option key={i} value={i}>
                {d.title}
                {d.created
                  ? " · " + new Date(d.created).toLocaleString("ru-RU")
                  : ""}
                {d.body.trim() ? "" : " · пусто"}
                {d.stale ? " · устарело" : ""}
              </option>
            ))}
          </select>
          <SummaryCompare
            key={index}
            id={m.id}
            docs={detail.documents}
            selected={doc.artifact}
          />
          {doc.version != null && m.duration !== null && (
            <div className="flex items-center flex-wrap gap-2">
              <Button
                className="open-editor"
                variant="primary"
                onClick={() => edit(doc.version!)}
              >
                <FilePenLine />
                Редактор расшифровки
              </Button>
              {doc.fingerprint && doc.body.trim() && (
                <Summaries
                  key={doc.version}
                  audio={!!detail?.channels.length}
                  version={doc.version}
                  id={m.id}
                  fingerprint={doc.fingerprint}
                  models={models}
                  saved={onSaved}
                />
              )}
            </div>
          )}
          {notice && (
            <Feedback message="Документ сохранён. Обновите список встреч, чтобы увидеть его." />
          )}
          {doc.stale && (
            <div className="flex items-center flex-wrap gap-2">
              <Feedback message="Материал создан по предыдущему тексту расшифровки." />
              {doc.template && newest?.version && newest.fingerprint && (
                <Summaries
                  key={doc.artifact}
                  regenerate={doc.template}
                  audio={!!detail?.channels.length}
                  version={newest.version}
                  fingerprint={newest.fingerprint}
                  id={m.id}
                  models={models}
                  saved={onSaved}
                />
              )}
            </div>
          )}
          {doc.body.trim() ? (
            <article className="library-body" key={index} tabIndex={0}>
              {doc.playback && detail?.channels.length ? (
                <CitedText id={m.id} version={doc.playback} text={doc.body} />
              ) : (
                doc.body
              )}
            </article>
          ) : (
            <Feedback message="В этой версии нет текста" />
          )}
        </>
      )}
    </section>
  );
}

export function Library({
  tools,
  showDemo,
}: {
  tools: ReactNode;
  showDemo: () => void;
}) {
  const recorder = useRecording();
  const recording = !!recorder.report && recorder.report.status !== "idle";
  const [meetings, setMeetings] = useState<Meeting[]>([]);
  const [selected, select] = useState("");
  const [query, search] = useState("");
  const [lab, showLab] = useState(false);
  const [labBusy, setLabBusy] = useState(false);
  const [dictionary, showDictionary] = useState(false);
  const [models, setModels] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [editor, openEditor] = useState<{
    meeting: Meeting;
    version: number;
  }>();
  const locked = labBusy || !!editor || dirty || recording || recorder.busy;
  const [filter, setFilter] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [refresh, reload] = useState(0);
  useEffect(() => {
    let current = true;
    setLoading(true);
    invoke<Meeting[]>("library_list")
      .then((list) => {
        if (!current) return;
        setMeetings(list);
        setError("");
      })
      .catch((e) => {
        if (current)
          setError(typeof e === "string" ? e : "Не удалось открыть библиотеку");
      })
      .finally(() => {
        if (current) setLoading(false);
      });
    return () => {
      current = false;
    };
  }, [refresh]);
  const match = query.toLocaleLowerCase().trim();
  const visible = meetings.filter(
    (m) =>
      (filter === 0 ||
        (filter === 1
          ? m.hasFinal
          : filter === 2
            ? m.artifactCount > 0
            : m.editableVersion != null)) &&
      (
        title(m) +
        " " +
        day.format(m.startedAt) +
        " " +
        time.format(m.startedAt)
      )
        .toLocaleLowerCase()
        .includes(match),
  );
  const chosen = visible.find((m) => m.id === selected) ?? visible[0];
  const groups = new Map<string, Meeting[]>();
  for (const m of visible) {
    const date = day.format(m.startedAt);
    if (!groups.has(date)) groups.set(date, []);
    groups.get(date)!.push(m);
  }
  const filters = [
    ["Все встречи", AudioLines, meetings.length],
    ["С финалом", FileText, meetings.filter((m) => m.hasFinal).length],
    [
      "С материалами",
      NotebookPen,
      meetings.filter((m) => m.artifactCount > 0).length,
    ],
    [
      "С репликами",
      FilePenLine,
      meetings.filter((m) => m.editableVersion != null).length,
    ],
  ] as const;
  return (
    <div className="hybrid library" lang="ru">
      <header>
        <AudioLines />
        <strong>MeetingRaft</strong>
        <span className="grow" />
        <LockKeyhole />
        <small>Локально</small>
        {tools}
      </header>
      <div className="layout">
        <nav aria-label="Библиотека и настройки">
          {filters.map(([label, Icon, count], i) => (
            <button
              key={i}
              disabled={locked}
              aria-pressed={
                !lab && !dictionary && !recording && !models && i === filter
              }
              onClick={() => {
                showDictionary(false);
                showLab(false);
                setModels(false);
                setFilter(i);
              }}
            >
              <Icon />
              {label}
              <time>{count}</time>
            </button>
          ))}
          <span className="grow" />
          <button
            aria-pressed={lab}
            disabled={locked || loading}
            onClick={() => {
              setModels(false);
              showDictionary(false);
              showLab(true);
            }}
          >
            <FlaskConical />
            Лаборатория
          </button>
          <button
            aria-pressed={dictionary}
            disabled={locked || loading}
            onClick={() => {
              showLab(false);
              setModels(false);
              showDictionary(true);
            }}
          >
            <BookOpen />
            Глоссарий
          </button>
          <button
            disabled={locked && !models}
            aria-pressed={models}
            onClick={() => {
              showDictionary(false);
              showLab(false);
              setModels(true);
            }}
          >
            <Boxes />
            Модели
          </button>
          <button disabled={locked} onClick={showDemo}>
            <PanelsTopLeft />
            Демо UI Kit
          </button>
        </nav>
        {recording ? (
          <Recording
            control={recorder}
            back={(id) => {
              setFilter(0);
              search("");
              select(id);
              reload((v) => v + 1);
            }}
          />
        ) : editor ? (
          <Transcript
            id={editor.meeting.id}
            title={title(editor.meeting)}
            initial={editor.version}
            back={() => {
              openEditor(undefined);
              reload((v) => v + 1);
            }}
          />
        ) : lab ? (
          <Lab
            recordings={meetings
              .filter((m) => m.hasAudio)
              .map((m) => ({
                id: m.id,
                label:
                  day.format(m.startedAt) +
                  " · " +
                  time.format(m.startedAt) +
                  " · " +
                  title(m),
              }))}
            selected={chosen?.id}
            onBusy={setLabBusy}
          />
        ) : dictionary ? (
          <Dictionary
            onDirty={setDirty}
            meetings={meetings.map((m) => ({
              id: m.id,
              label:
                day.format(m.startedAt) +
                " · " +
                time.format(m.startedAt) +
                " · " +
                title(m),
            }))}
          />
        ) : models ? (
          <Models onDirty={setDirty} />
        ) : (
          <main>
            <div className="heading">
              <h1>Встречи</h1>
              <span className="grow" />{" "}
              {recorder.report && <RecordButton control={recorder} />}
              <Button onClick={() => reload((v) => v + 1)} disabled={loading}>
                <RefreshCw />
                Обновить
              </Button>
            </div>
            {recorder.warning && <Feedback error message={recorder.warning} />}
            {error && (
              <Feedback
                error
                message={
                  error + (meetings.length ? " Показан предыдущий список." : "")
                }
              />
            )}
            {loading ? (
              <Feedback message="Читаем локальную библиотеку…" />
            ) : meetings.length === 0 ? (
              !error && <Feedback message="Пока нет сохранённых встреч" />
            ) : (
              <div className="library-columns">
                <section className="library-index">
                  <SearchField
                    label="Название, дата или время"
                    value={query}
                    onChange={(e) => search(e.target.value)}
                  />
                  <div className="library-rows" key={filter + query}>
                    {[...groups].map(([date, items]) => (
                      <section key={date}>
                        <h4>{date}</h4>
                        {items.map((m) => (
                          <MeetingRow
                            key={m.id}
                            selected={chosen?.id === m.id}
                            name={title(m)}
                            meta={
                              time.format(m.startedAt) +
                              "　·　" +
                              duration(m.duration)
                            }
                            icon={
                              m.artifactCount
                                ? NotebookPen
                                : m.hasFinal
                                  ? FileText
                                  : AudioLines
                            }
                            tone={
                              m.artifactCount
                                ? "green"
                                : m.hasFinal
                                  ? "blue"
                                  : "purple"
                            }
                            onSelect={() => select(m.id)}
                          />
                        ))}
                      </section>
                    ))}
                  </div>
                </section>
                {chosen ? (
                  <Details
                    key={chosen.id}
                    meeting={chosen}
                    models={() => setModels(true)}
                    added={() =>
                      setMeetings((list) =>
                        list.map((row) =>
                          row.id === chosen.id
                            ? { ...row, artifactCount: row.artifactCount + 1 }
                            : row,
                        ),
                      )
                    }
                    preferred={filter === 3 ? chosen.editableVersion : null}
                    edit={(version) => {
                      select(chosen.id);
                      openEditor({ meeting: chosen, version });
                    }}
                  />
                ) : (
                  <Feedback message="Нет совпадений" />
                )}
              </div>
            )}
          </main>
        )}
      </div>
    </div>
  );
}
