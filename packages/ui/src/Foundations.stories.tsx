import preview from "../.storybook/preview";
import { Badge, Panel, Avatar } from "./index";
const meta = preview.meta({ title: "Основы" });
export const Palette = meta.story({
  name: "Цвет и типографика",
  render: () => (
    <div className="catalog">
      <h1>MeetingRaft UI Kit</h1>
      <p>
        Hybrid　/　Native Minimal · Editorial Workspace · Professional Studio
      </p>
      <div
        className="grid gap-3"
        style={{ gridTemplateColumns: "repeat(auto-fit,minmax(150px,1fr))" }}
      >
        {Object.entries({
          bg: "Фон",
          soft: "Поверхность",
          card: "Карточка",
          fg: "Текст",
          mut: "Подпись",
          ac: "Акцент",
          tint: "Выбор",
          line: "Граница",
          green: "Успех",
          red: "Ошибка",
          purple: "Система",
        }).map(([k, label]) => (
          <div key={k}>
            <div
              style={{
                height: 76,
                borderRadius: 10,
                background: "var(--" + k + ")",
                border: "1px solid var(--line)",
              }}
            />
            <strong>{label}</strong>　<time>--{k}</time>
          </div>
        ))}
      </div>
      <Panel>
        <div className="grid gap-3">
          <h2>Inter　·　Встречи команды</h2>
          <p style={{ font: "25px var(--editor)" }}>
            Source Serif 4　·　Итоги встречи и следующие шаги
          </p>
          <time>JetBrains Mono　·　12:28　RU + EN</time>
          <div className="flex gap-2 items-center">
            <Avatar name="Анна" tone="blue" />
            <Avatar name="Михаил" tone="purple" />
            <Avatar name="Я" tone="green" />
            <Badge tone="success">Локально</Badge>
          </div>
        </div>
      </Panel>
    </div>
  ),
});
