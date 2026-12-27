import { useEffect, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  FlaskConical,
  Play,
  Square,
  Repeat,
  Trash2,
  Undo2,
} from "lucide-react";
import { Button, Badge, Comparison, Feedback, Modal } from "../src";
import { invoke } from "./bridge";
import { useSegmentPlayer } from "./segmentPlayer";
import "./lab.css";

type Recording = { id: string; label: string };
type Summary = {
  id: string;
  created: number;
  models: string[];
  count: number;
  chosen: number;
  preview: boolean;
};
type Catalog = { invalid: number; models: string[]; history: Summary[] };
type Progress = {
  meeting: string;
  model: string;
  done: number;
  total: number;
  running: boolean;
  cancel: boolean;
  error: string;
  run: string;
};
type Row = {
  channel: string;
  start: number;
  end: number;
  texts: string[];
  choice: number | null;
};
type Run = {
  id: string;
  meeting: string;
  language: string;
  created: number;
  preview: boolean;
  models: string[];
  elapsed: number[];
  rows: Row[];
};
const name = (m: string) => (m === "gigaam" ? "GigaAM v3" : "Whisper " + m);
const date = (ms: number) => new Date(ms).toLocaleString("ru-RU");
const stamp = (ms: number) =>
  [
    Math.floor(ms / 3600000),
    Math.floor(ms / 60000) % 60,
    Math.floor(ms / 1000) % 60,
  ]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
const channel = (r: Row) => (r.channel === "mic" ? "Микрофон" : "Система");

function Results({
  run,
  back,
  onBusy,
}: {
  run: Run;
  back: () => void;
  onBusy: (busy: boolean) => void;
}) {
  const player = useSegmentPlayer(run.meeting);
  const [rows, set] = useState(run.rows);
  const [index, focus] = useState(
    Math.max(
      0,
      rows.findIndex((r) => r.choice === null),
    ),
  );
  const [saving, wait] = useState(false);
  const [error, fail] = useState("");
  const [only, filter] = useState(false);
  const [summary, view] = useState(false);
  const [confirm, ask] = useState(false);
  const row = rows[index];
  const differences = rows
    .map((r, i) => (new Set(r.texts).size > 1 ? i : -1))
    .filter((i) => i >= 0);
  const visible = only ? differences : rows.map((_, i) => i);
  const pos = visible.indexOf(index);
  const count = rows.filter((r) => r.choice !== null).length;
  const args = { id: run.meeting, run: run.id };
  function step(i: number) {
    player.stop();
    focus(i);
    fail("");
  }
  async function choose(choice: number | null) {
    if (saving || choice === row.choice) return;
    wait(true);
    onBusy(true);
    fail("");
    try {
      await invoke("lab_choose", { ...args, index, choice });
      set(rows.map((r, i) => (i === index ? { ...r, choice } : r)));
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      onBusy(false);
    }
  }
  async function remove() {
    wait(true);
    onBusy(true);
    fail("");
    try {
      await invoke("lab_delete", args);
      back();
    } catch (e) {
      fail(String(e));
      ask(false);
    } finally {
      wait(false);
      onBusy(false);
    }
  }
  return (
    <>
      <div className="lab-flex">
        <Button disabled={saving} onClick={back}>
          <ChevronLeft />К прогонам
        </Button>
        <small>
          {date(run.created)} · {run.language.toUpperCase()} ·{" "}
          {run.preview ? "Первые 5" : "Вся запись"}
        </small>
        <span className="grow" />
        <Button
          disabled={saving}
          onClick={() => {
            player.stop();
            view(!summary);
          }}
        >
          {summary ? "Сравнение" : "Собранный текст"}
        </Button>
        <Modal
          title="Удалить прогон?"
          description="Результаты моделей и ваш выбор в этом прогоне будут удалены. Запись и исходная расшифровка сохранятся."
          trigger={
            <Button disabled={saving} aria-label="Удалить прогон">
              <Trash2 />
            </Button>
          }
          open={confirm}
          onOpenChange={ask}
          closeLabel="Закрыть"
        >
          <Button variant="danger" disabled={saving} onClick={remove}>
            Удалить результаты
          </Button>
        </Modal>
      </div>
      <div className="lab-score">
        <div className="lab-flex">
          <strong>
            Выбрано {count} из {rows.length}
          </strong>
          <span className="grow" />
          <small>Выборы · время прогона</small>
        </div>
        <progress max={rows.length} value={count} />
        <div className="lab-flex">
          {run.models.map((m, i) => (
            <span key={m}>
              {name(m)} <b>{rows.filter((r) => r.choice === i).length}</b> ·{" "}
              {(run.elapsed[i] / 1000).toFixed(1)} с
            </span>
          ))}
        </div>
      </div>
      {error && <Feedback error message={error} />}
      {summary ? (
        <>
          <p>
            Здесь только выбранные реплики. Исходная расшифровка не меняется.
          </p>
          <textarea
            readOnly
            aria-label="Собранный текст"
            rows={12}
            value={rows
              .flatMap((r) =>
                r.choice === null
                  ? []
                  : [
                      stamp(r.start) +
                        " · " +
                        channel(r) +
                        "\n" +
                        (r.texts[r.choice] || "[Речь не распознана]"),
                    ],
              )
              .join("\n\n")}
            placeholder="Выберите варианты в сравнении"
          />
        </>
      ) : (
        <>
          <div className="lab-flex">
            <Button
              aria-label="Предыдущая реплика"
              disabled={!pos || saving}
              onClick={() => step(visible[pos - 1])}
            >
              <ChevronLeft />
            </Button>
            <select
              aria-label="Реплика"
              disabled={saving}
              value={index}
              onChange={(e) => step(Number(e.target.value))}
            >
              {visible.map((i) => (
                <option key={i} value={i}>
                  {rows[i].choice !== null ? "✓ " : ""}
                  {i + 1} · {stamp(rows[i].start)} · {channel(rows[i])}
                </option>
              ))}
            </select>
            <Button
              aria-label="Следующая реплика"
              disabled={pos === visible.length - 1 || saving}
              onClick={() => step(visible[pos + 1])}
            >
              <ChevronRight />
            </Button>
            <span className="grow" />
            <label>
              <input
                type="checkbox"
                checked={only}
                disabled={saving || !differences.length}
                onChange={(e) => {
                  filter(e.target.checked);
                  if (e.target.checked && !differences.includes(index))
                    step(differences[0]);
                }}
              />{" "}
              Только различия · {differences.length}
            </label>
          </div>
          <div className="lab-flex lab-player">
            <Button
              variant="primary"
              onClick={() => player.play(run.id, index)}
            >
              {player.playing === index ? (
                <>
                  <Square />
                  Остановить
                </>
              ) : (
                <>
                  <Play />
                  Прослушать
                </>
              )}
            </Button>
            <time>
              {stamp(row.start)} – {stamp(row.end)}
            </time>
            <Badge>{channel(row)}</Badge>
            <span className="grow" />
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
              aria-pressed={player.loop}
              aria-label="Повторять реплику"
              onClick={player.toggle}
            >
              <Repeat />
            </Button>
          </div>
          {player.error && <Feedback error message={player.error} />}
          <div className="lab-flex">
            <h2>Какой вариант точнее?</h2>
            <span className="grow" />
            {row.choice !== null && (
              <Button
                disabled={saving}
                variant="quiet"
                onClick={() => choose(null)}
              >
                <Undo2 />
                Снять выбор
              </Button>
            )}
          </div>
          <div className="lab-choices" aria-busy={saving}>
            {row.texts.map((text, i) => (
              <Comparison
                key={i}
                model={name(run.models[i])}
                duration=""
                selected={row.choice === i}
                onSelect={() => choose(i)}
              >
                {text ? (
                  text
                    .split(/(\s+)/u)
                    .map((w, j) =>
                      !w.trim() ||
                      row.texts.every((t) => t.split(/\s+/u).includes(w)) ? (
                        w
                      ) : (
                        <mark key={j}>{w}</mark>
                      ),
                    )
                ) : (
                  <em>Речь не распознана</em>
                )}
              </Comparison>
            ))}
          </div>
          <div className="lab-flex">
            <small role="status">
              {saving
                ? "Сохраняем…"
                : row.choice !== null
                  ? "Выбор сохранён на этом устройстве"
                  : "Нажмите на вариант, чтобы сохранить выбор."}
            </small>
            <span className="grow" />
            <Button
              disabled={saving || count === rows.length}
              onClick={() => {
                filter(false);
                const next = rows.findIndex(
                  (r, i) => i > index && r.choice === null,
                );
                step(
                  next >= 0 ? next : rows.findIndex((r) => r.choice === null),
                );
              }}
            >
              К невыбранной
              <ChevronRight />
            </Button>
          </div>
        </>
      )}
    </>
  );
}

export function Lab({
  recordings,
  selected,
  onBusy,
}: {
  recordings: Recording[];
  selected?: string;
  onBusy: (busy: boolean) => void;
}) {
  const [id, select] = useState(
    recordings.find((m) => m.id === selected)?.id ?? recordings[0]?.id ?? "",
  );
  const [catalog, set] = useState<Catalog>();
  const [ids, pick] = useState<string[]>([]);
  const [language, lang] = useState("ru");
  const [preview, limit] = useState(true);
  const [progress, track] = useState<Progress>();
  const [run, show] = useState<Run>();
  const [busy, wait] = useState(false);
  const [error, fail] = useState("");
  const [revision, reload] = useState(0);
  const [poll, tick] = useState(0);
  useEffect(() => {
    if (!id) return;
    let active = true;
    set(undefined);
    invoke<Catalog>("lab_catalog", { id })
      .then((c) => {
        if (active) {
          set(c);
          pick(c.models.filter((m) => m !== "gigaam" || language === "ru"));
        }
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, revision]);
  useEffect(() => {
    let active = true;
    let following = poll > 0;
    let timer: number;
    async function status() {
      try {
        const p = await invoke<Progress>("lab_status", { cancel: false });
        if (!active) return;
        if (p.running) {
          following = true;
          select(p.meeting);
          track(p);
          onBusy(true);
          timer = window.setTimeout(status, 400);
          return;
        }
        track(undefined);
        if (following) {
          if (p.error) fail(p.error);
          else if (p.run) {
            const result = await invoke<Run>("lab_run", {
              id: p.meeting,
              run: p.run,
            });
            if (active) show(result);
          }
        }
      } catch (e) {
        if (active) {
          fail(String(e));
          track(undefined);
        }
      }
      if (active) {
        onBusy(false);
        wait(false);
      }
    }
    void status();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [poll]);
  async function start() {
    wait(true);
    onBusy(true);
    fail("");
    try {
      await invoke("lab_start", {
        request: { id, models: ids, language, preview },
      });
      tick((v) => v + 1);
    } catch (e) {
      fail(String(e));
      onBusy(false);
      wait(false);
    }
  }
  async function open(key: string) {
    wait(true);
    onBusy(true);
    fail("");
    try {
      show(await invoke<Run>("lab_run", { id, run: key }));
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      onBusy(false);
    }
  }
  if (!id)
    return (
      <main>
        <h1>Лаборатория</h1>
        <Feedback message="Для сравнения нужна завершённая встреча с сохранённым аудио." />
      </main>
    );
  return (
    <main className="lab">
      <div className="heading">
        <h1>Лаборатория</h1>
        <Badge>Локально</Badge>
      </div>
      {error && <Feedback error message={error} />}
      {run ? (
        <>
          <div className="lab-label">
            {recordings.find((r) => r.id === id)?.label}
          </div>
          <Results
            key={run.id}
            run={run}
            onBusy={onBusy}
            back={() => {
              show(undefined);
              reload((v) => v + 1);
            }}
          />
        </>
      ) : (
        <>
          <label className="lab-source">
            Запись
            <select
              disabled={busy || !!progress}
              value={id}
              onChange={(e) => {
                select(e.target.value);
                fail("");
              }}
            >
              {recordings.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.label}
                </option>
              ))}
            </select>
          </label>
          {progress ? (
            <div className="lab-score">
              <h2>
                {progress.model ? name(progress.model) : "Подготовка аудио…"}
              </h2>
              <progress
                max={progress.total || 1}
                value={progress.total ? progress.done : undefined}
              />
              <div className="lab-flex">
                <small>
                  {progress.done} из {progress.total} · модели работают по
                  очереди
                </small>
                <span className="grow" />
                <Button
                  disabled={progress.cancel}
                  onClick={() =>
                    invoke("lab_status", { cancel: true }).catch((e) =>
                      fail(String(e)),
                    )
                  }
                >
                  {progress.cancel ? "Остановка…" : "Отменить"}
                </Button>
              </div>
            </div>
          ) : catalog ? (
            <>
              <div className="lab-flex">
                <h2>Модели распознавания</h2>
                <span className="grow" />
                <select
                  aria-label="Язык записи"
                  value={language}
                  disabled={busy}
                  onChange={(e) => {
                    lang(e.target.value);
                    if (e.target.value !== "ru")
                      pick(ids.filter((m) => m !== "gigaam"));
                  }}
                >
                  <option value="ru">Русский</option>
                  <option value="en">English</option>
                  <option value="es">Español</option>
                </select>
              </div>
              <div className="lab-choices">
                {catalog.models.map((m) => (
                  <button
                    key={m}
                    disabled={busy || (m === "gigaam" && language !== "ru")}
                    aria-pressed={ids.includes(m)}
                    onClick={() =>
                      pick(
                        ids.includes(m)
                          ? ids.filter((x) => x !== m)
                          : [...ids, m],
                      )
                    }
                  >
                    <FlaskConical />
                    <strong>{name(m)}</strong>
                    <small>
                      {m === "gigaam" ? "Только русский" : "RU · EN · ES"}
                    </small>
                  </button>
                ))}
              </div>
              <p>
                Обе дорожки делятся на фрагменты по паузам. Все модели получают
                одинаковый звук. Результаты и выборы хранятся рядом с записью и
                удаляются вместе с аудио.
              </p>
              {ids.length < 2 && (
                <Feedback message="Выберите минимум две установленные модели для этого языка." />
              )}
              <div className="lab-flex">
                <select
                  aria-label="Объём сравнения"
                  disabled={busy}
                  value={preview ? "preview" : "full"}
                  onChange={(e) => limit(e.target.value === "preview")}
                >
                  <option value="preview">Первые 5 реплик</option>
                  <option value="full">Вся запись</option>
                </select>
                <span className="grow" />
                <Button
                  variant="primary"
                  disabled={busy || ids.length < 2}
                  onClick={start}
                >
                  <Play />
                  Сравнить модели
                </Button>
              </div>
              <h2>История прогонов</h2>
              {catalog.invalid > 0 && (
                <Feedback
                  error
                  message={"Не удалось прочитать прогонов: " + catalog.invalid}
                />
              )}
              {!catalog.history.length && !catalog.invalid && (
                <p>Для этой встречи ещё нет сравнений.</p>
              )}
              {catalog.history.map((h) => (
                <button
                  className="lab-history"
                  key={h.id}
                  disabled={busy}
                  onClick={() => open(h.id)}
                >
                  <strong>
                    {date(h.created)} · {h.preview ? "Первые 5" : "Вся запись"}
                  </strong>
                  <small>{h.models.map(name).join(" · ")}</small>
                  <span>
                    {h.chosen} из {h.count} <ChevronRight />
                  </span>
                </button>
              ))}
            </>
          ) : (
            !error && <Feedback message="Проверяем модели…" />
          )}
        </>
      )}
    </main>
  );
}
