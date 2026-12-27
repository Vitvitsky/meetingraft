import { useEffect, useState } from "react";
import { ChevronLeft, FolderOpen, Play, Trash2 } from "lucide-react";
import { Badge, Button, Feedback, Modal } from "../src";
import { invoke } from "./bridge";
import type { Reference } from "./labShared";

type Item = { id: string; reference: Reference };
type Score = {
  rate: number;
  words: number;
  substitutions: number;
  insertions: number;
  deletions: number;
};
type Report = {
  key: string;
  created: number;
  model: string;
  language: string;
  epochs: number;
  train: number;
  test: number;
  holdout: string;
  loss: number[];
  before: Score;
  after: Score;
};
type Catalog = { models: string[]; reports: Report[]; invalid: number };
type Status = {
  running: boolean;
  cancel: boolean;
  stage: string;
  done: number;
  total: number;
};
const number = (n: number, precision = 2) =>
  n.toLocaleString("ru-RU", { maximumFractionDigits: precision });
const seconds = (batch: Item[]) =>
  number(
    batch.reduce((n, i) => n + i.reference.end - i.reference.start, 0) / 1000,
  );
function Scorecard({ title, score }: { title: string; score: Score }) {
  return (
    <div className="lab-score">
      <small>{title}</small>
      <strong className="wer-rate">{number(score.rate * 100)}%</strong>
      <small>
        Замен {score.substitutions} · Вставок {score.insertions} · Пропусков{" "}
        {score.deletions}
      </small>
    </div>
  );
}

export function Training({
  items,
  labels,
  back,
  onBusy,
}: {
  items: Item[];
  labels: Map<string, string>;
  back: () => void;
  onBusy: (busy: boolean) => void;
}) {
  const ids = Array.from(new Set(items.map((i) => i.id)));
  const [holdout, hold] = useState(ids.at(-1) ?? "");
  const [catalog, set] = useState<Catalog>();
  const [model, pick] = useState("");
  const [language, lang] = useState("ru");
  const [epochs, steps] = useState(1);
  const [error, fail] = useState("");
  const [status, track] = useState<Status>();
  const [confirm, ask] = useState(false);
  const [saving, wait] = useState(false);
  const [key, show] = useState("");
  const test = items.filter((i) => i.id === holdout);
  const train = items.filter((i) => i.id !== holdout);
  const report =
    catalog?.reports.find((r) => r.key === key) ?? catalog?.reports[0];
  const busy = saving || !!status;
  useEffect(() => {
    let active = true;
    invoke<Catalog>("training_catalog")
      .then((c) => {
        if (active) {
          set(c);
          pick(c.models[0] ?? "");
        }
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  async function start() {
    ask(false);
    fail("");
    onBusy(true);
    track({
      running: true,
      cancel: false,
      stage: "Подготовка модели",
      done: 0,
      total: 0,
    });
    let active = true;
    const timer = window.setInterval(async () => {
      try {
        const p = await invoke<Status>("training_progress", { cancel: false });
        if (active && p.running) track(p);
      } catch (e) {
        if (active) fail(String(e));
      }
    }, 400);
    try {
      const r = await invoke<Report>("training_start", {
        request: { items, holdout, model, language, epochs },
      });
      set((c) => c && { ...c, reports: [r, ...c.reports] });
      show(r.key);
    } catch (e) {
      fail(String(e));
    } finally {
      active = false;
      window.clearInterval(timer);
      track(undefined);
      onBusy(false);
    }
  }
  async function remove(key: string) {
    wait(true);
    onBusy(true);
    fail("");
    try {
      await invoke("training_delete", { key });
      set(
        (c) => c && { ...c, reports: c.reports.filter((r) => r.key !== key) },
      );
      show("");
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      onBusy(false);
    }
  }
  return (
    <main className="lab training" data-ready={!!catalog}>
      <div className="lab-flex">
        <Button disabled={busy} onClick={back}>
          <ChevronLeft />К выборке
        </Button>
        <h1>Дообучение</h1>
        <Badge>Локально</Badge>
      </div>
      {error && <Feedback error message={error} />}
      {!catalog ? (
        !error && <Feedback message="Проверяем модели…" />
      ) : (
        <>
          {catalog.invalid > 0 && (
            <Feedback
              error
              message={"Не удалось открыть экспериментов: " + catalog.invalid}
            />
          )}
          {ids.length < 2 ? (
            <Feedback message="Для обучения отметьте в выборке реплики хотя бы двух встреч. Одну встречу целиком оставим для проверки WER." />
          ) : !model ? (
            <Feedback message="Нужна установленная модель Whisper Base, Small или Large V3 Turbo в формате GGML F16." />
          ) : (
            <section className="lab-score">
              <div className="lab-flex">
                <label>
                  Модель
                  <select
                    value={model}
                    disabled={busy}
                    onChange={(e) => pick(e.target.value)}
                  >
                    {catalog.models.map((m) => (
                      <option key={m} value={m}>
                        Whisper {m}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Язык
                  <select
                    value={language}
                    disabled={busy}
                    onChange={(e) => lang(e.target.value)}
                  >
                    <option value="ru">Русский</option>
                    <option value="en">English</option>
                    <option value="es">Español</option>
                  </select>
                </label>
                <label>
                  Эпохи
                  <select
                    value={epochs}
                    disabled={busy}
                    onChange={(e) => steps(Number(e.target.value))}
                  >
                    {[1, 2, 3, 4, 5].map((n) => (
                      <option key={n}>{n}</option>
                    ))}
                  </select>
                </label>
              </div>
              <label>
                Контрольная встреча
                <select
                  value={holdout}
                  disabled={busy}
                  onChange={(e) => hold(e.target.value)}
                >
                  {ids.map((id) => (
                    <option key={id} value={id}>
                      {labels.get(id) ?? "Без названия"}
                    </option>
                  ))}
                </select>
              </label>
              <div className="lab-flex">
                <strong>
                  Обучение · {train.length} репл. · {seconds(train)} с
                </strong>
                <span>
                  Контроль · {test.length} репл. · {seconds(test)} с
                </span>
              </div>
              <small>
                Обновляем только смещение последнего слоя нормализации декодера
                Whisper. Все выбранные реплики контрольной встречи используются
                только для оценки. Маленькая выборка может дать нестабильный
                WER.
              </small>
              {status ? (
                <>
                  <progress
                    max={status.total || 1}
                    value={status.total ? status.done : undefined}
                  />
                  <div className="lab-flex" role="status">
                    {status.stage} · {status.done} из {status.total}
                    <span className="grow" />
                    <Button
                      disabled={status.cancel}
                      onClick={() =>
                        invoke<Status>("training_progress", { cancel: true })
                          .then((p) => {
                            if (p.running) track((s) => s && p);
                          })
                          .catch((e) => fail(String(e)))
                      }
                    >
                      {status.cancel ? "Остановка…" : "Отменить обучение"}
                    </Button>
                  </div>
                </>
              ) : (
                <div className="lab-flex">
                  <small>
                    Место для копии · около{" "}
                    {model === "base"
                      ? "150 МБ"
                      : model === "small"
                        ? "500 МБ"
                        : "1,6 ГБ"}
                  </small>
                  <span className="grow" />
                  <Modal
                    title="Обучить копию Whisper?"
                    description="Аудио обрабатывается на устройстве. Копия модели может запомнить части реплик и останется на диске после удаления встреч. Рабочая модель не изменится."
                    trigger={
                      <Button disabled={busy} variant="primary">
                        <Play />
                        Начать дообучение
                      </Button>
                    }
                    open={confirm}
                    onOpenChange={ask}
                    closeLabel="Закрыть"
                  >
                    <p>
                      Whisper {model} · {language.toUpperCase()} · Эпох —{" "}
                      {epochs}
                    </p>
                    <p>
                      Обучение · {train.length} репл. · Контроль · {test.length}{" "}
                      репл.
                    </p>
                    <Button variant="primary" onClick={start}>
                      Обучить на устройстве
                    </Button>
                  </Modal>
                </div>
              )}
            </section>
          )}
          {report && !status && (
            <>
              <div className="lab-flex">
                <h2>История экспериментов</h2>
                <span className="grow" />
                <select
                  aria-label="Эксперимент"
                  disabled={busy}
                  value={report.key}
                  onChange={(e) => show(e.target.value)}
                >
                  {catalog.reports.map((r) => (
                    <option key={r.key} value={r.key}>
                      {new Date(r.created).toLocaleString("ru-RU")} · {r.model}{" "}
                      · {r.key.slice(0, 8)}
                    </option>
                  ))}
                </select>
              </div>
              <small>
                Контроль · {labels.get(report.holdout) ?? "Встреча недоступна"}{" "}
                · {report.test} репл. · Слов в эталонах — {report.before.words}
              </small>
              <div className="lab-choices">
                <Scorecard title="WER до обучения" score={report.before} />
                <Scorecard title="WER после обучения" score={report.after} />
              </div>
              <div className="lab-flex">
                <strong>
                  {report.before.rate === report.after.rate
                    ? "WER без изменений"
                    : (report.after.rate < report.before.rate
                        ? "WER снизился на "
                        : "WER вырос на ") +
                      number(
                        Math.abs(report.after.rate - report.before.rate) * 100,
                      ) +
                      " п. п."}
                </strong>
                <span className="grow" />
                <small>
                  Обучение · {report.train} репл. ·{" "}
                  {report.language.toUpperCase()} · Эпох — {report.epochs}
                </small>
              </div>
              <small>
                Ошибка обучения по токенам ·{" "}
                {report.loss.map((v) => number(v, 5)).join(" → ")}
              </small>
              <div className="lab-flex">
                <small>
                  В сравнении моделей выберите Whisper {report.model} ·{" "}
                  {report.key.slice(0, 8)}
                </small>
                <span className="grow" />
                <Button
                  disabled={busy}
                  onClick={() =>
                    invoke("training_reveal", { key: report.key }).catch((e) =>
                      fail(String(e)),
                    )
                  }
                >
                  <FolderOpen />
                  Папка модели
                </Button>
                <Modal
                  key={report.key}
                  title="Удалить копию и отчёт?"
                  description="Удаление необратимо. Исходная модель, эталоны и сохранённые сравнения останутся."
                  trigger={
                    <Button disabled={busy} aria-label="Удалить эксперимент">
                      <Trash2 />
                    </Button>
                  }
                  closeLabel="Закрыть"
                >
                  <Button
                    disabled={busy}
                    variant="danger"
                    onClick={() => remove(report.key)}
                  >
                    Удалить копию
                  </Button>
                </Modal>
              </div>
            </>
          )}
        </>
      )}
    </main>
  );
}
