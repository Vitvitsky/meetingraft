import { definePreview } from "@storybook/react-vite";
import "../src/styles.css";
import { Theme } from "../src";
const preview = definePreview({
  addons: [],
  globalTypes: {
    appearance: {
      toolbar: {
        icon: "circlehollow",
        dynamicTitle: true,
        items: [
          { value: "light", title: "Светлая" },
          { value: "dark", title: "Тёмная" },
          { value: "system", title: "Системная" },
        ],
      },
    },
  },
  initialGlobals: { appearance: "light" },
  parameters: {
    layout: "fullscreen",
    options: { storySort: { order: ["Hybrid", "Основы", "Компоненты"] } },
  },
  decorators: [
    (Story, ctx) => (
      <Theme mode={ctx.globals.appearance}>
        <Story />
      </Theme>
    ),
  ],
});
export default preview;
