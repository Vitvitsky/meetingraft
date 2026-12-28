import type { Target } from "./Lan";
import { useState, useRef } from "react";
import { Copy, Mail, Pencil, Plus, Sparkles, Trash2 } from "lucide-react";
import { Button, Feedback, Modal } from "../src";
import { invoke } from "./bridge";
import "./summaries.css";

type Template = {
  id: string;
  name: string;
  letter: boolean;
  instructions: string;
};
type Profile = { id: string; name: string; model: string };
type Config = {
  lan?: Target | null;
  settings: { profiles: Profile[]; post: string | null };
};
type Props = {
  id: string;
  version: number;
  fingerprint: string;
  saved: (id: string | null) => void;
  models: () => void;
};
const generating = "Модель готовит черновик…";
const basic = "builtin.brief";
const follow = "builtin.follow_up";

export function Summaries({ id, version, fingerprint, saved, models }: Props) {
  const ticket = useRef(0);
  const [open, show] = useState(false);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [selected, choose] = useState(basic);
  const [editing, edit] = useState<Template>();
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [lan, setLan] = useState<Target | null>(null);
  const [profile, setProfile] = useState("");
  const [draft, setDraft] = useState<string>();
  const [error, fail] = useState("");
  const [busy, wait] = useState("");
  const [confirm, ask] = useState<"lan" | "delete" | "close" | "reset">();
  const item = templates.find((t) => t.id === selected);
  const network = profile === "@lan" && lan;
  const source = { id, version, fingerprint, template: selected };
  async function run(status: string, action: () => Promise<void>) {
    const request = ++ticket.current;
    wait(status);
    fail("");
    ask(undefined);
    try {
      await action();
    } catch (e) {
      if (request === ticket.current) fail(String(e));
    } finally {
      if (request === ticket.current) wait("");
    }
  }
  function generate() {
    void run(generating, async () => {
      const request = ticket.current;
      const text = network
        ? await invoke<string>("lan_generate", { source, confirmed: network })
        : await invoke<string>("summary_generate", { source, profile });
      if (request === ticket.current) setDraft(text);
    });
  }
  function start(template: string) {
    choose(template);
    show(true);
    edit(undefined);
    setDraft(undefined);
    setTemplates([]);
    setProfiles([]);
    setProfile("");
    setLan(null);
    void run("Загрузка шаблонов…", async () => {
      setTemplates(await invoke<Template[]>("summary_templates"));
      const { settings, lan } = await invoke<Config>("model_settings_load");
      setLan(lan ?? null);
      setProfiles(settings.profiles);
      setProfile(settings.post === "@lan" ? "" : (settings.post ?? ""));
    });
  }
  function update(value: Template, remove = false) {
    void run(remove ? "Удаляем шаблон…" : "Сохраняем шаблон…", async () => {
      const list = await invoke<Template[]>("summary_template_change", {
        item: value,
        remove,
      });
      setTemplates(list);
      choose(
        remove ? (value.letter ? follow : basic) : list[list.length - 1].id,
      );
      edit(undefined);
    });
  }
  function close() {
    if (busy === generating) {
      ++ticket.current;
      wait("");
      show(false);
      return;
    }
    if (busy) return;
    if (editing || draft !== undefined) ask("close");
    else show(false);
  }
  const title = editing
    ? "Конструктор шаблона"
    : draft !== undefined
      ? item?.letter
        ? "Черновик письма"
        : "Итоги встречи"
      : "Создать документ";
  const custom = item && !item.id.startsWith("builtin.");
  return (
    <>
      <Button onClick={() => start(basic)}>
        <Sparkles />
        Итоги
      </Button>
      <Button onClick={() => start(follow)}>
        <Mail />
        Письмо
      </Button>
      <Modal
        trigger={null}
        title={title}
        closeLabel="Закрыть"
        description={`Расшифровка v${version} · ${network ? "Сетевой профиль · " + network.model : item?.letter ? "Письмо сохраняется как черновик, без отправки." : "Обработка на этом устройстве."}`}
        open={open}
        onOpenChange={(v) => {
          if (!v) close();
        }}
      >
        <div className="summary">
          {confirm === "lan" && network ? (
            <div className="summary-confirm">
              <strong>
                Передать расшифровку v{version} на {network.url}?
              </strong>
              <span>
                Сервер получит весь текст, включая имена участников, и
                инструкции шаблона «{item?.name}». Аудио останется на Маке.
              </span>
              {network.url.startsWith("http://") && (
                <Feedback message="HTTP не шифрует текст встречи и ключ API. Продолжайте только в доверенной сети." />
              )}
              <div className="summary-actions">
                <Button onClick={() => ask(undefined)}>Отмена</Button>
                <Button variant="primary" onClick={generate}>
                  Передать один раз
                </Button>
              </div>
            </div>
          ) : confirm ? (
            <div className="summary-confirm">
              <strong>
                {confirm === "delete"
                  ? "Удалить шаблон? Сохранённые документы останутся."
                  : "Отбросить несохранённые изменения?"}
              </strong>
              <div className="summary-actions">
                <Button onClick={() => ask(undefined)}>Отмена</Button>
                <Button
                  variant="danger"
                  onClick={() => {
                    if (confirm === "delete" && item) update(item, true);
                    else if (confirm === "reset") {
                      setDraft(undefined);
                      ask(undefined);
                    } else show(false);
                  }}
                >
                  {confirm === "delete" ? "Удалить" : "Отбросить"}
                </Button>
              </div>
            </div>
          ) : (
            <fieldset disabled={!!busy} hidden={busy === generating}>
              {editing ? (
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    update(editing);
                  }}
                >
                  <label>
                    Название
                    <input
                      autoFocus
                      maxLength={80}
                      required
                      placeholder="Например, разбор инцидента"
                      value={editing.name}
                      onChange={(e) =>
                        edit({ ...editing, name: e.target.value })
                      }
                    />
                  </label>
                  <label>
                    Формат
                    <select
                      value={editing.letter ? "letter" : "brief"}
                      onChange={(e) =>
                        edit({
                          ...editing,
                          letter: e.target.value === "letter",
                        })
                      }
                    >
                      <option value="brief">Итоги встречи</option>
                      <option value="letter">Письмо участникам</option>
                    </select>
                  </label>
                  <label>
                    Инструкции для модели
                    <textarea
                      required
                      maxLength={4000}
                      rows={7}
                      placeholder="Опишите разделы, тон и объём. Например, выдели причины, последствия и план действий."
                      value={editing.instructions}
                      onChange={(e) =>
                        edit({ ...editing, instructions: e.target.value })
                      }
                    />
                  </label>
                  <div className="summary-actions">
                    <Button
                      onClick={() => {
                        edit(undefined);
                        fail("");
                      }}
                    >
                      Отмена
                    </Button>
                    <Button
                      type="submit"
                      variant="primary"
                      disabled={
                        !editing.name.trim() || !editing.instructions.trim()
                      }
                    >
                      Сохранить шаблон
                    </Button>
                  </div>
                </form>
              ) : draft !== undefined ? (
                <>
                  <label>
                    {item?.name}
                    <textarea
                      aria-label="Текст документа"
                      className="summary-text"
                      value={draft}
                      onChange={(e) => setDraft(e.target.value)}
                    />
                  </label>
                  <small>
                    Проверьте факты, имена и сроки перед сохранением.
                  </small>
                  <div className="summary-actions">
                    <Button onClick={() => ask("reset")}>К шаблонам</Button>
                    <Button
                      variant="primary"
                      disabled={!draft.trim()}
                      onClick={() =>
                        run("Сохранение…", async () => {
                          const key = await invoke<string | null>(
                            "summary_save",
                            {
                              source,
                              body: draft,
                            },
                          );
                          show(false);
                          saved(key);
                        })
                      }
                    >
                      Сохранить во встрече
                    </Button>
                  </div>
                </>
              ) : (
                item && (
                  <>
                    <div className="summary-actions">
                      <strong>Шаблон</strong>
                      <Button
                        variant="quiet"
                        onClick={() =>
                          edit({
                            id: "",
                            name: "",
                            letter: item.letter,
                            instructions: "",
                          })
                        }
                      >
                        <Plus />
                        Новый шаблон
                      </Button>
                    </div>
                    <div className="summary-list">
                      {templates.map((t) => (
                        <button
                          type="button"
                          key={t.id}
                          aria-pressed={t.id === selected}
                          onClick={() => {
                            choose(t.id);
                            fail("");
                          }}
                        >
                          {t.letter ? <Mail /> : <Sparkles />}
                          {t.name}
                        </button>
                      ))}
                    </div>
                    <div className="summary-preview">
                      {item.instructions}
                      <div className="summary-actions">
                        <Button
                          variant="quiet"
                          onClick={() =>
                            edit({
                              ...item,
                              id: "",
                              name: item.name + " · копия",
                            })
                          }
                        >
                          <Copy />
                          Создать копию
                        </Button>
                        {custom && (
                          <>
                            <Button
                              variant="quiet"
                              onClick={() => edit({ ...item })}
                            >
                              <Pencil />
                              Изменить
                            </Button>
                            <Button
                              variant="quiet"
                              aria-label="Удалить шаблон"
                              onClick={() => ask("delete")}
                            >
                              <Trash2 />
                            </Button>
                          </>
                        )}
                      </div>
                    </div>
                    {profiles.length || lan ? (
                      <>
                        <label>
                          Модель постобработки
                          <select
                            value={profile}
                            onChange={(e) => setProfile(e.target.value)}
                          >
                            <option value="">Выберите модель</option>
                            {profiles.map((p) => (
                              <option key={p.id} value={p.id}>
                                {p.name} · {p.model}
                              </option>
                            ))}
                            {lan && (
                              <option value="@lan">
                                Сеть · {lan.model} · {lan.url}
                              </option>
                            )}
                          </select>
                        </label>
                        <div className="summary-actions">
                          <small>
                            {network
                              ? network.url
                              : "Модель получит текст без аудио."}
                          </small>
                          <Button
                            variant="primary"
                            disabled={!profile}
                            onClick={() => (network ? ask("lan") : generate())}
                          >
                            {item.letter
                              ? "Написать письмо"
                              : "Составить итоги"}
                          </Button>
                        </div>
                      </>
                    ) : (
                      !busy && (
                        <div className="summary-actions">
                          <small>
                            Добавьте локальную модель для постобработки.
                          </small>
                          <Button
                            onClick={() => {
                              show(false);
                              models();
                            }}
                          >
                            Открыть модели
                          </Button>
                        </div>
                      )
                    )}
                  </>
                )
              )}
            </fieldset>
          )}
          {busy === generating ? (
            <div role="status" className="summary-pending">
              <Sparkles />
              <strong>{busy}</strong>
              <small>
                Можно закрыть окно. Модель продолжит работу, результат не
                сохранится.
              </small>
              <Button onClick={close}>Прекратить ожидание</Button>
            </div>
          ) : (
            busy && <Feedback message={busy} />
          )}
          {error && <Feedback error message={error} />}
        </div>
      </Modal>
    </>
  );
}
