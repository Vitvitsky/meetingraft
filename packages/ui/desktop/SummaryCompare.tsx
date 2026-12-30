import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, GitCompare, Play, Square, TextSearch } from "lucide-react";
import { Button, Feedback, Modal, SearchField } from "../src";
import { invoke } from "./bridge";
import { useSegmentPlayer } from "./segmentPlayer";
import "./summaryCompare.css";

type Doc = {
  artifact?: string;
  brief_version?: number | null;
  created?: number;
  template?: string | null;
  body: string;
};
type Brief = Doc & { artifact: string; brief_version: number };
type Cell = {
  text: string;
  line: number;
  heading: boolean;
  highlights: number[];
};
type Pair = { before: Cell | null; after: Cell | null; changed: boolean };
type Point = { doc: Brief; cell: Cell };
type Sources = {
  references: number[];
  matches: number[];
  editor: {
    version: number;
    speakers: { id: string; name: string }[];
    rows: {
      index: number;
      start: number;
      end: number;
      speaker: string;
      channel: string;
      text: string;
      audio: boolean;
    }[];
  };
};

function stamp(ms: number) {
  const s = Math.floor(ms / 1000);
  return [Math.floor(s / 60), s % 60]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
}

function SourceList({
  id,
  point,
  back,
}: {
  id: string;
  point: Point;
  back: () => void;
}) {
  const [result, set] = useState<Sources>();
  const [error, fail] = useState("");
  const [query, search] = useState("");
  const [context, jump] = useState<number>();
  const player = useSegmentPlayer(id);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let active = true;
    invoke<Sources>("summary_sources", {
      id,
      artifact: point.doc.artifact,
      line: point.cell.line,
    })
      .then((data) => {
        if (active) set(data);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, point]);
  useEffect(() => {
    const node = list.current;
    if (!node) return;
    node.scrollTop = 0;
    if (context != null)
      node
        .querySelector('[data-focus="true"]')
        ?.scrollIntoView({ block: "center" });
  }, [context, query, result]);
  const source = result?.editor;
  const lookup = new Map(source?.rows.map((r) => [r.index, r]));
  const candidates = result?.references.length
    ? result.references
    : (result?.matches ?? []);
  const all = context != null || !candidates.length;
  const rows = query.trim()
    ? source?.rows.filter((r) =>
        r.text.toLowerCase().includes(query.trim().toLowerCase()),
      )
    : all
      ? source?.rows
      : candidates.flatMap((i) => lookup.get(i) ?? []);
  return (
    <div className="sc-source">
      <div className="sc-tools">
        <Button autoFocus onClick={back}>
          <ArrowLeft />К сравнению
        </Button>
        <strong>Расшифровка · v{point.doc.brief_version}</strong>
        {source && (
          <SearchField
            label="Поиск по расшифровке"
            value={query}
            onChange={(v) => {
              player.stop();
              jump(undefined);
              search(v.target.value);
            }}
          />
        )}
      </div>
      <blockquote>{point.cell.text}</blockquote>
      {error ? (
        <Feedback error message={error} />
      ) : !source ? (
        <Feedback message="Ищем реплики…" />
      ) : (
        <>
          <div className="sc-tools">
            <strong>
              {query.trim()
                ? "Результаты поиска"
                : context != null
                  ? "Вся расшифровка"
                  : result?.references.length
                    ? result.references.length === 1
                      ? "Ссылка из итогов"
                      : "Ссылки из итогов · " + result.references.length
                    : candidates.length
                      ? "Возможные источники"
                      : "Совпадений нет · вся расшифровка"}
            </strong>
            {!result?.references.length && !all && !query.trim() && (
              <small>По совпадению слов · проверьте по аудио</small>
            )}
            {context != null && (
              <Button
                variant="quiet"
                onClick={() => {
                  player.stop();
                  jump(undefined);
                }}
              >
                {result?.references.length ? "К источникам" : "К совпадениям"}
              </Button>
            )}
          </div>
          {player.error && <Feedback error message={player.error} />}
          <div className="sc-scroll" ref={list}>
            {!rows?.length && (
              <Feedback
                message={
                  source.rows.length
                    ? "Реплики не найдены"
                    : "В этой версии нет отдельных реплик"
                }
              />
            )}
            {rows?.map((r) => {
              const playing = player.playing === r.index;
              const channel = r.channel === "mic" ? "Микрофон" : "Система";
              const speaker = source.speakers.find(
                (s) => s.id === r.speaker,
              )?.name;
              return (
                <article
                  className="sc-row"
                  key={r.index}
                  data-focus={context === r.index}
                >
                  <div className="sc-tools">
                    {r.audio ? (
                      <Button
                        variant={playing ? "primary" : "normal"}
                        aria-label={
                          (playing ? "Остановить " : "Прослушать ") +
                          stamp(r.start)
                        }
                        onClick={() => player.play(source.version, r.index)}
                      >
                        {playing ? <Square /> : <Play />}
                        <time>
                          {stamp(r.start)} – {stamp(r.end)}
                        </time>
                      </Button>
                    ) : (
                      <small>
                        {stamp(r.start)} – {stamp(r.end)} · Аудио недоступно
                      </small>
                    )}
                    <strong>
                      {speaker && speaker !== channel ? speaker + " · " : ""}
                      {channel}
                    </strong>
                    {context == null && (
                      <Button
                        variant="quiet"
                        onClick={() => {
                          search("");
                          jump(r.index);
                        }}
                      >
                        В контексте
                      </Button>
                    )}
                  </div>
                  {r.text}
                </article>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}

function Comparison({
  id,
  before,
  after,
}: {
  id: string;
  before: Brief;
  after: Brief;
}) {
  const [pairs, set] = useState<Pair[]>();
  const [error, fail] = useState("");
  const [only, toggle] = useState(true);
  const [point, open] = useState<Point>();
  const trigger = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    let active = true;
    invoke<Pair[]>("summary_compare", {
      id,
      before: before.artifact,
      after: after.artifact,
    })
      .then((d) => {
        if (active) set(d);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, before.artifact, after.artifact]);
  if (error) return <Feedback error message={error} />;
  if (!pairs) return <Feedback message="Сравниваем итоги…" />;
  const changes = pairs.filter((p) => p.changed).length;
  // Оставляем заголовок перед изменёнными пунктами даже при включённом фильтре.
  const visible = new Set<number>();
  let heading = -1;
  pairs.forEach((p, i) => {
    if (p.before?.heading || p.after?.heading) heading = i;
    if (p.changed) {
      visible.add(heading);
      visible.add(i);
    }
  });
  return (
    <>
      <div className="sc-results" hidden={!!point}>
        <div className="sc-tools">
          <label>
            <input
              type="checkbox"
              checked={only}
              onChange={(e) => toggle(e.target.checked)}
            />{" "}
            Только различия · {changes}
          </label>
          <span className="sc-minus">− Удалено</span>
          <span className="sc-plus">+ Добавлено</span>
          {before.template !== after.template && <small>Разные шаблоны</small>}
        </div>
        <div className="sc-scroll">
          {!changes && only && <Feedback message="Итоги совпадают" />}
          {pairs.map((p, i) => {
            if (only && !visible.has(i)) return null;
            return (
              <div className="sc-grid sc-pair" key={i}>
                {[p.before, p.after].map((c, k) => {
                  const doc = k ? after : before;
                  if (!c)
                    return (
                      <div key={k} className="sc-empty" aria-label="Нет пункта">
                        —
                      </div>
                    );
                  const marks = new Set(c.highlights);
                  const content = c.text
                    .split(/(\s+)/u)
                    .map((w, j) =>
                      j % 2 === 0 && marks.has(j / 2) ? (
                        k ? (
                          <ins key={j}>{w}</ins>
                        ) : (
                          <del key={j}>{w}</del>
                        )
                      ) : (
                        w
                      ),
                    );
                  return (
                    <div key={k}>
                      {c.heading ? (
                        <strong>
                          {c.highlights.length
                            ? content
                            : c.text.replace(/^#+\s*|^\*\*|\*\*$/gu, "")}
                        </strong>
                      ) : (
                        <>
                          <div>{content}</div>
                          <Button
                            variant="quiet"
                            aria-label={
                              "К репликам v" +
                              doc.brief_version +
                              " · " +
                              c.text.slice(0, 75)
                            }
                            onClick={(e) => {
                              trigger.current = e.currentTarget;
                              open({ doc, cell: c });
                            }}
                          >
                            <TextSearch />К репликам
                          </Button>
                        </>
                      )}
                    </div>
                  );
                })}
              </div>
            );
          })}
        </div>
      </div>
      {point && (
        <SourceList
          id={id}
          point={point}
          back={() => {
            open(undefined);
            requestAnimationFrame(() =>
              trigger.current?.focus({ preventScroll: true }),
            );
          }}
        />
      )}
    </>
  );
}

function Panel({
  id,
  items,
  selected,
}: {
  id: string;
  items: Brief[];
  selected?: string;
}) {
  const chosen = items.find((d) => d.artifact === selected) ?? items[0];
  const [right, setRight] = useState(
    chosen.brief_version > items.at(-1)!.brief_version ? chosen : items[0],
  );
  const earlier = items.filter((d) => d.brief_version < right.brief_version);
  const [left, setLeft] = useState(
    chosen.brief_version < right.brief_version
      ? chosen
      : (earlier.find((d) => d.template === right.template) ?? earlier[0]),
  );
  return (
    <div className="sc-panel">
      <div className="sc-grid sc-select">
        {[left, right].map((d, k) => (
          <label key={k}>
            {k ? "Поздняя версия" : "Ранняя версия"}
            <select
              value={d.artifact}
              onChange={(e) => {
                const next = items.find((a) => a.artifact === e.target.value)!;
                if (!k) setLeft(next);
                else {
                  setRight(next);
                  if (next.brief_version <= left.brief_version)
                    setLeft(
                      items.find((a) => a.brief_version < next.brief_version)!,
                    );
                }
              }}
            >
              {(k
                ? items.filter(
                    (a) => a.brief_version > items.at(-1)!.brief_version,
                  )
                : earlier
              ).map((a) => (
                <option key={a.artifact} value={a.artifact}>
                  Итоги · v{a.brief_version} ·{" "}
                  {new Date(a.created!).toLocaleString("ru-RU")}
                </option>
              ))}
            </select>
          </label>
        ))}
      </div>
      <Comparison
        key={left.artifact + "/" + right.artifact}
        id={id}
        before={left}
        after={right}
      />
    </div>
  );
}

export function SummaryCompare({
  id,
  docs,
  selected,
}: {
  id: string;
  docs: Doc[];
  selected?: string;
}) {
  const items = useMemo(
    () =>
      docs
        .filter(
          (d): d is Brief =>
            !!d.artifact && d.brief_version != null && !!d.body.trim(),
        )
        .sort(
          (a, b) =>
            b.brief_version - a.brief_version ||
            (b.created ?? 0) - (a.created ?? 0),
        ),
    [docs],
  );
  if (!items.length || items[0].brief_version === items.at(-1)!.brief_version)
    return null;
  return (
    <Modal
      title="Сравнение итогов"
      description="Выберите итоги двух версий расшифровки. Откройте пункт, чтобы проверить его по записи."
      closeLabel="Закрыть сравнение"
      trigger={
        <Button>
          <GitCompare />
          Сравнить итоги
        </Button>
      }
    >
      <Panel id={id} items={items} selected={selected} />
    </Modal>
  );
}
