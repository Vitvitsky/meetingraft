import preview from "../.storybook/preview";
import { Hybrid } from "./Hybrid";
const meta = preview.meta({ title: "Hybrid", component: Hybrid });
export const Library = meta.story({ name: "Встречи", args: { initial: 0 } });
export const Live = meta.story({ name: "Запись", args: { initial: 1 } });
export const Summary = meta.story({
  name: "Итоги и заметки",
  args: { initial: 2 },
});
export const Transcript = meta.story({
  name: "Расшифровка",
  args: { initial: 3 },
});
export const Lab = meta.story({ name: "Лаборатория", args: { initial: 4 } });
export const Models = meta.story({ name: "Модели", args: { initial: 5 } });
