import { useEffect, useState } from "react";
import {
  ArrowRight,
  Plus,
  Pencil,
  Trash2,
  RefreshCw,
  FileSpreadsheet,
  BookOpen,
} from "lucide-react";
import { Button, Feedback } from "../src";
import { invoke } from "./bridge";
import "./dictionary.css";

type Entry = {
  id: string;
  surface: string;
  canonical: string;
  language: string;
  meeting: string;
  replacement: boolean;
};
type Page = {
  entries: Entry[];
  revision: string;
  added: number;
  skipped: number;
};
type Props = {
  meetings: { id: string; label: string }[];
  onDirty: (value: boolean) => void;
};
const blank: Entry = {
  id: "",
  surface: "",
  canonical: "",
  language: "ru",
  meeting: "",
  replacement: true,
};
function serialize(entries: Entry[]) {
  const quote = (s: string) => '"' + s.replaceAll('"', '""') + '"';
  return [
    "surface,canonical,language,scope,meeting_id,kind",
    ...entries.map((t) =>
      [
        t.surface,
        t.canonical,
        t.language,
        t.meeting ? "meeting" : "global",
        t.meeting,
        t.replacement ? "replacement" : "hint",
      ]
        .map(quote)
        .join(","),
    ),
  ].join("\n");
}
export function Dictionary({ meetings, onDirty }: Props) {
  const [page, set] = useState<Page>();
  const [entry, edit] = useState<Entry>();
  const [mode, open] = useState<"import" | "export" | "delete" | "form">();
  const [csv, write] = useState("");
  const [query, search] = useState("");
  const [scope, filter] = useState("*");
  const [busy, wait] = useState(false);
  const [error, fail] = useState("");
  const [notice, notify] = useState("");
  const all = page?.entries ?? [];
  const names = new Map(meetings.map((m) => [m.id, m.label]));
  const visible = all
    .filter(
      (t) =>
        (scope === "*" || t.meeting === scope) &&
        [t.canonical, t.surface].some((s) =>
          s.toLowerCase().includes(query.trim().toLowerCase()),
        ),
    )
    .sort((a, b) => a.canonical.localeCompare(b.canonical, "ru"));
  const close = () => {
    edit(undefined);
    open(undefined);
    write("");
    fail("");
    notify("");
  };
  async function send(action: string, params: Record<string, unknown> = {}) {
    wait(true);
    fail("");
    notify("");
    try {
      const next = await invoke<Page>("dictionary", {
        request: { action, ...params },
        revision: page?.revision ?? "",
      });
      set(next);
      close();
      if (action === "import")
        notify("Добавлено " + next.added + " · пропущено " + next.skipped);
      if (action === "save" || action === "delete")
        notify(action === "save" ? "Термин сохранён" : "Термин удалён");
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    void send("list");
  }, []);
  useEffect(() => {
    onDirty(!!mode || busy);
    return () => onDirty(false);
  }, [mode, busy, onDirty]);
  async function saveFile() {
    wait(true);
    fail("");
    try {
      const name = await invoke<string>("dictionary_export", {
        ids: visible.map((t) => t.id),
        revision: page?.revision,
      });
      close();
      notify("В папке загрузок сохранён " + name);
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  const options = (
    <>
      <option value="">Все встречи · общий словарь</option>
      {meetings.map((m) => (
        <option key={m.id} value={m.id}>
          {m.label}
        </option>
      ))}
    </>
  );
  return (
    <main className="models dictionary">
      <div className="heading">
        <h1>Глоссарий</h1>
        {!mode && (
          <>
            <Button
              disabled={busy}
              aria-label="Обновить словарь"
              onClick={() => send("list")}
            >
              <RefreshCw />
            </Button>
            <Button
              disabled={!page || busy}
              onClick={() => {
                close();
                open("import");
              }}
            >
              <FileSpreadsheet />
              Импорт CSV
            </Button>
            <Button
              disabled={!visible.length || busy}
              onClick={() => {
                close();
                write(serialize(visible));
                open("export");
              }}
            >
              Экспорт CSV
            </Button>
            <Button
              disabled={!page || busy}
              variant="primary"
              onClick={() => {
                close();
                edit({ ...blank, meeting: scope === "*" ? "" : scope });
                open("form");
              }}
            >
              <Plus />
              Добавить
            </Button>
          </>
        )}
      </div>
      {error && <Feedback error message={error} />}
      {notice && <p role="status">{notice}</p>}
      {mode ? (
        <fieldset disabled={busy}>
          {mode === "form" && entry && (
            <form
              className="model-form"
              onSubmit={(e) => {
                e.preventDefault();
                void send("save", { entry });
              }}
            >
              <h2>{entry.id ? "Изменить термин" : "Новый термин"}</h2>
              <div className="dict-fields">
                <label>
                  Как распознано
                  <input
                    autoFocus
                    required
                    maxLength={200}
                    placeholder="графану"
                    value={entry.surface}
                    onChange={(e) =>
                      edit({ ...entry, surface: e.target.value })
                    }
                  />
                </label>
                <label>
                  Как писать
                  <input
                    required
                    maxLength={200}
                    placeholder="Grafana"
                    value={entry.canonical}
                    onChange={(e) =>
                      edit({ ...entry, canonical: e.target.value })
                    }
                  />
                </label>
                <label>
                  Язык
                  <select
                    value={entry.language}
                    onChange={(e) =>
                      edit({ ...entry, language: e.target.value })
                    }
                  >
                    <option value="ru">Русский</option>
                    <option value="en">English</option>
                    <option value="es">Español</option>
                  </select>
                </label>
                <label>
                  Действие
                  <select
                    value={String(entry.replacement)}
                    onChange={(e) =>
                      edit({ ...entry, replacement: e.target.value === "true" })
                    }
                  >
                    <option value="true">Автозамена</option>
                    <option value="false">Подсказка Whisper</option>
                  </select>
                </label>
              </div>
              <label>
                Где применять
                <select
                  value={entry.meeting}
                  onChange={(e) => edit({ ...entry, meeting: e.target.value })}
                >
                  {options}
                </select>
              </label>
              <p>
                {entry.replacement
                  ? "Заменяет целые слова и фразы. Для другого произношения добавьте ещё один вариант."
                  : "Помогает Whisper выбрать написание. Готовый текст не меняется."}
              </p>
              <div className="tr-buttons">
                <Button type="button" onClick={close}>
                  Отмена
                </Button>
                <Button type="submit" variant="primary">
                  Сохранить
                </Button>
              </div>
            </form>
          )}
          {mode === "delete" && entry && (
            <>
              <h2>Удалить «{entry.surface}»?</h2>
              <p>Ранее созданные расшифровки сохранятся.</p>
              <div className="tr-buttons">
                <Button onClick={close}>Отмена</Button>
                <Button onClick={() => send("delete", { id: entry.id })}>
                  Удалить
                </Button>
              </div>
            </>
          )}
          {(mode === "import" || mode === "export") && (
            <>
              <h2>
                {mode === "import"
                  ? "Импорт CSV"
                  : "Экспорт CSV · " + visible.length}
              </h2>
              {mode === "import" ? (
                <>
                  <p>
                    Выберите файл UTF-8 до 2 МБ или вставьте CSV с заголовком.
                    Дубли и неверные строки будут пропущены. Без колонки kind
                    строки станут автозаменами.
                  </p>
                  <input
                    aria-label="Файл CSV"
                    type="file"
                    accept=".csv,text/csv"
                    onChange={async (e) => {
                      const f = e.target.files?.[0];
                      if (!f) return;
                      write("");
                      fail("");
                      if (f.size > 2000000) return fail("Файл больше 2 МБ");
                      try {
                        write(await f.text());
                      } catch {
                        fail("Не удалось прочитать файл");
                      }
                    }}
                  />
                </>
              ) : (
                <p>
                  Проверьте строки перед сохранением файла в папку загрузок.
                  Экспорт учитывает текущие фильтры.
                </p>
              )}
              <textarea
                aria-label="Текст CSV"
                rows={12}
                readOnly={mode === "export"}
                value={csv}
                placeholder={
                  "surface,canonical,language,scope,meeting_id,kind\nграфану,Grafana,ru,global,,replacement"
                }
                onChange={(e) => write(e.target.value)}
                onFocus={(e) => {
                  if (mode === "export") e.target.select();
                }}
              />
              <div className="tr-buttons">
                <Button onClick={close}>Закрыть</Button>
                {mode === "export" && (
                  <Button variant="primary" onClick={saveFile}>
                    Сохранить CSV
                  </Button>
                )}
                {mode === "import" && (
                  <Button
                    disabled={!csv.trim()}
                    variant="primary"
                    onClick={() => send("import", { csv })}
                  >
                    Импортировать
                  </Button>
                )}
              </div>
            </>
          )}
        </fieldset>
      ) : (
        <>
          <p>
            Подсказки помогают Whisper. Автозамены действуют при распознавании.
            Для готовой записи выберите «Применить глоссарий» в редакторе.
          </p>
          <div className="dict-filter">
            <input
              type="search"
              placeholder="Поиск по слову или произношению"
              aria-label="Поиск по словарю"
              value={query}
              onChange={(e) => search(e.target.value)}
            />
            <select
              aria-label="Область словаря"
              value={scope}
              onChange={(e) => filter(e.target.value)}
            >
              <option value="*">Все словари</option>
              {options}
            </select>
          </div>
          <p>
            Показано {visible.length} из {all.length}
          </p>
          {visible.length === 0 && !busy && page ? (
            <div className="dict-empty">
              <BookOpen />
              <h2>
                {all.length ? "Совпадений нет" : "Добавьте первый термин"}
              </h2>
            </div>
          ) : (
            <div className="model-box">
              {visible.map((t) => (
                <div key={t.id}>
                  <span>
                    {t.surface}
                    <small>
                      {t.language.toUpperCase()} ·{" "}
                      {t.replacement ? "Автозамена" : "Подсказка"}
                    </small>
                  </span>
                  <ArrowRight />
                  <span>
                    {t.canonical}
                    <small>
                      {t.meeting
                        ? (names.get(t.meeting) ?? "Архивная встреча")
                        : "Все встречи"}
                    </small>
                  </span>
                  <Button
                    disabled={busy}
                    aria-label={"Изменить " + t.surface}
                    onClick={() => {
                      close();
                      edit(t);
                      open("form");
                    }}
                  >
                    <Pencil />
                  </Button>
                  <Button
                    disabled={busy}
                    aria-label={"Удалить " + t.surface}
                    onClick={() => {
                      close();
                      edit(t);
                      open("delete");
                    }}
                  >
                    <Trash2 />
                  </Button>
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </main>
  );
}
