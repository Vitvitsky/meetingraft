import { useState } from "react";
import { Server } from "lucide-react";
import { Button, Feedback, Modal } from "../src";
import { invoke } from "./bridge";

export type Target = { url: string; model: string };
export function Lan({
  current,
  changed,
}: {
  current?: Target | null;
  changed: (target: Target | null) => void;
}) {
  const [open, show] = useState(false);
  const [url, setUrl] = useState("");
  const [model, setModel] = useState("");
  const [key, setKey] = useState("");
  const [busy, wait] = useState(false);
  const [error, fail] = useState("");
  const [removing, remove] = useState(false);
  function toggle(v: boolean) {
    if (busy) return;
    setUrl(current?.url ?? "");
    setModel(current?.model ?? "");
    setKey("");
    fail("");
    remove(false);
    show(v);
  }
  async function save() {
    wait(true);
    fail("");
    try {
      const next = await invoke<Target | null>("lan_configure", {
        target: removing ? null : { url: url.trim(), model: model.trim() },
        key: removing ? "" : key.trim(),
      });
      changed(next);
      show(false);
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      setKey("");
    }
  }
  return (
    <>
      <h2>Локальная сеть</h2>
      <div className="model-box">
        <div>
          <Server />
          <span>
            {current?.model ?? "OpenAI-совместимый сервер"}
            <small>{current?.url}</small>
            <small>
              Только для итогов и писем. Передача текста требует подтверждения.
            </small>
          </span>
          <Modal
            open={open}
            onOpenChange={toggle}
            title="Сетевой профиль"
            description="Отдельный профиль в связке ключей macOS. Изменения применяются сразу."
            closeLabel="Закрыть"
            trigger={
              <Button>
                {current ? "Изменить подключение" : "Подключить сервер"}
              </Button>
            }
          >
            <form
              className="model-form"
              onSubmit={(e) => {
                e.preventDefault();
                void save();
              }}
            >
              {removing ? (
                <strong>Удалить профиль и его ключ из связки ключей?</strong>
              ) : (
                <>
                  <label>
                    Адрес без /v1
                    <input
                      type="url"
                      required
                      placeholder="https://192.168.1.2:8001"
                      value={url}
                      onChange={(e) => setUrl(e.target.value)}
                    />
                  </label>
                  <label>
                    ID модели
                    <input
                      required
                      value={model}
                      onChange={(e) => setModel(e.target.value)}
                    />
                  </label>
                  <label>
                    Ключ API
                    <input
                      autoComplete="off"
                      type="password"
                      required
                      value={key}
                      placeholder="Введите ключ без Bearer"
                      onChange={(e) => setKey(e.target.value)}
                    />
                  </label>
                  {url.startsWith("http://") && (
                    <Feedback message="HTTP не шифрует ключ и текст. Используйте только доверенную сеть." />
                  )}
                </>
              )}
              {error && <Feedback error message={error} />}
              <div className="flex items-center flex-wrap gap-2">
                <Button
                  type="submit"
                  disabled={busy}
                  variant={removing ? "danger" : "primary"}
                >
                  {removing
                    ? "Удалить профиль и ключ"
                    : "Сохранить подключение"}
                </Button>
                {current && (
                  <Button disabled={busy} onClick={() => remove(!removing)}>
                    {removing ? "Отмена" : "Удалить подключение"}
                  </Button>
                )}
              </div>
            </form>
          </Modal>
        </div>
      </div>
    </>
  );
}
