import {
  type Mark,
  type Reference,
  type Recording,
  stamp,
  channel,
} from "./labShared";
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
import { batchNames } from "./Models";
import "./lab.css";
import { Dataset } from "./Dataset";

const marks: Record<Mark, string> = {
  unclear: "Неразборчивая речь",
  noise: "Нет речи / шум",
  echo: "Эхо / дубль",
};
const markKeys = Object.keys(marks) as Mark[];
type Summary = {
  id: string;
  created: number;
  models: string[];
  count: number;
  chosen: number;
  preview: boolean;
};
type Score = {
  words: number;
  substitutions: number;
  insertions: number;
  deletions: number;
  rate: number;
};
type Review = {
  checked: ({ reference: Reference; scores: Score[] } | null)[];
  totals: Score[] | null;
};
const percent = (s: Score) =>
  (s.rate * 100).toLocaleString("ru-RU", { maximumFractionDigits: 2 }) + "%";
const counts = (s: Score) =>
  "Замен " +
  s.substitutions +
  " · Вставок " +
  s.insertions +
  " · Пропусков " +
  s.deletions;
type Catalog = {
  references: Reference[];
  invalid: number;
  models: string[];
  history: Summary[];
};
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
  choice: number | "all" | null;
};
type Run = Review & {
  conflicts?: Record<string, number[]>[];
  corrections?: (string | null)[][];
  comparison: { same: boolean; spoken: boolean[]; highlights: number[][] }[];
  block_reader: boolean;
  id: string;
  meeting: string;
  language: string;
  created: number;
  preview: boolean;
  models: string[];
  elapsed: number[];
  timings?: {
    load_ms: number;
    window_audio_ms?: number;
    outside?: number;
    clip_us: number[];
    first_ms: (number | null)[];
  }[];
  rows: Row[];
};
const engines = new Map([
  ...Object.entries(batchNames),
  ["gigaam-v4-15s", "GigaAM v4 · окна 15 с"],
  ["gigaam-v4-30s", "GigaAM v4 · окна 30 с"],
  ["tinyasr-15s", "TinyASR · окна 15 с"],
  ["tinyasr-30s", "TinyASR · окна 30 с"],
  ["tinyasr-live", "TinyASR · поток"],

  ["gigaam-v4-live", "GigaAM v4 · поток"],
]);
const supports = (m: string, lang: string) =>
  m === "gigaam" || m === "hybrid-v4-turbo"
    ? lang === "ru"
    : !engines.has(m) || lang === "ru" || lang === "en";
const name = (m: string) => {
  const [base, key] = m.split("@");
  return (
    engines.get(m) ??
    (m === "gigaam"
      ? "GigaAM v3"
      : "Whisper " + base + (key ? " · " + key.slice(0, 8) : ""))
  );
};
function Performance({ run, review }: { run: Run; review: Review }) {
  const audioMs = run.rows.reduce((sum, r) => sum + r.end - r.start, 0);
  if (!run.timings?.length) return null;
  const baseline = (id: string) =>
    run.models.indexOf(id.startsWith("gigaam-v4") ? "gigaam-v4" : "tinyasr");
  return (
    <>
      <div className="lab-speed">
        <table aria-label="Сравнение распознавания">
          <thead>
            <tr>
              {[
                "Модель",
                "WER",
                "С текстом",
                "Загрузка",
                "Медиана",
                "P95",
                "Скорость",
                "Первый текст",
              ].map((label) => (
                <th key={label}>{label}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {run.timings.map((t, i) => {
              const sorted = [...t.clip_us].sort((a, b) => a - b);
              const total = sorted.reduce((a, b) => a + b, 0);
              const ms = (p: number) =>
                Math.round(sorted[Math.ceil(sorted.length * p) - 1] / 1000) +
                " мс";
              const first = t.first_ms
                .filter((v): v is number => v !== null)
                .sort((a, b) => a - b);
              return (
                <tr key={run.models[i]}>
                  <th scope="row">{name(run.models[i])}</th>
                  <td>{review.totals ? percent(review.totals[i]) : "—"}</td>
                  <td>
                    {run.comparison.filter((c) => c.spoken[i]).length}/
                    {run.rows.length}
                  </td>
                  <td>{t.load_ms} мс</td>
                  <td>{ms(0.5)}</td>
                  <td>{ms(0.95)}</td>
                  <td>
                    {total
                      ? (
                          ((t.window_audio_ms || audioMs) * 1000) /
                          total
                        ).toFixed(2) + "×"
                      : "—"}
                  </td>
                  <td>
                    {first.length
                      ? first[Math.ceil(first.length / 2) - 1] + " мс"
                      : "—"}
                    {run.models[i].endsWith("-live") &&
                      " (" + first.length + "/" + sorted.length + ")"}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      {run.timings.map((t, i) =>
        t.window_audio_ms ? (
          <small key={run.models[i]}>
            <strong>{name(run.models[i])}</strong> · {t.clip_us.length} окон ·
            слов вне реплик {t.outside}
            {baseline(run.models[i]) >= 0 && (
              <>
                {" "}
                · появились ответы{" "}
                {
                  run.comparison.filter(
                    (c) => !c.spoken[baseline(run.models[i])] && c.spoken[i],
                  ).length
                }{" "}
                · исчезли{" "}
                {
                  run.comparison.filter(
                    (c) => c.spoken[baseline(run.models[i])] && !c.spoken[i],
                  ).length
                }{" "}
                относительно нарезки по паузам
              </>
            )}
          </small>
        ) : null,
      )}
      <details>
        <summary>Как читать время и скорость</summary>
        <small>
          Время гибрида — сумма времени обеих моделей и выбора ответа. Для окон
          время указано за окно, для нарезки по паузам — за реплику. Скорость
          учитывает фактически обработанный звук, включая паузы внутри окон.
          Слова за границами исходных реплик исключены из сравнения. WER
          учитывает только проверенные реплики. «С текстом» показывает число
          ответов со словами из всех фрагментов, включая возможный шум. Время
          измерено на всех фрагментах. Загрузка включает запуск движка. Медиана
          и P95 показывают, за сколько обработаны 50% и 95% готовых фрагментов,
          включая передачу звука, без загрузки. Скорость 2× означает две секунды
          звука за секунду работы. В режиме «поток» подаём звук по 100 мс без
          ожидания. Первый текст — медиана длительности звука до первого
          непустого результата до завершения потока. В скобках указано, на
          скольких фрагментах он появился. Это не задержка живых субтитров.
        </small>
      </details>
    </>
  );
}
const date = (ms: number) => new Date(ms).toLocaleString("ru-RU");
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
  const [mode, filter] = useState("all");
  const [summary, view] = useState(false);
  const [confirm, ask] = useState(false);
  const row = rows[index];
  const [review, update] = useState<Review>(run);
  const [draft, write] = useState<string | null>(null);
  const [training, include] = useState(false);
  const current = review.checked[index];
  const marked = current?.reference.mark;
  const verified = review.checked.filter((c) => c && !c.reference.mark).length;
  const reviewed = review.checked.filter(Boolean).length;
  const comparison = run.comparison[index];
  const common = comparison.same;
  const source =
    typeof row.choice === "number"
      ? row.choice
      : common || row.choice === "all"
        ? 0
        : null;
  const candidate =
    source !== null && comparison.spoken[source] ? row.texts[source] : "";
  const markedRows = markKeys
    .map((mark) => ({
      mark,
      indices: review.checked.flatMap((c, i) =>
        c?.reference.mark === mark ? [i] : [],
      ),
    }))
    .filter((group) => group.indices.length);
  const locked = saving || draft !== null;
  const pending = review.checked.findIndex((v, i) => !v && i > index);
  function editReference() {
    write(current?.reference.text || candidate);
    include(current?.reference.training ?? false);
    onBusy(true);
  }
  async function saveReference(text: string | null, mark: Mark | null = null) {
    wait(true);
    onBusy(true);
    fail("");
    try {
      const data = await invoke<Run>("lab_reference", {
        id: run.meeting,
        change: {
          run: run.id,
          index,
          previous: current?.reference ?? null,
          text,
          mark,
          training: !!text && draft !== null && training,
        },
      });
      update({ checked: data.checked, totals: data.totals });
      write(null);
      onBusy(false);
    } catch (e) {
      fail(String(e));
      onBusy(draft !== null);
    } finally {
      wait(false);
    }
  }
  const differences = run.comparison
    .map((c, i) => (!c.same ? i : -1))
    .filter((i) => i >= 0);
  const all = rows.map((_, i) => i);
  const omissions = run.models.map((_, m) =>
    all.filter((i) => !run.comparison[i].spoken[m]),
  );
  const missed = all.filter((i) => run.comparison[i].spoken.some((v) => !v));
  const suggested = run.corrections?.[index] ?? [];
  const corrected = all.filter((i) => run.corrections?.[i]?.some(Boolean));
  const conflicts = run.conflicts?.[index] ?? {};
  const disputed = all.filter(
    (i) => Object.keys(run.conflicts?.[i] ?? {}).length > 0,
  );
  const options = [
    { value: "all", label: "Все реплики", items: all },
    ...(disputed.length
      ? [{ value: "terms", label: "Расхождения по терминам", items: disputed }]
      : []),
    { value: "missing", label: "Есть пропуск", items: missed },
    ...(corrected.length
      ? [
          {
            value: "glossary",
            label: "Есть замены глоссария",
            items: corrected,
          },
        ]
      : []),
    ...run.models.map((m, i) => ({
      value: String(i),
      label: name(m),
      items: omissions[i],
    })),
  ];
  const only = mode === "diff";
  const visible = only
    ? differences
    : (options.find((o) => o.value === mode)?.items ?? all);
  function changeFilter(value: string) {
    const next =
      value === "diff"
        ? differences
        : options.find((o) => o.value === value)!.items;
    if (!next.length) return;
    filter(value);
    if (!next.includes(index)) step(next[0]);
  }
  const pos = visible.indexOf(index);
  const count = rows.filter((r) => r.choice !== null).length;
  const args = { id: run.meeting, run: run.id };
  function step(i: number) {
    player.stop();
    focus(i);
    fail("");
  }
  async function choose(choice: number | "all" | null) {
    if (locked || choice === row.choice) return;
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
        <Button disabled={locked} onClick={back}>
          <ChevronLeft />К прогонам
        </Button>
        <small>
          {date(run.created)} · {run.language.toUpperCase()} ·{" "}
          {run.preview ? "Первые 5" : "Вся запись"}
        </small>
        <span className="grow" />
        <Button
          disabled={locked}
          onClick={() => {
            player.stop();
            view(!summary);
          }}
        >
          {summary ? "Сравнение" : "Собранный текст"}
        </Button>
        <Modal
          title="Удалить прогон?"
          description="Результаты моделей и ваш выбор в этом прогоне будут удалены. Запись, исходная расшифровка и эталоны сохранятся."
          trigger={
            <Button disabled={locked} aria-label="Удалить прогон">
              <Trash2 />
            </Button>
          }
          open={confirm}
          onOpenChange={ask}
          closeLabel="Закрыть"
        >
          <Button variant="danger" disabled={locked} onClick={remove}>
            Удалить результаты
          </Button>
        </Modal>
      </div>
      {!run.block_reader && (
        <Feedback message="Прогон из ранней версии мог пропустить речь после 30 секунд непрерывной дорожки. Повторите сравнение для длинной записи." />
      )}
      <div className="lab-score">
        <div className="lab-flex">
          <strong>
            Выбрано {count} из {rows.length}
          </strong>
          <span className="grow" />
          <small>
            Все варианты верны · {rows.filter((r) => r.choice === "all").length}
          </small>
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
      <section className="lab-score lab-wer">
        <div className="lab-flex">
          <strong>
            WER · проверено {verified} из {rows.length}
          </strong>
          <span className="grow" />
          {review.totals && (
            <small>Слов в эталоне · {review.totals[0].words}</small>
          )}
        </div>
        <Performance run={run} review={review} />
        {markedRows.length > 0 && (
          <details>
            <summary>Вне WER · {reviewed - verified}</summary>
            {markedRows.map(({ mark, indices }) => (
              <div key={mark}>
                <strong>
                  {marks[mark]} · {indices.length}
                </strong>
                {mark !== "unclear" && (
                  <p>
                    Ответы с текстом ·{" "}
                    {run.models
                      .map(
                        (m, i) =>
                          name(m) +
                          " " +
                          indices.filter((j) => run.comparison[j].spoken[i])
                            .length +
                          "/" +
                          indices.length,
                      )
                      .join(" · ")}
                  </p>
                )}
              </div>
            ))}
          </details>
        )}
        {review.totals ? (
          <details open={!run.timings?.length}>
            <summary>Ошибки по моделям</summary>
            <div className="lab-choices">
              {review.totals.map((s, i) => (
                <div key={run.models[i]}>
                  <span>{name(run.models[i])}</span> <b>{percent(s)}</b>
                  <small>{counts(s)}</small>
                </div>
              ))}
            </div>
          </details>
        ) : (
          <small>Подтвердите первый эталон, чтобы оценить модели.</small>
        )}
        <details>
          <summary>Как считается WER</summary>
          <small>
            Сумма замен, вставок и пропусков по проверенным репликам делится на
            общее число слов в эталонах. Чем меньше, тем лучше. Регистр,
            пунктуация и различие е/ё не учитываются. При большом числе вставок
            возможен результат выше 100%.
          </small>
        </details>
      </section>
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
                        (r.texts[r.choice === "all" ? 0 : r.choice] ||
                          "[Речь не распознана]"),
                    ],
              )
              .join("\n\n")}
            placeholder="Выберите варианты в сравнении"
          />
          {verified > 0 && (
            <>
              <h2>
                Эталонная расшифровка · {verified} из {rows.length}
              </h2>
              <textarea
                readOnly
                aria-label="Эталонная расшифровка"
                rows={10}
                value={review.checked
                  .flatMap((c) =>
                    c && !c.reference.mark
                      ? [
                          stamp(c.reference.start) +
                            " · " +
                            channel(c.reference) +
                            "\n" +
                            c.reference.text,
                        ]
                      : [],
                  )
                  .join("\n\n")}
              />
            </>
          )}
        </>
      ) : (
        <>
          <div className="lab-flex">
            <Button
              aria-label="Предыдущая реплика"
              disabled={!pos || locked}
              onClick={() => step(visible[pos - 1])}
            >
              <ChevronLeft />
            </Button>
            <select
              aria-label="Реплика"
              disabled={locked}
              value={index}
              onChange={(e) => step(Number(e.target.value))}
            >
              {visible.map((i) => (
                <option key={i} value={i}>
                  {review.checked[i]?.reference.mark
                    ? marks[review.checked[i]!.reference.mark!] + " · "
                    : review.checked[i]
                      ? "Эталон · "
                      : ""}
                  {rows[i].choice !== null ? "✓ " : ""}
                  {i + 1} · {stamp(rows[i].start)} · {channel(rows[i])}
                </option>
              ))}
            </select>
            <Button
              aria-label="Следующая реплика"
              disabled={pos === visible.length - 1 || locked}
              onClick={() => step(visible[pos + 1])}
            >
              <ChevronRight />
            </Button>
            <span className="grow" />
            <label>
              <input
                type="checkbox"
                checked={only}
                disabled={locked || !differences.length}
                onChange={(e) =>
                  changeFilter(e.target.checked ? "diff" : "all")
                }
              />{" "}
              Только различия · {differences.length}
            </label>
            <label>
              Фильтр реплик{" "}
              <select
                aria-label="Фильтр реплик"
                value={mode}
                disabled={locked}
                onChange={(e) => changeFilter(e.target.value)}
              >
                {only && (
                  <option value="diff" disabled>
                    Только различия
                  </option>
                )}
                {options.map((o) => (
                  <option
                    disabled={!o.items.length}
                    key={o.value}
                    value={o.value}
                  >
                    {o.label} · {o.items.length}
                  </option>
                ))}
              </select>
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
          {Object.keys(conflicts).length > 0 && (
            <section
              className="lab-score lab-terms"
              aria-label="Расхождения по терминам"
            >
              <strong>Расхождения по терминам</strong>
              <small>
                Число упоминаний после замен глоссария. Сверьте с аудио.
              </small>
              {Object.entries(conflicts).map(([term, counts]) => (
                <div key={term} className="lab-flex">
                  <mark>{term}</mark>
                  {counts.map((n, i) => (
                    <span key={i} data-absent={!n}>
                      {name(run.models[i])} · {n}
                    </span>
                  ))}
                </div>
              ))}
            </section>
          )}
          {suggested.some(Boolean) && (
            <section className="lab-score" aria-label="Замены глоссария">
              <strong>С глоссарием</strong>
              <small>
                WER и выбор модели учитывают исходный ответ. Проверьте замену по
                аудио.
              </small>
              {Array.from(new Set(suggested)).map(
                (text) =>
                  text && (
                    <div key={text} className="lab-flex">
                      <div className="grow lab-ref-text">
                        <small>
                          {run.models
                            .filter((_, i) => suggested[i] === text)
                            .map(name)
                            .join(" · ")}
                        </small>
                        <div>{text}</div>
                      </div>
                      {!current && (
                        <Button
                          disabled={locked}
                          onClick={() => {
                            write(text);
                            include(false);
                            onBusy(true);
                          }}
                        >
                          В черновик эталона
                        </Button>
                      )}
                    </div>
                  ),
              )}
            </section>
          )}
          <section className="lab-score lab-reference">
            <div className="lab-flex">
              <strong>Эталон реплики</strong>
              {current && (
                <Badge>
                  {marked
                    ? marks[marked]
                    : current.reference.training
                      ? "В выборке"
                      : "Проверено"}
                </Badge>
              )}
              <span className="grow" />
              {draft === null && (
                <>
                  {reviewed < rows.length && (
                    <Button
                      variant="quiet"
                      disabled={saving}
                      onClick={() => {
                        filter("all");
                        step(
                          pending >= 0
                            ? pending
                            : review.checked.findIndex((v) => !v),
                        );
                      }}
                    >
                      К непроверенной
                    </Button>
                  )}
                  {!current && candidate && (
                    <Button
                      variant="primary"
                      disabled={saving}
                      onClick={() => saveReference(candidate)}
                    >
                      Подтвердить как эталон
                    </Button>
                  )}
                  {marked && (
                    <Button
                      disabled={saving}
                      onClick={() => saveReference(null)}
                    >
                      Снять отметку
                    </Button>
                  )}
                  <Button disabled={saving} onClick={editReference}>
                    {current && !marked ? "Изменить эталон" : "Создать эталон"}
                  </Button>
                </>
              )}
            </div>
            {draft === null ? (
              current ? (
                marked ? (
                  <small>
                    Отметка действует во всех прогонах этого фрагмента. Он
                    исключён из WER и обучения.
                  </small>
                ) : (
                  <div className="lab-ref-text">{current.reference.text}</div>
                )
              ) : (
                <small>
                  {candidate
                    ? "Проверьте по аудио перед подтверждением. В эталон попадёт текст «" +
                      candidate +
                      "»."
                    : "Выберите вариант ниже или введите текст с нуля. Проверьте его по аудио."}
                </small>
              )
            ) : (
              <>
                <textarea
                  aria-label="Текст эталона"
                  autoFocus
                  disabled={saving}
                  rows={3}
                  value={draft}
                  onChange={(e) => write(e.target.value)}
                  placeholder="Запишите дословно то, что слышите"
                />
                <label>
                  <input
                    type="checkbox"
                    checked={training}
                    disabled={saving}
                    onChange={(e) => include(e.target.checked)}
                  />{" "}
                  Включить в выборку для дообучения
                </label>
                <small>
                  Подтверждённый текст используется для WER во всех прогонах
                  этого фрагмента. Аудио остаётся на устройстве.
                </small>
                <div className="lab-flex">
                  {current && !marked && (
                    <Modal
                      title="Удалить эталон?"
                      description="Реплика исчезнет из выборки и расчёта WER во всех прогонах этой встречи."
                      trigger={
                        <Button disabled={saving}>Удалить эталон</Button>
                      }
                      closeLabel="Закрыть"
                    >
                      <Button
                        variant="danger"
                        disabled={saving}
                        onClick={() => saveReference(null)}
                      >
                        Удалить из всех прогонов
                      </Button>
                    </Modal>
                  )}
                  <span className="grow" />
                  <Button
                    disabled={saving}
                    onClick={() => {
                      write(null);
                      fail("");
                      onBusy(false);
                    }}
                  >
                    Отменить
                  </Button>
                  <Button
                    variant="primary"
                    disabled={saving || !draft.trim()}
                    onClick={() => saveReference(draft)}
                  >
                    Подтвердить эталон
                  </Button>
                </div>
              </>
            )}
            {(!current || marked || draft !== null) && (
              <div className="lab-flex">
                <small>Без эталона · вне WER и обучения</small>
                {markKeys.map((k) =>
                  current && !marked ? (
                    <Modal
                      key={k}
                      title="Заменить эталон отметкой?"
                      description={
                        "«" +
                        marks[k] +
                        "» заменит текст во всех прогонах и удалит его из выборки для обучения."
                      }
                      trigger={<Button disabled={saving}>{marks[k]}</Button>}
                      closeLabel="Закрыть"
                    >
                      <Button
                        variant="danger"
                        disabled={saving}
                        onClick={() => saveReference(null, k)}
                      >
                        Заменить эталон
                      </Button>
                    </Modal>
                  ) : (
                    <Button
                      key={k}
                      disabled={saving || marked === k}
                      onClick={() => saveReference(null, k)}
                    >
                      {marks[k]}
                    </Button>
                  ),
                )}
              </div>
            )}
          </section>
          <div className="lab-flex">
            <h2>{common ? "Варианты совпадают" : "Какой вариант точнее?"}</h2>
            {comparison.spoken.every(Boolean) && (
              <Button
                disabled={locked || row.choice === "all"}
                onClick={() => choose("all")}
              >
                {row.choice === "all"
                  ? "✓ Все варианты верны"
                  : "Все варианты верны"}
              </Button>
            )}
            <span className="grow" />
            {row.choice !== null && (
              <Button
                disabled={locked}
                variant="quiet"
                onClick={() => choose(null)}
              >
                <Undo2 />
                Снять выбор
              </Button>
            )}
          </div>
          <div
            className="lab-choices"
            inert={draft !== null}
            aria-busy={saving}
          >
            {common ? (
              <div className="lab-score">
                <strong>{run.models.map(name).join(" · ")}</strong>
                <div className="lab-ref-text">
                  {candidate || "Речь не распознана"}
                </div>
                {current && !marked && (
                  <small>WER {percent(current.scores[0])}</small>
                )}
                {typeof row.choice === "number" && (
                  <small>
                    Ранее выбран вариант {name(run.models[row.choice])}
                  </small>
                )}
              </div>
            ) : (
              row.texts.map((text, i) => (
                <Comparison
                  key={i}
                  model={
                    run.models[i] === "hybrid-v4-turbo"
                      ? text === row.texts[run.models.indexOf("gigaam-v4")]
                        ? "Гибрид · выбран GigaAM v4"
                        : "Гибрид · выбран Whisper"
                      : name(run.models[i])
                  }
                  duration={
                    current && !marked
                      ? "WER " + percent(current.scores[i])
                      : ""
                  }
                  selected={row.choice === i || row.choice === "all"}
                  onSelect={() => choose(i)}
                >
                  {comparison.spoken[i] ? (
                    text
                      .trim()
                      .split(/(\s+)/u)
                      .map((w, j) =>
                        j % 2 === 0 &&
                        comparison.highlights[i].includes(j / 2) ? (
                          <mark key={j}>{w}</mark>
                        ) : (
                          w
                        ),
                      )
                  ) : (
                    <em>Речь не распознана</em>
                  )}
                </Comparison>
              ))
            )}
          </div>
          <div className="lab-flex">
            <small role="status">
              {saving
                ? "Сохраняем…"
                : row.choice === "all"
                  ? "Все варианты приняты без победителя. В собранном тексте используется первый вариант."
                  : row.choice !== null
                    ? "Выбор сохранён на этом устройстве"
                    : common
                      ? "Проверьте совпадение по аудио."
                      : "Нажмите на вариант, чтобы сохранить выбор."}
            </small>
            <span className="grow" />
            <Button
              disabled={locked || count === rows.length}
              onClick={() => {
                filter("all");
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
  const [collection, browse] = useState(false);
  const [trainingOnly, filterTraining] = useState(false);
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
    filterTraining(false);
    set(undefined);
    invoke<Catalog>("lab_catalog", { id })
      .then((c) => {
        if (active) {
          set(c);
          pick(
            c.models.filter(
              (m) =>
                !m.includes("@") && !engines.has(m) && supports(m, language),
            ),
          );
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
  async function forget(reference: Reference) {
    wait(true);
    onBusy(true);
    fail("");
    try {
      await invoke("lab_forget", { id, reference });
      set(
        (c) =>
          c && {
            ...c,
            references: c.references.filter((r) => r !== reference),
          },
      );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      onBusy(false);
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
  if (collection)
    return (
      <Dataset
        recordings={recordings}
        onBusy={onBusy}
        back={() => {
          browse(false);
          reload((v) => v + 1);
        }}
      />
    );
  if (!id)
    return (
      <main>
        <h1>Лаборатория</h1>
        <Feedback message="Для сравнения нужна завершённая встреча с сохранённым аудио." />
        <Button onClick={() => browse(true)}>Выборка и экспорт</Button>
      </main>
    );
  return (
    <main className="lab">
      <div className="heading">
        <h1>Лаборатория</h1>
        <Badge>Локально</Badge>
        {!run && (
          <>
            <span className="grow" />
            <Button
              className="lab-browse"
              disabled={busy || !!progress}
              onClick={() => browse(true)}
            >
              Выборка и экспорт
            </Button>
          </>
        )}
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
                    pick(ids.filter((m) => supports(m, e.target.value)));
                  }}
                >
                  <option value="ru">Русский</option>
                  <option value="en">English</option>
                  <option value="es">Español</option>
                </select>
              </div>
              {catalog.models.includes("hybrid-v4-turbo") && (
                <Button
                  disabled={busy || language !== "ru"}
                  onClick={() =>
                    pick([
                      "gigaam-v4",
                      "gigaam-v4-15s",
                      "gigaam-v4-30s",
                      "large-v3-turbo",
                      "hybrid-v4-turbo",
                    ])
                  }
                >
                  Сравнить гибрид и окна GigaAM
                </Button>
              )}
              {catalog.models.includes("tinyasr-30s") &&
                catalog.models.includes("tinyasr-15s") &&
                catalog.models.includes("tinyasr") && (
                  <Button
                    disabled={busy || language === "es"}
                    onClick={() =>
                      pick(["tinyasr", "tinyasr-15s", "tinyasr-30s"])
                    }
                  >
                    Сравнить нарезку TinyASR
                  </Button>
                )}
              <div className="lab-choices">
                {catalog.models.map((m) => (
                  <button
                    key={m}
                    disabled={busy || !supports(m, language)}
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
                      {m === "gigaam" || m === "hybrid-v4-turbo"
                        ? "Только русский"
                        : engines.has(m)
                          ? "RU · EN"
                          : m.includes("@")
                            ? "Обученная копия"
                            : "RU · EN · ES"}
                    </small>
                  </button>
                ))}
              </div>
              <p>
                Реплики выделяются по паузам отдельно на каждой дорожке. В окнах
                GigaAM и TinyASR слышат и промежутки между ними. Слово попадает
                в реплику по середине его временного интервала. Пустой ответ
                считается пропуском, даже если на фрагменте был шум.
              </p>
              {ids.includes("hybrid-v4-turbo") && (
                <p>
                  В сравнении появятся обе исходные модели. Гибрид берёт ответ
                  Whisper, если есть общий контекст и новый термин без потери
                  других. Иначе остаётся GigaAM по паузам.
                </p>
              )}
              <details>
                <summary>Локальные движки TinyASR и GigaAM v4</summary>
                <small>
                  Они получают звук только при выборе для сравнения. Для
                  установки из корня проекта выполните нужную команду и откройте
                  Лабораторию заново. Потребуется интернет для загрузки файлов.
                </small>
                <p>
                  <code>bash scripts/install-lab-asr.sh tinyasr</code> · GPLv3
                </p>
                <p>
                  Для обновления старой установки TinyASR выполните{" "}
                  <code>bash scripts/install-lab-asr.sh tinyasr-windows</code>.
                </p>
                <p>
                  <code>bash scripts/install-lab-asr.sh gigaam-v4</code> · MIT
                </p>
              </details>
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
              {catalog.references.length > 0 && (
                <details className="lab-score lab-collection">
                  <summary>
                    Эталоны и отметки · {catalog.references.length} · В выборке
                    для дообучения ·{" "}
                    {catalog.references.filter((r) => r.training).length}
                  </summary>
                  <p>
                    Текст связан с исходной дорожкой и удаляется вместе с аудио.
                    Для правки откройте прогон с этой репликой.
                  </p>
                  <label>
                    <input
                      type="checkbox"
                      checked={trainingOnly}
                      onChange={(e) => filterTraining(e.target.checked)}
                    />{" "}
                    Только выборка для дообучения
                  </label>
                  {trainingOnly &&
                    !catalog.references.some((r) => r.training) && (
                      <p>В выборке пока нет реплик этой встречи.</p>
                    )}
                  {catalog.references
                    .filter((r) => !trainingOnly || r.training)
                    .map((r) => (
                      <div
                        key={r.channel + "-" + r.start + "-" + r.end}
                        className="lab-flex"
                      >
                        <small>
                          {stamp(r.start)} · {channel(r)}
                        </small>
                        {r.training && <Badge>В выборке</Badge>}
                        <span className="grow lab-ref-text">
                          {r.mark ? marks[r.mark] : r.text}
                        </span>
                        <Modal
                          title={
                            r.mark ? "Удалить отметку?" : "Удалить эталон?"
                          }
                          description={
                            r.mark
                              ? "Отметка будет снята во всех прогонах этой встречи."
                              : "Реплика исчезнет из выборки и расчёта WER во всех прогонах этой встречи."
                          }
                          trigger={
                            <Button
                              disabled={busy}
                              aria-label={
                                r.mark ? "Удалить отметку" : "Удалить эталон"
                              }
                            >
                              <Trash2 />
                            </Button>
                          }
                          closeLabel="Закрыть"
                        >
                          <Button
                            variant="danger"
                            disabled={busy}
                            onClick={() => forget(r)}
                          >
                            Удалить из всех прогонов
                          </Button>
                        </Modal>
                      </div>
                    ))}
                </details>
              )}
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
