import { Lan, type Target } from "./Lan";
import { useEffect, useState } from "react";
import {
  Captions,
  FileText,
  Sparkles,
  Plus,
  RefreshCw,
  Pencil,
  Trash2,
  Server,
} from "lucide-react";
import { Button, Modal, Feedback } from "../src";
import { invoke } from "./bridge";
import "./models.css";

const providers = {
  ollama: ["Ollama", "http://127.0.0.1:11434"],
  lmstudio: ["LM Studio", "http://127.0.0.1:1234"],
  openai_compat: ["OpenAI-совместимый", "http://127.0.0.1:8080"],
};
type Provider = keyof typeof providers;
type Profile = {
  id: string;
  name: string;
  model: string;
  url: string;
  provider: Provider;
};
type Settings = {
  live: string;
  batch: string;
  post: string | null;
  profiles: Profile[];
};
export type Snapshot = {
  external?: string[];
  lan?: Target | null;
  keychain?: boolean;
  lan_error?: string;
  settings: Settings;
  persisted: boolean;
  inventory: { whisper: string[]; gigaam: boolean; automatic: string | null };
};

function ProfileEditor({
  profile,
  apply,
}: {
  profile?: Profile;
  apply: (value: Profile) => void;
}) {
  const initial: Profile = profile ?? {
    id: "",
    name: "",
    provider: "ollama",
    url: providers.ollama[1],
    model: "",
  };
  const [open, setOpen] = useState(false);
  const [p, set] = useState(initial);
  const [catalog, show] = useState<string[]>([]);
  const [error, fail] = useState("");
  const [busy, wait] = useState(false);
  async function query() {
    wait(true);
    fail("");
    show([]);
    try {
      const ids = await invoke<string[]>("local_models", {
        provider: p.provider,
        url: p.url.trim(),
      });
      show(ids);
      if (!ids.length) fail("На сервере нет моделей");
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <Modal
      title={profile ? "Изменить профиль" : "Добавить модель"}
      description="Только локальный сервер. Укажите адрес без /v1 или /api."
      open={open}
      onOpenChange={(v) => {
        if (v) {
          set(initial);
          show([]);
          fail("");
        }
        setOpen(v);
      }}
      closeLabel="Закрыть"
      trigger={
        profile ? (
          <Button
            disabled={busy}
            variant="quiet"
            aria-label={"Изменить " + profile.name}
          >
            <Pencil />
          </Button>
        ) : (
          <Button disabled={busy}>
            <Plus />
            Добавить модель
          </Button>
        )
      }
    >
      <form
        className="model-form"
        onSubmit={(e) => {
          e.preventDefault();
          apply({
            ...p,
            name: p.name.trim(),
            model: p.model.trim(),
            url: p.url.trim(),
            id: p.id || crypto.getRandomValues(new Uint32Array(4)).join("-"),
          });
          setOpen(false);
        }}
      >
        <label>
          Название профиля
          <input
            required
            maxLength={100}
            value={p.name}
            placeholder="Например, Итоги встреч"
            onChange={(e) => set({ ...p, name: e.target.value })}
          />
        </label>
        <label>
          Сервер
          <select
            disabled={busy}
            value={p.provider}
            onChange={(e) => {
              const provider = e.target.value as Provider;
              set({ ...p, provider, url: providers[provider][1], model: "" });
              show([]);
              fail("");
            }}
          >
            {Object.entries(providers).map(([k, [label]]) => (
              <option key={k} value={k}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Базовый адрес
          <input
            required
            type="url"
            disabled={busy}
            value={p.url}
            onChange={(e) => {
              set({ ...p, url: e.target.value });
              show([]);
              fail("");
            }}
          />
        </label>
        <Button disabled={busy} onClick={query}>
          {busy ? "Запрос…" : "Получить список моделей"}
        </Button>
        {error && <Feedback error message={error} />}
        {catalog.length > 0 && (
          <label>
            На сервере
            <select
              value={catalog.includes(p.model) ? p.model : ""}
              onChange={(e) => set({ ...p, model: e.target.value })}
            >
              <option value="">Выберите модель</option>
              {catalog.map((id) => (
                <option key={id}>{id}</option>
              ))}
            </select>
          </label>
        )}
        <label>
          ID модели
          <input
            required
            maxLength={256}
            placeholder="Введите вручную или выберите из списка"
            value={p.model}
            onChange={(e) => set({ ...p, model: e.target.value })}
          />
        </label>
        <Button
          disabled={busy || !p.model.trim() || !p.name.trim()}
          type="submit"
          variant="primary"
        >
          {profile ? "Применить" : "Добавить профиль"}
        </Button>
      </form>
    </Modal>
  );
}

export function Models({ onDirty }: { onDirty: (value: boolean) => void }) {
  const [saved, store] = useState<Snapshot>();
  const [draft, set] = useState<Settings>();
  const [busy, wait] = useState(true);
  const [error, fail] = useState("");
  const [success, notify] = useState(false);
  const dirty = draft !== saved?.settings;
  useEffect(() => onDirty(dirty || busy), [dirty, busy, onDirty]);
  async function sync(settings?: Settings) {
    wait(true);
    fail("");
    notify(false);
    try {
      const next = await invoke<Snapshot>(
        settings ? "model_settings_save" : "model_settings_load",
        settings ? { settings } : undefined,
      );
      store(next);
      set(next.settings);
      notify(!!settings);
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    void sync();
  }, []);
  if (!draft || !saved)
    return (
      <main>
        <h1>Модели</h1>
        {error ? (
          <>
            <Feedback error message={error} />
            <Button onClick={() => sync()}>Повторить</Button>
          </>
        ) : (
          "Проверяем файлы моделей…"
        )}
      </main>
    );
  const { whisper, automatic } = saved.inventory;
  const auto = automatic?.replace(/^ggml-|\.bin$/g, "") ?? "нет файлов";
  function change(patch: Partial<Settings>) {
    set({ ...draft!, ...patch });
    fail("");
    notify(false);
  }
  const options = ["base", "small", "large-v3-turbo"].map((id) => (
    <option key={id} value={id} disabled={!whisper.includes(id)}>
      Whisper {id}
      {!whisper.includes(id) ? " · нет файла" : ""}
    </option>
  ));
  return (
    <main className="models">
      <div className="heading">
        <h1>Модели</h1>
        <Button disabled={busy || dirty} onClick={() => sync()}>
          <RefreshCw />
          Обновить
        </Button>
      </div>
      <fieldset disabled={busy}>
        <div className="model-box">
          <label>
            <Captions />
            <span>
              Живые субтитры<small>Распознавание во время встречи</small>
            </span>
            <select
              aria-label="Живые субтитры"
              value={draft.live}
              onChange={(e) => change({ live: e.target.value })}
            >
              <option value="auto">Авто · {auto}</option>
              {options}
            </select>
          </label>
          <label>
            <FileText />
            <span>
              Финальная расшифровка
              <small>
                Авто использует Whisper. Гибрид сравнивает каждую реплику на
                русском в двух моделях и учитывает глоссарий.
              </small>
            </span>
            <select
              aria-label="Финальная расшифровка"
              value={draft.batch}
              onChange={(e) => change({ batch: e.target.value })}
            >
              <BatchOptions snapshot={saved} value={draft.batch} />
            </select>
          </label>
          <label>
            <Sparkles />
            <span>
              Постобработка<small>Итоги, решения и задачи</small>
            </span>
            <select
              aria-label="Постобработка"
              value={draft.post ?? ""}
              onChange={(e) => change({ post: e.target.value || null })}
            >
              <option value="">Встроенные шаблоны</option>
              {draft.profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
        </div>
        {(!automatic ||
          [draft.live, draft.batch].some(
            (id) =>
              !["auto", "whisper", ...(saved.external ?? [])].includes(id) &&
              !whisper.includes(id),
          )) && (
          <Feedback
            error
            message={
              draft.batch === "gigaam"
                ? "Прежняя GigaAM v3 недоступна. Выберите модель финальной расшифровки и сохраните настройки."
                : "Проверьте установку выбранных моделей и обновите список."
            }
          />
        )}
        <div className="heading">
          <h2>Локальные профили</h2>
          <ProfileEditor
            apply={(p) => change({ profiles: [...draft.profiles, p] })}
          />
        </div>
        {draft.profiles.length === 0 ? (
          <p>
            Добавьте модели из Ollama, LM Studio или локального
            OpenAI-совместимого сервера. Выберите нужный профиль для
            постобработки выше.
          </p>
        ) : (
          <div className="model-box">
            {draft.profiles.map((p) => (
              <div key={p.id}>
                <Server />
                <span>
                  {p.name}
                  {draft.post === p.id && <b>Выбран</b>}
                  <small>
                    {providers[p.provider][0]} · {p.model} · {p.url}
                  </small>
                </span>
                <ProfileEditor
                  profile={p}
                  apply={(next) =>
                    change({
                      profiles: draft.profiles.map((item) =>
                        item.id === p.id ? next : item,
                      ),
                    })
                  }
                />
                <Button
                  variant="quiet"
                  aria-label={"Удалить " + p.name}
                  disabled={draft.post === p.id}
                  title={
                    draft.post === p.id
                      ? "Сначала смените профиль постобработки"
                      : "Удалить"
                  }
                  onClick={() =>
                    change({
                      profiles: draft.profiles.filter(
                        (item) => item.id !== p.id,
                      ),
                    })
                  }
                >
                  <Trash2 />
                </Button>
              </div>
            ))}
          </div>
        )}
        {saved.lan_error ? (
          <Feedback error message={saved.lan_error} />
        ) : (
          saved.keychain && (
            <Lan
              current={saved.lan}
              changed={(lan) => store({ ...saved, lan })}
            />
          )
        )}
      </fieldset>
      <div className="model-actions">
        {error && <Feedback error message={error} />}
        <div className="heading">
          <span role="status">
            {success
              ? "Сохранено. Перейдите в MeetingRaft для применения."
              : dirty
                ? "Есть изменения. Сохраните или отмените их."
                : saved.persisted
                  ? "Настройки сохранены на этом устройстве"
                  : "Пока действуют настройки macOS. Сохранение заменит назначения."}
          </span>
          {dirty && (
            <Button
              disabled={busy}
              onClick={() => {
                set(saved.settings);
                fail("");
              }}
            >
              Отменить
            </Button>
          )}
          <Button
            variant="primary"
            disabled={busy || (!dirty && saved.persisted)}
            onClick={() => sync(draft)}
          >
            Сохранить
          </Button>
        </div>
      </div>
    </main>
  );
}

export const batchNames: Record<string, string> = {
  "gigaam-v4": "GigaAM v4 · по паузам",
  tinyasr: "TinyASR · по паузам",
  "hybrid-v4-turbo": "Гибрид · GigaAM v4 + Whisper large-v3-turbo",
};
export function BatchOptions({
  snapshot,
  value,
}: {
  snapshot: Snapshot;
  value: string;
}) {
  const { whisper, automatic } = snapshot.inventory;
  const extra = snapshot.external ?? [];
  return (
    <>
      <option value="auto" disabled={!automatic}>
        Авто · Whisper {automatic?.replace(/^ggml-|\.bin$/g, "")}
      </option>
      <option value="whisper" disabled={!automatic}>
        Whisper · автоматически
      </option>
      {whisper.map((id) => (
        <option key={id} value={id}>
          Whisper {id}
        </option>
      ))}
      {extra.map((id) => (
        <option key={id} value={id}>
          {batchNames[id] ?? id}
        </option>
      ))}
      {!["auto", "whisper", ...whisper, ...extra].includes(value) && (
        <option disabled value={value}>
          {value === "gigaam" ? "GigaAM v3" : value} · недоступна
        </option>
      )}
    </>
  );
}
