import { useEffect, useRef, useState } from "react";
import {
  ArrowLeft,
  Scissors,
  Trash2,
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
import { BatchOptions, type Snapshot } from "./Models";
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
  manual: boolean;
  duplicate: boolean;
};
type Data = {
  rows: Row[];
  speakers: { id: string; name: string }[];
  version: number;
  versions: number[];
  revision: string;
  prepare: boolean;
  reprocess: boolean;
  body: string;
};
type Progress = { error?: string; state: string; done: number; total: number };
type Action = "delete" | "split" | "text" | "speaker" | "term";
type Change =
  | { kind: "delete" }
  | { kind: "split"; at: number; left: string; right: string; speaker: string }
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
  const words = row.text.trim().split(/\s+/);
  const mid = Math.ceil(words.length / 2);
  const [left, setLeft] = useState(words.slice(0, mid).join(" "));
  const [right, setRight] = useState(words.slice(mid).join(" "));
  const duration = row.end - row.start;
  const [seconds, setSeconds] = useState(
    String(Math.floor(duration / 2) / 1000),
  );
  const offset = Math.round(Number(seconds) * 1000);
  const change: Change =
    action === "delete"
      ? { kind: "delete" }
      : action === "split"
        ? { kind: "split", left, right, speaker, at: row.start + offset }
        : action === "text"
          ? { kind: "text", text }
          : action === "term"
            ? {
                kind: "term",
                surface,
                canonical,
                global,
                language,
                replacement,
              }
            : speaker === ":create"
              ? { kind: "create", name }
              : speaker === ":rename"
                ? { kind: "rename", name }
                : { kind: "assign", speaker };
  const disabled =
    action === "delete"
      ? false
      : action === "split"
        ? !left.trim() || !right.trim() || !(offset > 0 && offset < duration)
        : action === "text"
          ? !text.trim() || text === row.text
          : action === "term"
            ? !surface.trim() || !canonical.trim()
            : speaker === row.speaker ||
              (speaker.startsWith(":") && !name.trim());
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
        {action === "delete" ? (
          <div>
            Удалить реплику из расшифровки? Аудио и версия {data.version}{" "}
            сохранятся. После повторного распознавания реплика может вернуться.
          </div>
        ) : action === "split" ? (
          <>
            <div className="tr-grid">
              <label>
                Первая часть · {person?.name || "тот же спикер"}
                <textarea
                  autoFocus
                  rows={3}
                  value={left}
                  maxLength={20000}
                  onChange={(e) => setLeft(e.target.value)}
                />
              </label>
              <label>
                Вторая часть
                <textarea
                  rows={3}
                  value={right}
                  maxLength={20000}
                  onChange={(e) => setRight(e.target.value)}
                />
              </label>
              <label>
                Граница от начала, с
                <input
                  type="number"
                  step="0.001"
                  min="0.001"
                  max={(duration - 1) / 1000}
                  value={seconds}
                  onChange={(e) => setSeconds(e.target.value)}
                />
              </label>
              <label>
                Второй спикер
                <select
                  value={speaker}
                  onChange={(e) => choose(e.target.value)}
                >
                  <option value="">Не назначен</option>
                  {data.speakers.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <small>
              Длина реплики — {duration / 1000} с. Проверьте текст и границу
              перед сохранением новой версии.
            </small>
          </>
        ) : action === "text" ? (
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
            {action === "delete"
              ? "Удалить"
              : action === "split"
                ? "Разделить"
                : action === "term"
                  ? "Добавить термин"
                  : "Сохранить"}
          </Button>
        </div>
      </fieldset>
    </form>
  );
}

function Compare({ id, data }: { id: string; data: Data }) {
  const options = data.versions.filter((v) => v !== data.version);
  const [version, select] = useState(options[0]);
  const [other, show] = useState<Data>();
  const [error, fail] = useState("");
  const [only, toggle] = useState(true);
  useEffect(() => {
    let active = true;
    show(undefined);
    fail("");
    invoke<Data>("editor_load", { id, version })
      .then((value) => {
        if (active) show(value);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, version]);
  const pairs = new Map<string, { start: number; before?: Row; after?: Row }>();
  function add(row: Row, side: "before" | "after") {
    const key = [row.channel, row.start, row.end].join("/");
    pairs.set(key, { ...pairs.get(key), start: row.start, [side]: row });
  }
  const timed = !!other?.rows.length && !!data.rows.length;
  if (timed) {
    other?.rows.forEach((r) => add(r, "before"));
    data.rows.forEach((r) => add(r, "after"));
  }
  const rows = Array.from(pairs.entries()).sort(
    (a, b) => a[1].start - b[1].start,
  );
  function cell(r: Row | undefined, d: Data) {
    return r ? (
      <div>
        <small>
          {stamp(r.start)} – {stamp(r.end)} ·{" "}
          {d.speakers.find((p) => p.id === r.speaker)?.name ||
            (r.channel === "mic" ? "Микрофон" : "Система")}
        </small>
        <p>{r.text}</p>
      </div>
    ) : (
      <div aria-label="Нет реплики">—</div>
    );
  }
  return (
    <>
      <div className="tr-bar">
        <select
          aria-label="С чем сравнить"
          value={version}
          onChange={(e) => select(Number(e.target.value))}
        >
          {options.map((v) => (
            <option key={v} value={v}>
              Версия {v}
            </option>
          ))}
        </select>
        <span>→ Версия {data.version}</span>
        {timed && (
          <label className="tr-check">
            <input
              type="checkbox"
              checked={only}
              onChange={(e) => toggle(e.target.checked)}
            />{" "}
            Только различия
          </label>
        )}
      </div>
      <div className="tr-list tr-compare">
        {error ? (
          <Feedback error message={error} />
        ) : !other ? (
          <Feedback message="Загрузка версии…" />
        ) : !timed ? (
          <div className="tr-grid">
            <p>{other.body}</p>
            <p>{data.body}</p>
          </div>
        ) : (
          <>
            <small>
              Сравнение по каналу и точным границам. При сдвиге времени реплики
              показаны отдельно.
            </small>
            {rows.every(
              ([, r]) =>
                r.before?.text === r.after?.text &&
                r.before?.speaker === r.after?.speaker,
            ) &&
              only && <Feedback message="Различий нет" />}
            {rows.map(([key, { before, after }]) => {
              const changed =
                before?.text !== after?.text ||
                before?.speaker !== after?.speaker;
              return changed || !only ? (
                <div key={key} className="tr-grid" data-changed={changed}>
                  {cell(before, other)}
                  {cell(after, data)}
                </div>
              ) : null;
            })}
          </>
        )}
      </div>
    </>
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
  const [duplicates, flag] = useState(false);
  const [compare, toggle] = useState(false);
  const [confirm, ask] = useState(false);
  const [catalog, store] = useState<Snapshot>();
  const [model, choose] = useState("");
  const [catalogError, catalogFail] = useState("");
  useEffect(() => {
    let alive = true;
    invoke<Snapshot>("model_settings_load")
      .then((s) => {
        if (alive) {
          store(s);
          choose(s.settings.batch);
        }
      })
      .catch((e) => {
        if (alive) catalogFail(String(e));
      });
    return () => {
      alive = false;
    };
  }, []);
  const renderPicker = () =>
    catalog ? (
      <label className="tr-engine">
        Модель для этой версии
        <select
          disabled={busy}
          value={model}
          onChange={(e) => choose(e.target.value)}
        >
          <BatchOptions snapshot={catalog} value={model} />
        </select>
      </label>
    ) : catalogError ? (
      <Feedback error message={catalogError} />
    ) : null;
  const unavailable =
    !catalog ||
    !(
      catalog.inventory.whisper.includes(model) ||
      catalog.external?.includes(model) ||
      (["auto", "whisper"].includes(model) && catalog.inventory.automatic)
    );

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
            p.error ||
              "Не удалось подготовить версию. Проверьте аудио и модель.",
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
    flag(false);
    toggle(false);
    ask(false);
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
      player.stop();
      await invoke("editor_prepare", {
        model,
        id,
        version: data.version,
        revision: data.revision,
      });
      ask(false);
      flag(false);
      filterBy("");
      search("");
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
      if (next.version !== data.version) {
        player.stop();
        flag(false);
        filterBy("");
        search("");
      }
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
    player.stop();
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
  const count = data?.rows.filter((r) => r.duplicate).length || 0;
  const latest = data?.versions[0] === data?.version;
  const locked = confirm || !!form || busy || !!progress;
  const filtered =
    data?.rows.filter(
      (row) =>
        (!duplicates || row.duplicate) &&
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
        {data && data.versions.length > 1 && (
          <Button
            disabled={locked}
            aria-pressed={compare}
            onClick={() => {
              player.stop();
              toggle(!compare);
              notify("");
            }}
          >
            {compare ? "К репликам" : "Сравнить версии"}
          </Button>
        )}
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
      ) : compare ? (
        <Compare key={data.version} id={id} data={data} />
      ) : !data.rows.length ? (
        <div className="tr-empty">
          <AudioLines />
          <h2>В этой версии нет таймкодов</h2>
          {data.prepare ? (
            <>
              <p>
                Локальная модель распознает обе дорожки по отдельности. Появится
                новая версия с репликами и спикерами по каналам. Исходный текст
                сохранится.
              </p>
              {renderPicker()}
              <Button
                variant="primary"
                disabled={busy || unavailable}
                onClick={prepare}
              >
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
          {confirm ? (
            <div className="tr-confirm">
              <strong>Повторная обработка с подавлением эха</strong>
              <p>
                Локальная модель заново распознает обе дорожки. Ручные правки и
                назначения спикеров сохранятся. Удалённые фразы могут вернуться
                из аудио. Версия {data.version} останется доступна.
              </p>
              {renderPicker()}
              <div className="tr-buttons">
                <Button disabled={busy} onClick={() => ask(false)}>
                  Отмена
                </Button>
                <Button
                  disabled={busy || unavailable}
                  variant="primary"
                  onClick={prepare}
                >
                  Создать версию
                </Button>
              </div>
            </div>
          ) : (
            <div className="tr-bar">
              {latest && (
                <Button
                  disabled={locked}
                  onClick={async () => {
                    wait(true);
                    fail("");
                    notify("");
                    player.stop();
                    try {
                      const next = await invoke<Data>("editor_glossary", {
                        id,
                        version: data.version,
                        revision: data.revision,
                      });
                      set(next);
                      flag(false);
                      filterBy("");
                      search("");
                      notify("Замены применены. Исходная версия сохранена.");
                    } catch (e) {
                      fail(String(e));
                    } finally {
                      wait(false);
                    }
                  }}
                >
                  Применить глоссарий
                </Button>
              )}
              {data.reprocess && (
                <Button
                  disabled={locked}
                  onClick={() => {
                    player.stop();
                    ask(true);
                    notify("");
                    fail("");
                  }}
                >
                  <AudioLines />
                  Повторная обработка
                </Button>
              )}
              {(count > 0 || duplicates) && (
                <Button
                  aria-pressed={duplicates}
                  disabled={locked}
                  onClick={() => {
                    player.stop();
                    flag(!duplicates);
                  }}
                >
                  Дубли · {count}
                </Button>
              )}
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
          )}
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
                  data-duplicate={row.duplicate}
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
                    {row.manual && <small>Вручную</small>}
                    {row.duplicate && <mark>Возможный дубль</mark>}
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
                    {latest && (
                      <>
                        <Button
                          disabled={locked || row.end - row.start < 2}
                          title="Разделить реплику"
                          aria-label="Разделить реплику"
                          onClick={() => open(row, "split")}
                        >
                          <Scissors />
                        </Button>
                        <Button
                          disabled={locked || data.rows.length === 1}
                          title="Удалить реплику"
                          aria-label="Удалить реплику"
                          onClick={() => open(row, "delete")}
                        >
                          <Trash2 />
                        </Button>
                      </>
                    )}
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
