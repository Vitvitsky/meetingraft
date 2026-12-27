import { Training } from "./Training";
import { useEffect, useState } from "react";
import {
  ChevronLeft,
  Download,
  FolderOpen,
  Play,
  Square,
  Pencil,
  RefreshCw,
} from "lucide-react";
import { Badge, Button, Feedback, Modal } from "../src";
import { invoke } from "./bridge";
import { type Reference, type Recording, stamp, channel } from "./labShared";
import { useSegmentPlayer } from "./segmentPlayer";

type Item = { id: string; reference: Reference };
type Collection = {
  has_exports: boolean;
  items: Item[];
  unavailable: number;
  folder: string;
};
type Receipt = { key: string; count: number; duration_ms: number };
const duration = (ms: number) =>
  (ms / 1000).toLocaleString("ru-RU", { maximumFractionDigits: 3 }) + " с";
const total = (items: Item[]) =>
  items.reduce((n, { reference: r }) => n + r.end - r.start, 0);

export function Dataset({
  recordings,
  onBusy,
  back,
}: {
  recordings: Recording[];
  onBusy: (busy: boolean) => void;
  back: () => void;
}) {
  const player = useSegmentPlayer("");
  const [trainingView, openTraining] = useState(false);
  const [data, set] = useState<Collection>();
  const [revision, load] = useState(0);
  const [error, fail] = useState("");
  const [meeting, filterMeeting] = useState("");
  const [source, filterSource] = useState("");
  const [query, search] = useState("");
  const [training, only] = useState(true);
  const [limit, extend] = useState(40);
  const [selected, select] = useState<number[]>([]);
  const [editing, edit] = useState<number>();
  const [draft, write] = useState("");
  const [saving, wait] = useState(false);
  const [confirm, ask] = useState(false);
  const [done, progress] = useState<number>();
  const [receipt, show] = useState<Receipt>();
  const busy = saving || editing !== undefined || done !== undefined;
  const items = data?.items ?? [];
  const labels = new Map(recordings.map((m) => [m.id, m.label]));
  const ready = items.filter((i) => i.reference.training);
  const visible = items.flatMap(({ id, reference: r }, i) =>
    (!meeting || meeting === id) &&
    (!source || source === r.channel) &&
    (!training || r.training) &&
    r.text.toLowerCase().includes(query.trim().toLowerCase())
      ? [i]
      : [],
  );
  const eligible = visible.filter((i) => items[i].reference.training);
  const batch = selected.map((i) => items[i]);
  function reset() {
    extend(40);
    select([]);
    player.stop();
    fail("");
  }
  useEffect(() => {
    let active = true;
    invoke<Collection>("dataset_list")
      .then((c) => {
        if (active) set(c);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [revision]);
  async function update(index: number, text: string, training: boolean) {
    const item = items[index];
    wait(true);
    onBusy(true);
    fail("");
    try {
      const reference = await invoke<Reference>("dataset_update", {
        item,
        text,
        training,
      });
      set(
        (c) =>
          c && {
            ...c,
            items: c.items.map((v, i) =>
              i === index ? { ...v, reference } : v,
            ),
          },
      );
      select((prev) => prev.filter((i) => i !== index));
      edit(undefined);
      player.stop();
      onBusy(false);
    } catch (e) {
      fail(String(e));
      onBusy(editing !== undefined);
    } finally {
      wait(false);
    }
  }
  async function publish() {
    ask(false);
    player.stop();
    progress(0);
    onBusy(true);
    fail("");
    show(undefined);
    let active = true;
    const timer = window.setInterval(async () => {
      try {
        const n = await invoke<number>("dataset_progress", { cancel: false });
        if (active) progress(n);
      } catch (e) {
        if (active) fail(String(e));
      }
    }, 400);
    try {
      const result = await invoke<Receipt>("dataset_export", { items: batch });
      show(result);
      select([]);
    } catch (e) {
      fail(String(e));
    } finally {
      active = false;
      window.clearInterval(timer);
      progress(undefined);
      onBusy(false);
    }
  }
  if (trainingView)
    return (
      <Training
        items={batch}
        labels={labels}
        back={() => openTraining(false)}
        onBusy={onBusy}
      />
    );
  return (
    <main className="lab dataset">
      <div className="lab-flex">
        <Button disabled={busy} onClick={back}>
          <ChevronLeft />
          Лаборатория
        </Button>
        <h1>Выборка</h1>
        <Badge>Локально</Badge>
        <span className="grow" />
        {(data?.has_exports || receipt) && (
          <Button
            disabled={busy}
            onClick={() =>
              invoke("dataset_reveal", { key: null }).catch((e) =>
                fail(String(e)),
              )
            }
          >
            <FolderOpen />
            Все экспорты
          </Button>
        )}
        <Button
          aria-label="Обновить выборку"
          disabled={busy}
          onClick={() => {
            reset();
            filterMeeting("");
            filterSource("");
            search("");
            set(undefined);
            load((v) => v + 1);
          }}
        >
          <RefreshCw />
        </Button>
      </div>
      {error && <Feedback error message={error} />}
      {player.error && <Feedback error message={player.error} />}
      {!data ? (
        !error && <Feedback message="Собираем проверенные реплики…" />
      ) : (
        <>
          {data.unavailable > 0 && (
            <Feedback
              error
              message={
                "Не удалось прочитать эталоны встреч: " + data.unavailable
              }
            />
          )}
          <section className="lab-score">
            <div className="lab-flex">
              <strong>В выборке · {ready.length}</strong>
              <span>
                {duration(total(ready))} · Встреч —{" "}
                {new Set(ready.map((i) => i.id)).size}
              </span>
              <span className="grow" />
              <small>Всего эталонов · {items.length}</small>
            </div>
            <div className="lab-flex">
              <select
                aria-label="Состав выборки"
                disabled={busy}
                value={training ? "training" : "all"}
                onChange={(e) => {
                  reset();
                  only(e.target.value === "training");
                }}
              >
                <option value="training">Для дообучения</option>
                <option value="all">Все эталоны</option>
              </select>
              <select
                aria-label="Встреча в выборке"
                className="dataset-meeting"
                disabled={busy}
                value={meeting}
                onChange={(e) => {
                  reset();
                  filterMeeting(e.target.value);
                }}
              >
                <option value="">Все встречи</option>
                {Array.from(new Set(items.map((i) => i.id))).map((id) => (
                  <option key={id} value={id}>
                    {labels.get(id) ?? "Без названия"}
                  </option>
                ))}
              </select>
              <select
                disabled={busy}
                aria-label="Канал выборки"
                value={source}
                onChange={(e) => {
                  reset();
                  filterSource(e.target.value);
                }}
              >
                <option value="">Оба канала</option>
                <option value="mic">Микрофон</option>
                <option value="system">Система</option>
              </select>
              <input
                type="search"
                aria-label="Поиск по эталонам"
                placeholder="Поиск по эталонам"
                value={query}
                disabled={busy}
                onChange={(e) => {
                  reset();
                  search(e.target.value);
                }}
              />
            </div>
          </section>
          {receipt && (
            <section className="lab-score">
              <div className="lab-flex" role="status">
                <strong>
                  Датасет сохранён · {receipt.count} ·{" "}
                  {duration(receipt.duration_ms)}
                </strong>
                <span className="grow" />
                <Button
                  disabled={busy}
                  onClick={() =>
                    invoke("dataset_reveal", { key: receipt.key }).catch((e) =>
                      fail(String(e)),
                    )
                  }
                >
                  <FolderOpen />
                  Открыть папку
                </Button>
              </div>
              <small>
                {data.folder}/{receipt.key}
              </small>
            </section>
          )}
          <div className="lab-flex dataset-bar">
            {done === undefined ? (
              <>
                <label>
                  <input
                    type="checkbox"
                    disabled={busy || !eligible.length}
                    checked={
                      !!eligible.length && selected.length === eligible.length
                    }
                    onChange={(e) => select(e.target.checked ? eligible : [])}
                  />{" "}
                  Все доступные · {eligible.length}
                </label>
                <span className="grow" />
                <small>
                  Выбрано · {selected.length} · {duration(total(batch))}
                </small>
                <Button
                  className="training-open"
                  disabled={busy}
                  onClick={() => {
                    player.stop();
                    openTraining(true);
                  }}
                >
                  Дообучение
                </Button>
                <Modal
                  title="Экспортировать датасет?"
                  description="В файлах будут голоса и полный текст выбранных реплик. Копии сохранятся после удаления встреч. Удалять их нужно отдельно."
                  open={confirm}
                  onOpenChange={ask}
                  closeLabel="Закрыть"
                  trigger={
                    <Button
                      variant="primary"
                      disabled={busy || !selected.length}
                    >
                      <Download />
                      Экспортировать
                    </Button>
                  }
                >
                  <p>
                    Реплик · {batch.length} · {duration(total(batch))}
                  </p>
                  <p>WAV · 16 кГц · моно · manifest.jsonl</p>
                  <p className="dataset-folder">Новая папка в {data.folder}</p>
                  <Button variant="primary" onClick={publish}>
                    Сохранить на устройстве
                  </Button>
                </Modal>
              </>
            ) : (
              <>
                <progress value={done} max={batch.length} />
                <small>
                  Экспорт · {done} из {batch.length}
                </small>
                <Button
                  onClick={() =>
                    invoke("dataset_progress", { cancel: true }).catch((e) =>
                      fail(String(e)),
                    )
                  }
                >
                  Отменить экспорт
                </Button>
              </>
            )}
          </div>
          {!visible.length && (
            <Feedback
              message={
                !items.length
                  ? "Подтвердите эталон в сравнении моделей."
                  : training && !ready.length
                    ? "Откройте «Все эталоны» и добавьте реплики в выборку."
                    : "Нет реплик с такими условиями."
              }
            />
          )}
          {visible.slice(0, limit).map((i) => {
            const item = items[i],
              r = item.reference;
            return (
              <article className="dataset-row" key={i}>
                <div className="lab-flex">
                  <input
                    type="checkbox"
                    aria-label={"Выбрать реплику · " + (i + 1)}
                    disabled={busy || !r.training}
                    checked={selected.includes(i)}
                    onChange={(e) =>
                      select(
                        e.target.checked
                          ? [...selected, i]
                          : selected.filter((n) => n !== i),
                      )
                    }
                  />
                  <Button
                    aria-label={
                      player.playing === i
                        ? "Остановить"
                        : "Прослушать реплику " + (i + 1)
                    }
                    disabled={saving || done !== undefined}
                    onClick={() => player.play(item, i)}
                  >
                    {player.playing === i ? <Square /> : <Play />}
                  </Button>
                  <Badge>{channel(r)}</Badge>
                  <small>
                    {stamp(r.start)} · {duration(r.end - r.start)}
                  </small>
                  <span className="grow" />
                  <Button
                    variant="quiet"
                    disabled={busy}
                    onClick={() => {
                      fail("");
                      edit(i);
                      write(r.text);
                      onBusy(true);
                    }}
                  >
                    <Pencil />
                    Править
                  </Button>
                  <Button
                    disabled={busy}
                    onClick={() => update(i, r.text, !r.training)}
                  >
                    {r.training ? "Исключить из выборки" : "Добавить в выборку"}
                  </Button>
                </div>
                <small>{labels.get(item.id) ?? "Без названия"}</small>
                {editing === i ? (
                  <>
                    <textarea
                      autoFocus
                      aria-label="Правка эталона"
                      disabled={saving}
                      value={draft}
                      rows={3}
                      onChange={(e) => write(e.target.value)}
                    />
                    <div className="lab-flex">
                      <small>
                        Эталон и WER изменятся во всех прогонах этого фрагмента.
                      </small>
                      <span className="grow" />
                      <Button
                        disabled={saving}
                        onClick={() => {
                          edit(undefined);
                          onBusy(false);
                          fail("");
                        }}
                      >
                        Отменить
                      </Button>
                      <Button
                        disabled={saving || !draft.trim()}
                        variant="primary"
                        onClick={() => update(i, draft, r.training)}
                      >
                        Сохранить эталон
                      </Button>
                    </div>
                  </>
                ) : (
                  <div className="lab-ref-text">{r.text}</div>
                )}
              </article>
            );
          })}
          {visible.length > limit && (
            <Button disabled={busy} onClick={() => extend(limit + 40)}>
              Показать ещё · {limit} из {visible.length}
            </Button>
          )}
        </>
      )}
    </main>
  );
}
