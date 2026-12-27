import { useState } from "react";
import {
  CalendarDays,
  Database,
  Users,
  Lightbulb,
  PanelsTopLeft,
  AudioLines,
  Library,
  NotebookPen,
  FileText,
  FlaskConical,
  Boxes,
  ArrowRight,
  Plus,
  ShieldCheck,
  Check,
  Pause,
  Play,
  Mic,
  Monitor,
  Mail,
  SquarePen,
} from "lucide-react";
import {
  Badge,
  Button,
  Comparison,
  Feedback,
  MeetingRow,
  Modal,
  Panel,
  SearchField,
  Segment,
  TabSet,
  Task,
  Track,
} from "./index";
import "./hybrid.css";

const pages = [
  "Встречи",
  "Запись",
  "Итоги и заметки",
  "Расшифровка",
  "Лаборатория",
  "Модели",
];
const icons = [Library, AudioLines, NotebookPen, FileText, FlaskConical, Boxes];
const meetings = [
  [
    "Запуск голосового поиска",
    "10:30",
    "42:18",
    "Обсудили запуск голосового поиска и проверку качества на смешанной речи.",
    "Собрать 50 запросов на русском и английском",
    "Сравнить две модели на одном наборе записей",
  ],
  [
    "Дизайн-ревью приложения",
    "09:00",
    "28:05",
    "Выбрали светлую и тёмную темы для приложения.",
    "Проверить цвета в редакторе",
    "Собрать примеры компонентов",
  ],
  [
    "Планирование спринта",
    "11:30",
    "51:24",
    "Согласовали приоритеты следующего спринта.",
    "Оценить сроки разработки",
    "Обновить план",
  ],
  [
    "Индексация документов",
    "13:30",
    "23:48",
    "Определили частоту обновления индекса.",
    "Измерить скорость поиска",
    "Обновить индекс",
  ],
  [
    "Встреча один на один",
    "15:00",
    "30:12",
    "Наметили цели на квартал.",
    "Подготовить примеры",
    "Согласовать план развития",
  ],
  [
    "Проверка гипотез",
    "10:00",
    "35:20",
    "Обсудили вопросы для интервью.",
    "Собрать обратную связь",
    "Назначить интервью",
  ],
];
const speakers = ["Анна", "Михаил", "Я"],
  tones = ["blue", "purple", "green"] as const;
const times = ["12:04", "12:16", "12:28", "12:41", "12:48", "13:02"];
const phrases = [
  "Что осталось до пилота?",
  "Нужно проверить, как модель понимает запросы на двух языках.",
  "Предлагаю собрать 50 запросов и сравнить Whisper с GigaAM на одном наборе.",
  "А как будем оценивать качество распознавания?",
  "Посчитаем ошибки в словах и отдельно проверим названия продуктов.",
  "Хорошо, я подготовлю примеры к четвергу.",
];
const variants = [
  phrases[2].replace("Whisper с GigaAM", "виспер с гига эм"),
  phrases[2],
  phrases[2]
    .replace("50", "пятьдесят")
    .replace("Whisper с GigaAM", "виспер с гигаам"),
];
const agenda = ["Цель пилота", "Качество распознавания", "Сроки запуска"];
const wave = (channel: number) =>
  Array.from({ length: 240 }, (_, i) =>
    (Math.floor(i / 40) % 3 === 2 ? 0 : 1) === channel
      ? 0.08 + 0.87 * Math.abs(Math.sin(i * 1.72) * Math.cos(i * 0.13))
      : 0.025,
  );
const peaks = [wave(0), wave(1)];
export function Cover({ children }: { children?: React.ReactNode }) {
  return (
    <div className="cover">
      <svg aria-hidden viewBox="0 0 640 160" preserveAspectRatio="none">
        {Array.from({ length: 34 }, (_, i) => (
          <path
            key={i}
            fill="none"
            stroke="currentColor"
            strokeOpacity={0.36 + i / 60}
            d={[
              "M-5",
              118 + i,
              "C 120 135 180",
              25 + i * 2,
              "300",
              105 + i,
              "S 418",
              -60 + i * 3,
              "522",
              70 + i * 2,
              "Q 566",
              130 + i,
              "650",
              60 + i,
            ].join(" ")}
          />
        ))}
      </svg>
      {children}
    </div>
  );
}
function Models() {
  const [list, setList] = useState(["Qwen 2.5 · 14B", "Gemma 3 · 12B"]);
  const [selected, select] = useState(0);
  const [open, setOpen] = useState(false);
  const [roles, setRoles] = useState([0, 1]);
  const [stt, setStt] = useState(["Whisper base", "Whisper large-v3-turbo"]);
  return (
    <TabSet
      label="Назначения"
      items={[
        {
          id: "post",
          title: "Постобработка",
          content: (
            <div className="split">
              <div>
                <h3>Локальные профили</h3>
                {list.map((name, i) => (
                  <MeetingRow
                    icon={Boxes}
                    key={i}
                    name={name}
                    selected={i === selected}
                    meta={i === 1 ? "LM Studio" : "Ollama"}
                    onSelect={() => select(i)}
                  />
                ))}
                <Modal
                  open={open}
                  onOpenChange={setOpen}
                  title="Добавить модель"
                  description="Учебный профиль Ollama. Подключение не создаётся."
                  closeLabel="Закрыть"
                  trigger={
                    <Button variant="primary">
                      <Plus />
                      Добавить модель
                    </Button>
                  }
                >
                  <form
                    className="grid gap-3"
                    onSubmit={(e) => {
                      e.preventDefault();
                      const name = String(
                        new FormData(e.currentTarget).get("name"),
                      ).trim();
                      if (name) {
                        setList([...list, name]);
                        select(list.length);
                        setOpen(false);
                      }
                    }}
                  >
                    <input
                      name="name"
                      className="mr-field"
                      aria-label="Название модели"
                      required
                      maxLength={32}
                      pattern=".*\S.*"
                      placeholder="Например, Qwen 3"
                    />
                    <Button type="submit" variant="primary">
                      Добавить
                    </Button>
                  </form>
                </Modal>
              </div>
              <Panel soft>
                <h2>{list[selected]}</h2>
                <Badge tone="success">На этом Mac</Badge>
                <h3>Применять для</h3>
                {["Итоги встречи", "Черновик письма"].map((x, i) => (
                  <Task
                    key={x}
                    label={x}
                    checked={roles[i] === selected}
                    onChange={() =>
                      setRoles(
                        roles.map((v, j) =>
                          j === i ? (v === selected ? -1 : selected) : v,
                        ),
                      )
                    }
                  />
                ))}
                <p>Примеры настроек хранятся до выхода из раздела.</p>
              </Panel>
            </div>
          ),
        },
        {
          id: "speech",
          title: "Транскрибация",
          content: (
            <Panel>
              {["Живые субтитры", "Финальная расшифровка"].map((label, i) => (
                <label key={label} className="grid gap-2">
                  {label}
                  <select
                    value={stt[i]}
                    onChange={(e) =>
                      setStt(stt.map((v, j) => (j === i ? e.target.value : v)))
                    }
                  >
                    {[
                      "Whisper base",
                      "Whisper small",
                      "Whisper large-v3-turbo",
                    ].map((x) => (
                      <option key={x}>{x}</option>
                    ))}
                  </select>
                </label>
              ))}
            </Panel>
          ),
        },
      ]}
    />
  );
}

export function Hybrid({
  initial = 0,
  headerTools,
}: {
  initial?: number;
  headerTools?: React.ReactNode;
}) {
  const [page, go] = useState(initial),
    [meeting, choose] = useState(0),
    [query, search] = useState("");
  const [line, pick] = useState(2),
    [texts, setTexts] = useState(phrases),
    [people, assign] = useState([0, 1, 2, 0, 1, 2]);
  const [progress, seek] = useState(1 / 3),
    [votes, vote] = useState<Record<number, number>>({}),
    [confirmed, confirm] = useState<Record<number, number>>({}),
    [paused, pause] = useState(false),
    [topic, setTopic] = useState(1);
  const [notes, write] = useState([
    "Пилот запускаем на внутренней группе.",
    "Проверить IT-термины отдельно. Добавить примеры с аббревиатурами.",
    "",
  ]);
  const [done, check] = useState<Record<string, boolean>>({}),
    [memo, save] = useState<Record<number, string>>({});
  const choice = votes[line] ?? 1;
  const options =
    line === 2
      ? variants
      : [
          phrases[line].replace(/[,.?]/g, ""),
          phrases[line],
          phrases[line].replace(/^[^ ]+ /, ""),
        ];
  const m = meetings[meeting];
  const tasks = (
    <div>
      <h3>Следующие шаги</h3>
      {m.slice(4).map((x) => (
        <Task
          label={x}
          key={x}
          checked={!!done[x]}
          onChange={() => check({ ...done, [x]: !done[x] })}
        />
      ))}
    </div>
  );
  const rows = meetings.map(([name, time, length], i) =>
    name.toLowerCase().includes(query.toLowerCase()) ? (
      <MeetingRow
        icon={
          [AudioLines, PanelsTopLeft, CalendarDays, Database, Users, Lightbulb][
            i
          ]
        }
        tone={tones[i % 3]}
        name={name}
        meta={time + "　·　" + length}
        key={i}
        selected={meeting === i}
        onSelect={() => choose(i)}
      />
    ) : null,
  );
  const selectLine = (i: number) => {
    pick(i);
    seek(i / 6);
  };
  const segments = texts.map((text, i) => (
    <Segment
      key={i}
      name={speakers[people[i]]}
      time={times[i]}
      tone={tones[people[i]]}
      selected={page === 1 ? i === 5 : line === i}
      onSelect={() => {
        selectLine(i);
        go(3);
      }}
    >
      {text}
    </Segment>
  ));
  const studio = (
    <Panel>
      <div>
        {(["mic", "system"] as const).map((ch, i) => (
          <Track
            key={ch}
            channel={ch}
            label={i ? "Система" : "Микрофон"}
            peaks={peaks[i]}
            progress={progress}
            onSeek={(v) => {
              seek(v);
              pick(Math.min(5, Math.floor(v * 6)));
            }}
          />
        ))}
      </div>
      <div className="flex items-center justify-between">
        <time>{times[line]}　/　42:18</time>
        <small>Демо · выбор фрагмента без звука</small>
      </div>
    </Panel>
  );
  const nav = pages.map((x, i) => {
    const Icon = icons[i];
    return (
      <button
        key={x}
        aria-current={page === i ? "page" : undefined}
        onClick={() => {
          if ([1, 3, 4].includes(i)) choose(0);
          go(i);
        }}
      >
        <Icon />
        {x}
      </button>
    );
  });
  return (
    <div className="hybrid" lang="ru">
      <header>
        <AudioLines />
        <strong>MeetingRaft</strong>
        <span className="grow" />
        <ShieldCheck />
        <small>Локальный пример</small>
        {headerTools ?? <Badge>UI Kit</Badge>}
      </header>
      <div className="layout">
        <nav>
          {nav.slice(0, 2)}
          <small>Текущая встреча</small>
          {nav.slice(2, 5)}
          <span className="grow" />
          {nav[5]}
        </nav>
        <main>
          <div className="heading">
            <h1>{page === 1 ? meetings[0][0] : pages[page]}</h1>
            {page === 1 && (
              <div className="flex gap-2 items-center">
                <Badge tone="danger">{paused ? "Пауза" : "● 00:13:06"}</Badge>
                <Button onClick={() => pause(!paused)}>
                  {paused ? <Play /> : <Pause />}
                  {paused ? "Продолжить" : "Пауза"}
                </Button>
                <Button variant="danger" onClick={() => go(2)}>
                  Завершить
                </Button>
              </div>
            )}
            {page === 2 && (
              <Modal
                title="Черновик письма"
                description="Проверьте текст перед отправкой"
                closeLabel="Закрыть"
                trigger={
                  <Button>
                    <Mail />
                    Создать письмо
                  </Button>
                }
              >
                <textarea
                  rows={7}
                  aria-label="Черновик"
                  defaultValue={m.slice(3).join("\n\n")}
                />
              </Modal>
            )}
            {page === 3 && (
              <Button variant="primary" onClick={() => go(4)}>
                <FlaskConical />
                Сравнить модели
              </Button>
            )}
            {page === 4 && <Badge>Пример сравнения · {times[line]}</Badge>}
          </div>
          {page === 0 && (
            <div className="split">
              <div>
                <SearchField
                  label="Поиск по встречам"
                  value={query}
                  onChange={(e) => search(e.target.value)}
                />
                {rows.slice(0, 2).some(Boolean) && <h4>Сегодня</h4>}
                {rows.slice(0, 2)}
                {rows.slice(2).some(Boolean) && <h4>Вчера</h4>}
                {rows.slice(2)}
                {!rows.some(Boolean) && <Feedback message="Нет совпадений" />}
              </div>
              <Panel>
                <Cover>
                  <b>
                    {meeting < 2 ? "Сегодня" : "Вчера"}　·　{m[1]}
                  </b>
                </Cover>
                <h2>{m[0]}</h2>
                <small>Команда продукта　·　3 участника　·　{m[2]}</small>
                <h3>Коротко</h3>
                <p>{m[3]}</p>
                {tasks}
                <Button variant="primary" onClick={() => go(2)}>
                  <NotebookPen />
                  Открыть итоги
                </Button>
              </Panel>
            </div>
          )}
          {page === 1 && (
            <div className="split">
              <div>
                <Panel>
                  <h3>Повестка</h3>
                  {agenda.map((x, i) => (
                    <Button
                      key={x}
                      variant="quiet"
                      aria-pressed={i === topic}
                      onClick={() => setTopic(i)}
                    >
                      {i + 1}　{x}
                    </Button>
                  ))}
                  <h3>Мои заметки</h3>
                  <textarea
                    aria-label="Заметка"
                    value={notes[topic]}
                    rows={5}
                    onChange={(e) =>
                      write(
                        notes.map((x, i) => (i === topic ? e.target.value : x)),
                      )
                    }
                  />
                </Panel>
                <Panel>
                  <span>
                    <Mic /> Микрофон　 <Monitor /> Система
                  </span>
                  <small>Демо без доступа к устройствам</small>
                </Panel>
              </div>
              <Panel>
                <h3>Живые субтитры</h3>
                <div>{segments.slice(1)}</div>
              </Panel>
            </div>
          )}
          {page === 2 && (
            <div className="split right">
              <article>
                <small>
                  Команда продукта　·　{m[1]}　·　{m[2]}
                </small>
                <h2>{m[0]}</h2>
                <p>{m[3]}</p>
                {!meeting && (
                  <button
                    className="quote"
                    onClick={() => {
                      selectLine(2);
                      go(3);
                    }}
                  >
                    «{texts[2]}»
                  </button>
                )}
                <h3>Решения</h3>
                <p>{meeting ? m[4] : notes[0]}</p>
                {tasks}
              </article>
              <Panel soft>
                <Cover />
                <h3>Мои заметки</h3>
                <textarea
                  rows={5}
                  aria-label="Мои заметки"
                  value={memo[meeting] ?? ""}
                  placeholder="Добавьте заметку…"
                  onChange={(e) => save({ ...memo, [meeting]: e.target.value })}
                />
                {!meeting &&
                  notes.map(
                    (x, i) =>
                      x && (
                        <div key={i}>
                          <strong>{agenda[i]}</strong>
                          <p>{x}</p>
                        </div>
                      ),
                  )}
              </Panel>
            </div>
          )}
          {page === 3 && (
            <>
              {studio}
              <div className="split right">
                <Panel>
                  <h3>Реплики</h3>
                  <div>{segments}</div>
                </Panel>
                <Panel soft>
                  <h3>
                    <SquarePen /> Правка реплики　<time>{times[line]}</time>
                  </h3>
                  <label>
                    Кто говорит?
                    <select
                      value={people[line]}
                      onChange={(e) =>
                        assign(
                          people.map((v, i) =>
                            line === i ? +e.target.value : v,
                          ),
                        )
                      }
                    >
                      {speakers.map((x, i) => (
                        <option value={i} key={x}>
                          {x}
                        </option>
                      ))}
                    </select>
                  </label>
                  <textarea
                    aria-label="Текст реплики"
                    rows={6}
                    value={texts[line]}
                    onChange={(e) =>
                      setTexts(
                        texts.map((v, i) => (line === i ? e.target.value : v)),
                      )
                    }
                  />
                  <small>Изменения видны только в этом примере</small>
                </Panel>
              </div>
            </>
          )}
          {page === 4 && (
            <>
              {studio}
              <div className="heading">
                <h2>Какой вариант точнее?</h2>
                <span className="inline-flex items-center gap-2">
                  <Button disabled={!line} onClick={() => selectLine(line - 1)}>
                    Назад
                  </Button>
                  <Badge>{line + 1} из 6</Badge>
                  <Button
                    disabled={line === 5}
                    onClick={() => selectLine(line + 1)}
                  >
                    Далее
                  </Button>
                </span>
              </div>
              <div className="choices">
                {options.map((x, i) => (
                  <Comparison
                    key={i}
                    model={["Whisper base", "Whisper turbo", "GigaAM v3"][i]}
                    selected={choice === i}
                    duration={["00:04", "00:11", "00:03"][i]}
                    onSelect={() => vote({ ...votes, [line]: i })}
                  >
                    {x.split(" ").map((word, j) => (
                      <span key={j}>
                        {phrases[line].split(" ").includes(word) ? (
                          word
                        ) : (
                          <mark>{word}</mark>
                        )}{" "}
                      </span>
                    ))}
                  </Comparison>
                ))}
              </div>
              <Panel>
                <div className="flex flex-wrap gap-3 items-center">
                  <strong>
                    Проверено {Object.keys(confirmed).length} из 6
                  </strong>
                  {["Base", "Turbo", "GigaAM"].map((name, i) => (
                    <small key={i} data-tone={tones[i]}>
                      {name} ·{" "}
                      {Object.values(confirmed).filter((v) => v === i).length}
                    </small>
                  ))}
                  <span className="grow" />
                  <Button
                    disabled={confirmed[line] === choice}
                    onClick={() => confirm({ ...confirmed, [line]: choice })}
                  >
                    <Check />
                    {confirmed[line] === choice
                      ? "Подтверждено"
                      : "Подтвердить"}
                  </Button>
                  <Button
                    variant="primary"
                    onClick={() => {
                      setTexts(
                        texts.map((x, i) => (i === line ? options[choice] : x)),
                      );
                      go(3);
                    }}
                  >
                    В расшифровку
                    <ArrowRight />
                  </Button>
                </div>
              </Panel>
              <small>
                Подтверждение учитывается в статистике примера. В редактор
                переносится только выбранная реплика.
              </small>
            </>
          )}
          {page === 5 && <Models />}
        </main>
      </div>
    </div>
  );
}
