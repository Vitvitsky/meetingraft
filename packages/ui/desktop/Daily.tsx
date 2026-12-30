import { useEffect, useState } from "react";
import { Button, Feedback } from "../src";
import { invoke } from "./bridge";
import { useSegmentPlayer } from "./segmentPlayer";

type Row = {
  index: number;
  start: number;
  channel: string;
  manual: boolean;
  duplicate: boolean;
  text: string;
  audio: boolean;
};
export type Selection = { mine: number[]; echo: number[] };
function stamp(ms: number) {
  const s = Math.floor(ms / 1000);
  return (
    String(Math.floor(s / 60)).padStart(2, "0") +
    ":" +
    String(s % 60).padStart(2, "0")
  );
}

export function Attribution({
  id,
  version,
  value,
  change,
}: {
  id: string;
  version: number;
  value: Selection;
  change: (v: Selection) => void;
}) {
  const player = useSegmentPlayer(id);
  const [rows, set] = useState<Row[]>();
  const [error, fail] = useState("");
  useEffect(() => {
    let current = true;
    invoke<{ rows: Row[] }>("editor_load", { id, version })
      .then((data) => {
        if (current) set(data.rows.filter((r) => r.channel === "mic"));
      })
      .catch((e) => {
        if (current) fail(String(e));
      });
    return () => {
      current = false;
    };
  }, [id, version]);
  if (error) return <Feedback error message={error} />;
  if (!rows?.length) return null;
  return (
    <details
      className="daily-select"
      onToggle={(e) => {
        if (!e.currentTarget.open) player.stop();
      }}
    >
      <summary>
        Микрофон · мои реплики ({value.mine.length}) · исключить эхо (
        {value.echo.length})
      </summary>
      <p>
        Выбор действует только на эти итоги. Ручные назначения сохраняются.
        Остальные реплики без имени не попадут в ваш раздел.
      </p>
      {player.error && <Feedback error message={player.error} />}
      <div>
        {rows.map((r) => (
          <div className="daily-row" key={r.index}>
            {r.audio ? (
              <Button
                aria-label={"Прослушать " + stamp(r.start)}
                onClick={() => player.play(version, r.index)}
              >
                {player.playing === r.index ? "■" : "▶"} {stamp(r.start)}
              </Button>
            ) : (
              <time>{stamp(r.start)}</time>
            )}
            <span>
              {r.duplicate && <b>Возможное эхо · </b>}
              {r.text}
            </span>
            <select
              aria-label={"Авторство " + stamp(r.start)}
              value={
                value.mine.includes(r.index)
                  ? "mine"
                  : value.echo.includes(r.index)
                    ? "echo"
                    : ""
              }
              onChange={(e) => {
                const mine = value.mine.filter((n) => n !== r.index),
                  echo = value.echo.filter((n) => n !== r.index);
                if (e.target.value === "mine") mine.push(r.index);
                if (e.target.value === "echo") echo.push(r.index);
                change({ mine, echo });
              }}
            >
              <option value="">{r.manual ? "Назначено" : "Без имени"}</option>
              {!r.manual && <option value="mine">Это я</option>}
              <option value="echo">Эхо</option>
            </select>
          </div>
        ))}
      </div>
    </details>
  );
}

export function CitedText({
  id,
  version,
  text,
}: {
  id: string;
  version: number;
  text: string;
}) {
  const player = useSegmentPlayer(id);
  function entry(line: string, i: number) {
    const match = line.trim().match(/^- ((?:\[\d+:\d\d · #\d+\] )+)(.+)$/);
    if (!match)
      return (
        <div key={i}>
          {line}
          {"\n"}
        </div>
      );
    const refs = Array.from(match[1].matchAll(/\[(\d+:\d\d) · #(\d+)\]/g));
    const daily = match[2].match(/^(Сделано|Планы|Блокеры|Проверить) — (.+)$/);
    return (
      <div key={i} className="daily-point">
        <span className="source-times">
          {refs.map(([, time, ref], n) => {
            const index = Number(ref);
            return (
              <button
                key={n}
                type="button"
                className="daily-link"
                aria-label={"Реплика " + time}
                title={"Реплика #" + ref + " · v" + version}
                aria-pressed={player.playing === index}
                onClick={() => player.play(version, index)}
              >
                {player.playing === index ? "■" : "▶"} {time}
              </button>
            );
          })}
        </span>
        <span>
          {daily && daily[1] !== "Проверить" && <strong>{daily[1]} · </strong>}
          {daily?.[2] ?? match[2]}
        </span>
      </div>
    );
  }
  return (
    <>
      {player.error && <Feedback error message={player.error} />}
      {text.split(/(?=^## )/m).map((part, i) => {
        const lines = part.trimEnd().split("\n");
        if (!part.startsWith("## ") || !part.includes(" · #"))
          return <div key={i}>{lines.map(entry)}</div>;
        const title = lines.shift()!.slice(3);
        const uncertain = lines.filter((line) =>
          /^- \[\d+:\d\d · #\d+\] Проверить — .+/.test(line),
        );
        const tasks = lines.filter((line) => !uncertain.includes(line));
        return (
          <section className="daily-group" key={i}>
            <h3>{title}</h3>
            {tasks.map(entry)}
            {!!uncertain.length && (
              <details
                onToggle={(e) => {
                  if (!e.currentTarget.open) player.stop();
                }}
              >
                <summary>
                  Проверить и послушать контекст · {uncertain.length}
                </summary>
                {uncertain.map(entry)}
              </details>
            )}
          </section>
        );
      })}
    </>
  );
}
