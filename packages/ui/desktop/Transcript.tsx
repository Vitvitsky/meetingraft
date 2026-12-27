import { useEffect, useRef, useState } from "react";
import {
  ArrowLeft,
  BookPlus,
  ChevronDown,
  Pencil,
  Play,
  Repeat,
  Square,
  AudioLines,
  Undo2,
} from "lucide-react";
import { Avatar, Button, Feedback, SearchField } from "../src";
import { invoke } from "./bridge";
import { useSegmentPlayer } from "./segmentPlayer";
import "./transcript.css";

type Row = {
  index: number;
  start: number;
  end: number;
  channel: string;
  speaker: string;
  text: string;
  original: string | null;
  audio: boolean;
};
type Data = {
  rows: Row[];
  speakers: { id: string; name: string }[];
  version: number;
  versions: number[];
  revision: string;
  prepare: boolean;
};
type Progress = { state: string; done: number; total: number };
type Action = "text" | "speaker" | "term";
type Change =
  | { kind: "text"; text: string }
  | { kind: "assign"; speaker: string }
  | { kind: "create" | "rename"; name: string }
  | {
      kind: "term";
      surface: string;
      canonical: string;
      language: string;
      global: boolean;
      replacement: boolean;
    };

function stamp(ms: number) {
  const s = Math.floor(ms / 1000);
  return [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60]
    .slice(s < 3600 ? 1 : 0)
    .map((v) => String(v).padStart(2, "0"))
    .join(":");
}

function RowForm({
  row,
  action,
  data,
  selected,
  save,
  cancel,
  busy,
  error,
}: {
  row: Row;
  action: Action;
  data: Data;
  selected: string;
  save: (value: Change) => void;
  cancel: () => void;
  busy: boolean;
  error: string;
}) {
  const [text, setText] = useState(row.text);
  const [speaker, choose] = useState(row.speaker);
  const [name, setName] = useState("");
  const [surface, heard] = useState(selected);
  const [canonical, write] = useState(selected);
  const [language, lang] = useState("ru");
  const [global, share] = useState(false);
  const [replacement, replace] = useState(false);
  const person = data.speakers.find((p) => p.id === row.speaker);
  const change: Change =
    action === "text"
      ? { kind: "text", text }
      : action === "term"
        ? { kind: "term", surface, canonical, global, language, replacement }
        : speaker === ":create"
          ? { kind: "create", name }
          : speaker === ":rename"
            ? { kind: "rename", name }
            : { kind: "assign", speaker };
  const disabled =
    action === "text"
      ? !text.trim() || text === row.text
      : action === "term"
        ? !surface.trim() || !canonical.trim()
        : speaker === row.speaker || (speaker.startsWith(":") && !name.trim());
  return (
    <form
      className="tr-form"
      onKeyDown={(e) => {
        if (e.key === "Escape" && !busy) cancel();
      }}
      onSubmit={(e) => {
        e.preventDefault();
        if (!disabled && !busy) save(change);
      }}
    >
      <fieldset disabled={busy}>
        {action === "text" ? (
          <>
            <label>
              Текст реплики
              <textarea
                autoFocus
                value={text}
                onChange={(e) => setText(e.target.value)}
                maxLength={20000}
                rows={4}
              />
            </label>
            {row.original !== null && (
              <>
                <small>Исходный текст · {row.original}</small>
                <Button variant="quiet" onClick={() => setText(row.original!)}>
                  <Undo2 />
                  Вернуть исходный текст
                </Button>
              </>
            )}
            <small>
              Правка сохранится в версии {data.version}. Ядро может добавить
              исправленное слово в подсказки для распознавания.
            </small>
          </>
        ) : action === "speaker" ? (
          <>
            <label>
              Кто говорил
              <select
                autoFocus
                value={speaker}
                onChange={(e) => {
                  choose(e.target.value);
                  setName(
                    e.target.value === ":rename" ? (person?.name ?? "") : "",
                  );
                }}
              >
                <option value="">Без имени</option>
                {data.speakers.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
                <option value=":create">Добавить спикера…</option>
                {person && (
                  <option value=":rename">
                    Переименовать во всей встрече…
                  </option>
                )}
              </select>
            </label>
            {speaker.startsWith(":") && (
              <label>
                Имя спикера
                <input
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  maxLength={100}
                />
              </label>
            )}
            <small>
              {speaker === ":rename"
                ? "Имя изменится во всех версиях этой встречи."
                : "Назначение изменится только у этой реплики. Аудиодорожка останется прежней."}
            </small>
          </>
        ) : (
          <>
            <div className="tr-grid">
              <label>
                Как распознано
                <input
                  autoFocus
                  maxLength={200}
                  value={surface}
                  onChange={(e) => heard(e.target.value)}
                  placeholder="эл эл эм"
                />
              </label>
              <label>
                Как писать
                <input
                  maxLength={200}
                  value={canonical}
                  onChange={(e) => write(e.target.value)}
                  placeholder="LLM"
                />
              </label>
              <label>
                Язык
                <select value={language} onChange={(e) => lang(e.target.value)}>
                  <option value="ru">Русский</option>
                  <option value="en">English</option>
                  <option value="es">Español</option>
                </select>
              </label>
              <label>
                Глоссарий
                <select
                  value={global ? "global" : "meeting"}
                  onChange={(e) => share(e.target.value === "global")}
                >
                  <option value="meeting">Эта встреча</option>
                  <option value="global">Все встречи</option>
                </select>
              </label>
            </div>
            <label className="tr-check">
              <input
                type="checkbox"
                checked={replacement}
                onChange={(e) => replace(e.target.checked)}
              />
              Заменять автоматически
            </label>
            <small>
              {replacement
                ? "Замена будет действовать при последующей нормализации текста."
                : "Подсказка распознавателю. Уже сохранённый текст не изменится."}
            </small>
          </>
        )}
        {error && <Feedback error message={error} />}
        <div className="tr-buttons">
          <Button onClick={cancel}>Отмена</Button>
          <Button type="submit" variant="primary" disabled={disabled}>
            {action === "term" ? "Добавить термин" : "Сохранить"}
          </Button>
        </div>
      </fieldset>
    </form>
  );
}

export function Transcript({
  id,
  title,
  initial,
  back,
}: {
  id: string;
  title: string;
  initial: number;
  back: () => void;
}) {
  const player = useSegmentPlayer(id);
  const [version, select] = useState(initial);
  const [data, set] = useState<Data>();
  const [error, fail] = useState("");
  const [notice, notify] = useState("");
  const [query, search] = useState("");
  const [filter, filterBy] = useState("");
  const [form, edit] = useState<{
    index: number;
    action: Action;
    selected: string;
  }>();
  const [busy, wait] = useState(false);
  const [progress, track] = useState<Progress>();
  const [poll, tick] = useState(0);
  const selected = useRef("");
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let current = true;
    let timer: number;
    async function read() {
      try {
        const p = await invoke<Progress | null>("editor_progress", {
          id,
          cancel: false,
        });
        if (!current) return;
        if (p && ["queued", "running"].includes(p.state)) {
          track(p);
          timer = window.setTimeout(read, 500);
          return;
        }
        track(undefined);
        if (p?.state === "failed")
          fail(
            "Не удалось подготовить версию. Проверьте аудио и модель Whisper.",
          );
        if (p?.state === "cancelled") notify("Подготовка отменена");
        const result = await invoke<Data>("editor_load", {
          id,
          version: p?.state === "succeeded" ? 0 : version,
        });
        if (current) {
          set(result);
          if (list.current) list.current.scrollTop = 0;
        }
      } catch (e) {
        if (current) {
          track(undefined);
          fail(String(e));
        }
      }
    }
    void read();
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [id, version, poll]);
  function changeVersion(next: number) {
    player.stop();
    search("");
    filterBy("");
    notify("");
    fail("");
    set(undefined);
    select(next);
    tick((v) => v + 1);
  }
  async function prepare() {
    if (!data) return;
    wait(true);
    fail("");
    notify("");
    try {
      await invoke("editor_prepare", { id, version: data.version });
      track({ state: "queued", done: 0, total: 0 });
      tick((v) => v + 1);
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  async function save(change: Change) {
    if (!form || !data) return;
    wait(true);
    fail("");
    try {
      const next = await invoke<Data>("editor_save", {
        id,
        version: data.version,
        index: form.index,
        revision: data.revision,
        change,
      });
      set(next);
      edit(undefined);
      requestAnimationFrame(() =>
        list.current
          ?.querySelector('[data-index="' + form.index + '"]')
          ?.scrollIntoView({ block: "nearest" }),
      );
      notify(
        change.kind === "term"
          ? "Термин добавлен в глоссарий"
          : "Изменения сохранены",
      );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function open(row: Row, action: Action) {
    fail("");
    notify("");
    edit({
      index: row.index,
      action,
      selected: action === "term" ? selected.current : "",
    });
    selected.current = "";
    requestAnimationFrame(() =>
      list.current
        ?.querySelector(".tr-form")
        ?.scrollIntoView({ block: "nearest" }),
    );
  }
  const locked = !!form || busy || !!progress;
  const filtered =
    data?.rows.filter(
      (row) =>
        (!filter || row.speaker === filter) &&
        row.text.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()),
    ) ?? [];
  const hasAudio = data?.rows.some((row) => row.audio);
  return (
    <main className="transcript">
      <div className="heading">
        <Button aria-label="К встрече" disabled={locked} onClick={back}>
          <ArrowLeft />
        </Button>
        <div className="tr-title">
          <small>Расшифровка</small>
          <h1 title={title}>{title}</h1>
        </div>
        {data && (
          <select
            disabled={locked}
            aria-label="Версия расшифровки"
            value={data.version}
            onChange={(e) => changeVersion(Number(e.target.value))}
          >
            {data.versions.map((v) => (
              <option key={v} value={v}>
                Версия {v}
              </option>
            ))}
          </select>
        )}
      </div>
      {error && !form && <Feedback error message={error} />}
      {notice && (
        <div className="tr-notice" role="status">
          {notice}
        </div>
      )}
      {progress ? (
        <div className="tr-empty">
          <h2>Разделяем запись на реплики</h2>
          <progress
            aria-label="Подготовка"
            max={progress.total || 1}
            value={progress.total ? progress.done : undefined}
          />
          <Button
            onClick={() =>
              invoke("editor_progress", { id, cancel: true }).catch((e) =>
                fail(String(e)),
              )
            }
          >
            Отменить подготовку
          </Button>
        </div>
      ) : !data ? (
        !error && <Feedback message="Загрузка расшифровки…" />
      ) : !data.rows.length ? (
        <div className="tr-empty">
          <AudioLines />
          <h2>В этой версии нет таймкодов</h2>
          {data.prepare ? (
            <>
              <p>
                Локальный Whisper распознает обе дорожки по отдельности.
                Появится новая версия с репликами и спикерами по каналам.
                Исходный текст сохранится.
              </p>
              <Button variant="primary" disabled={busy} onClick={prepare}>
                Подготовить редактор
              </Button>
            </>
          ) : (
            <p>
              {data.versions.length > 1
                ? "Проверьте другие версии расшифровки. "
                : ""}
              Для подготовки реплик нужна сохранённая аудиозапись и последняя
              версия.
            </p>
          )}
        </div>
      ) : (
        <>
          <div className="tr-bar">
            <SearchField
              label="Поиск по репликам"
              disabled={locked}
              value={query}
              onChange={(e) => {
                search(e.target.value);
                player.stop();
              }}
            />
            <select
              aria-label="Фильтр спикеров"
              disabled={locked}
              value={filter}
              onChange={(e) => {
                filterBy(e.target.value);
                player.stop();
              }}
            >
              <option value="">Все спикеры</option>
              {data.speakers.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
            {hasAudio && (
              <>
                <select
                  aria-label="Скорость воспроизведения"
                  value={player.speed}
                  onChange={(e) => player.setSpeed(Number(e.target.value))}
                >
                  {[0.75, 1, 1.25, 1.5, 2].map((n) => (
                    <option key={n} value={n}>
                      {n}×
                    </option>
                  ))}
                </select>
                <Button
                  aria-label="Повторять реплику"
                  aria-pressed={player.loop}
                  onClick={player.toggle}
                >
                  <Repeat />
                </Button>
              </>
            )}
          </div>
          {player.error && <Feedback error message={player.error} />}
          <div ref={list} className="tr-list">
            {!filtered.length && <Feedback message="Реплики не найдены" />}
            {filtered.map((row) => {
              const who =
                data.speakers.find((p) => p.id === row.speaker)?.name ||
                (row.channel === "mic" ? "Микрофон" : "Система");
              const playing = player.playing === row.index;
              const active = form?.index === row.index;
              return (
                <section
                  className="tr-row"
                  data-index={row.index}
                  key={row.index}
                  data-active={active || playing}
                >
                  <div className="tr-meta">
                    <Avatar
                      name={who}
                      tone={row.channel === "mic" ? "blue" : "purple"}
                    />
                    <Button
                      variant="quiet"
                      title="Изменить спикера"
                      aria-label={"Изменить спикера · " + who}
                      disabled={locked}
                      onClick={() => open(row, "speaker")}
                    >
                      {who}
                      <ChevronDown />
                    </Button>
                    <time>
                      {stamp(row.start)} – {stamp(row.end)}
                    </time>
                    {row.original !== null && <small>Исправлено</small>}
                    <span className="grow" />
                    {row.audio && (
                      <Button
                        aria-label={
                          playing ? "Остановить звук" : "Прослушать реплику"
                        }
                        title={playing ? "Остановить" : "Прослушать"}
                        onClick={() => player.play(data.version, row.index)}
                      >
                        {playing ? <Square /> : <Play />}
                      </Button>
                    )}
                    <Button
                      aria-label="Исправить текст"
                      title="Исправить текст"
                      disabled={locked}
                      onClick={() => open(row, "text")}
                    >
                      <Pencil />
                    </Button>
                    <Button
                      aria-label="В глоссарий"
                      title="Выделите термин в тексте или введите вручную"
                      disabled={locked}
                      onMouseDown={(e) => {
                        const sel = window.getSelection();
                        const el = e.currentTarget
                          .closest("section")
                          ?.querySelector("p");
                        selected.current =
                          sel &&
                          el?.contains(sel.anchorNode) &&
                          el.contains(sel.focusNode)
                            ? sel.toString().trim().slice(0, 200)
                            : "";
                      }}
                      onClick={() => open(row, "term")}
                    >
                      <BookPlus />
                    </Button>
                  </div>
                  <p>{row.text}</p>
                  {active && form && (
                    <RowForm
                      action={form.action}
                      row={row}
                      data={data}
                      busy={busy}
                      selected={form.selected}
                      save={save}
                      cancel={() => {
                        edit(undefined);
                        fail("");
                      }}
                      error={error}
                    />
                  )}
                </section>
              );
            })}
          </div>
        </>
      )}
    </main>
  );
}
