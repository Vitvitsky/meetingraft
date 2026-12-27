import { useState } from "react";
import { Mic, Square } from "lucide-react";
import preview from "../.storybook/preview";
import {
  Badge,
  Button,
  Feedback,
  Modal,
  Panel,
  SearchField,
  Task,
  TabSet,
  Comparison,
  Segment,
  Track,
  MeetingRow,
} from "./index";
const meta = preview.meta({ title: "Компоненты" });
export const Buttons = meta.story({
  name: "Кнопки",
  render: () => (
    <div className="catalog">
      <h2>Действия</h2>
      {[false, true].map((disabled) => (
        <div className="flex gap-3 flex-wrap" key={String(disabled)}>
          <Button variant="primary" disabled={disabled}>
            <Mic />
            Новая встреча
          </Button>
          <Button disabled={disabled}>Пауза</Button>
          <Button variant="quiet" disabled={disabled}>
            Изменить
          </Button>
          <Button variant="danger" disabled={disabled}>
            <Square />
            Завершить
          </Button>
        </div>
      ))}
    </div>
  ),
});
export const Forms = meta.story({
  name: "Поля и вкладки",
  render: () => (
    <div className="catalog">
      <h2>Параметры</h2>
      <Panel>
        <TabSet
          label="Каталог"
          items={[
            {
              id: "one",
              title: "Встречи",
              content: <SearchField label="Название встречи" />,
            },
            {
              id: "two",
              title: "Задачи",
              content: <Task label="Проверить названия продуктов" />,
            },
          ]}
        />
      </Panel>
      <Modal
        title="Новая заметка"
        description="Текст доступен до закрытия окна"
        closeLabel="Закрыть"
        trigger={<Button>Открыть диалог</Button>}
      >
        <textarea rows={4} aria-label="Текст заметки" />
      </Modal>
    </div>
  ),
});
export const States = meta.story({
  name: "Статусы и ошибки",
  render: () => (
    <div className="catalog">
      <h2>Состояния записи</h2>
      <div className="flex gap-2">
        <Badge>Подготовка</Badge>
        <Badge tone="success">Готово</Badge>
        <Badge tone="danger">Запись</Badge>
      </div>
      <Feedback message="Загрузка локальной модели…" />
      <Feedback
        error
        message="Нет доступа к микрофону. Проверьте разрешения macOS."
      />
      <Feedback message="Нет встреч по этому запросу" />
    </div>
  ),
});
function StudioExample() {
  const [active, set] = useState(0),
    [pos, seek] = useState(0.35);
  return (
    <div className="catalog">
      <h2>Работа со звуком</h2>
      <MeetingRow
        name="Планирование спринта"
        meta="Вчера · 42:18"
        selected={active === 0}
        onSelect={() => set(0)}
      />
      <Track
        label="Микрофон"
        channel="mic"
        peaks={Array.from({ length: 220 }, (_, i) =>
          Math.abs(Math.cos(i * 0.28) * Math.sin(i * 9)),
        )}
        progress={pos}
        onSeek={seek}
      />
      <Segment
        name="Анна"
        tone="blue"
        time="02:04"
        selected={active === 1}
        onSelect={() => set(1)}
      >
        Как будем оценивать качество?
      </Segment>
      <Comparison
        model="Whisper base"
        duration="00:04"
        selected={active === 2}
        onSelect={() => set(2)}
      >
        Как будем оценивать качество?
      </Comparison>
    </div>
  );
}
export const Studio = meta.story({
  name: "Встреча и аудио",
  render: () => <StudioExample />,
});
