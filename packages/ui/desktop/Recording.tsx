import { useEffect, useRef, useState } from "react";
import {
  AudioLines,
  Captions,
  Mic,
  MonitorSpeaker,
  Square,
  CircleCheck,
} from "lucide-react";
import { Button, Feedback, Modal } from "../src";
import { invoke } from "./bridge";
import "./recording.css";

type Status =
  "idle" | "starting" | "recording" | "stopping" | "finished" | "error";
interface Report {
  status: Status;
  id: string;
  seconds: number;
  mic: number;
  system: number;
  lines: { channel: string; text: string; partial: boolean }[];
  error: string;
  stalled: boolean;
}
const idle: Report = {
  status: "idle",
  id: "",
  seconds: 0,
  mic: 0,
  system: 0,
  lines: [],
  error: "",
  stalled: false,
};
const active = (r: Report) =>
  ["starting", "recording", "stopping"].includes(r.status);

export function useRecording() {
  const [report, set] = useState<Report>();
  const [warning, warn] = useState("");
  const [busy, wait] = useState(false);
  const [revision, refresh] = useState(0);
  const session = useRef(0);
  useEffect(() => {
    const version = revision;
    let closed = false;
    let timer: number;
    async function poll() {
      try {
        const next = await invoke<Report | null>("recording_status");
        if (closed || version !== session.current) return;
        if (!next?.status) return;
        set(next);
        if (active(next)) warn("");
        if (!active(next)) return;
      } catch {
        if (closed || version !== session.current) return;
        if (!version) return;
        warn("Нет ответа от процесса записи. Проверяем состояние…");
      }
      timer = window.setTimeout(poll, 180);
    }
    void poll();
    return () => {
      closed = true;
      window.clearTimeout(timer);
    };
  }, [revision]);
  async function command(name: "start" | "stop" | "dismiss") {
    session.current++;
    wait(true);
    warn("");
    try {
      await invoke("recording_" + name);
      if (name === "dismiss") set(idle);
      if (name === "start") set({ ...idle, status: "starting" });
    } catch (e) {
      warn(String(e));
    } finally {
      wait(false);
      refresh(session.current);
    }
  }
  return { report, warning, command, busy };
}

type Controller = ReturnType<typeof useRecording>;
export function RecordButton({ control }: { control: Controller }) {
  const [open, show] = useState(false);
  return (
    <Modal
      open={open}
      onOpenChange={show}
      title="Записать встречу"
      closeLabel="Закрыть"
      description="Микрофон и звук всех приложений сохранятся отдельными дорожками на этом Mac. Субтитры создаст локальный Whisper."
      trigger={
        <Button variant="primary" disabled={control.busy}>
          <AudioLines />
          Новая запись
        </Button>
      }
    >
      <p>
        Закройте прежний клиент MeetingRaft. При первом запуске разрешите
        Desktop доступ к микрофону и системному звуку.
      </p>
      <Button
        variant="primary"
        onClick={() => {
          show(false);
          void control.command("start");
        }}
      >
        Начать запись
      </Button>
    </Modal>
  );
}

function Level({ mic = false, value }: { mic?: boolean; value: number }) {
  const title = mic ? "Микрофон" : "Системный звук";
  return (
    <div className="rec-level">
      {mic ? <Mic /> : <MonitorSpeaker />}
      <strong>{title}</strong>
      <meter min={0} max={1} value={value} aria-label={title} />
      <small>{value > 0.004 ? "Сигнал" : "Тишина"}</small>
    </div>
  );
}

export function Recording({
  control,
  back,
}: {
  control: Controller;
  back: (id: string) => void;
}) {
  const { report: r, warning, busy, command } = control;
  const log = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  useEffect(() => {
    const el = log.current;
    if (el && follow.current) el.scrollTop = el.scrollHeight;
  }, [r]);
  if (!r) return null;
  const live = r.status === "recording";
  const done = r.status === "finished";
  const time = [
    Math.floor(r.seconds / 3600),
    Math.floor(r.seconds / 60) % 60,
    r.seconds % 60,
  ]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
  return (
    <main className="rec" data-live={live}>
      <div className="heading">
        <h1>
          {live
            ? "Идёт запись"
            : done
              ? "Встреча сохранена"
              : r.status === "error"
                ? "Запись прервана"
                : r.status === "stopping"
                  ? "Сохранение…"
                  : "Подключение…"}
        </h1>
        <time>{time}</time>
        {active(r) ? (
          <Button
            variant="danger"
            disabled={busy || r.status === "stopping"}
            onClick={() => command("stop")}
          >
            <Square />
            {r.status === "starting" ? "Отменить" : "Остановить"}
          </Button>
        ) : (
          <Button
            variant="primary"
            disabled={busy}
            onClick={async () => {
              await command("dismiss");
              back(r.id);
            }}
          >
            {done ? "Открыть встречу" : "К библиотеке"}
          </Button>
        )}
      </div>
      {warning && <Feedback error message={warning} />}
      {r.stalled && (
        <Feedback
          error
          message="Нет новых данных от записи. Проверьте состояние каналов."
        />
      )}
      {r.error && <Feedback error message={r.error} />}
      {r.status === "starting" && (
        <p role="status">
          Ожидаем разрешения macOS, загрузку Whisper и звук с обоих входов.
          Дождитесь статуса «Идёт запись».
        </p>
      )}
      {done && (
        <p className="rec-saved">
          <CircleCheck />
          Обе дорожки доступны для чтения. Аудио сохранено локально.
        </p>
      )}
      {live && (
        <div className="rec-levels">
          <Level mic value={r.mic} />
          <Level value={r.system} />
        </div>
      )}
      {(live || r.lines.length > 0) && (
        <section className="rec-pane">
          <h2>
            <Captions />
            Живые субтитры
          </h2>
          <div
            ref={log}
            className="rec-log"
            onScroll={(e) => {
              const el = e.currentTarget;
              follow.current =
                el.scrollHeight - el.scrollTop - el.clientHeight < 45;
            }}
          >
            {r.lines.length === 0 ? (
              <p>
                Скажите несколько слов. Субтитры появятся после распознавания
                речи.
              </p>
            ) : (
              r.lines.map((line, i) => (
                <div className="rec-line" key={i} data-channel={line.channel}>
                  <strong>
                    {line.channel === "mic"
                      ? "Вы"
                      : line.channel === "system"
                        ? "Система"
                        : "Аудио"}
                  </strong>
                  <span data-partial={line.partial}>{line.text}</span>
                </div>
              ))
            )}
          </div>
        </section>
      )}
    </main>
  );
}
