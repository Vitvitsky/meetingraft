import { test, expect } from "@playwright/test";

test("Тема сохраняется, выбор и текст остаются при переключении", async ({
  page,
}) => {
  const external: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).hostname !== "127.0.0.1")
      external.push(request.url());
  });
  await page.goto("/");
  await page.getByText("Демо UI Kit").click();
  const dark = page.getByRole("button", { name: "Тёмная" });
  const light = page.getByRole("button", { name: "Светлая" });
  await light.click();
  await page.locator("nav").getByText("Расшифровка").click();
  const text = page.getByLabel("Текст реплики");
  await text.fill("MVP");
  await text.press("d");
  await expect(light).toHaveAttribute("aria-pressed", "true");
  await dark.click();
  await expect(text).toHaveValue("MVPd");
  await page.reload();
  await expect(dark).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("d");
  await expect(light).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Системная" }).click();
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(page.locator(".mr")).toHaveCSS(
    "background-color",
    "rgb(17, 21, 27)",
  );
  expect(external).toEqual([]);
});

test("Доступность навигации в минимальном окне", async ({ page }) => {
  await page.setViewportSize({ width: 740, height: 510 });
  await page.goto("/");
  await page.getByText("Демо UI Kit").click();
  const entries = page.locator("nav button");
  await expect(entries).toHaveCount(6);
  for (const entry of await entries.all()) {
    await entry.click();
    await expect(entry).toHaveAttribute("aria-current", "page");
    await expect(
      page.getByRole("group", { name: "Тема окна" }),
    ).toBeInViewport();
    expect(
      await page
        .locator("main")
        .evaluate((el) => el.scrollWidth - el.clientWidth),
    ).toBe(0);
  }
});

test("Библиотека отделена от демо и доступна только для чтения", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    let reloads = 0;
    const rows = Array.from({ length: 34 }, (_, i) => ({
      id: String(i),
      title:
        [
          "Обсуждение голосового поиска",
          "Планирование",
          "Дизайн-ревью",
          "Ретроспектива",
          "Еженедельная встреча",
        ][i % 5] +
        " · " +
        (i + 1),
      startedAt: 1785352800000 - i * 3600000,
      duration: i === 1 ? null : 2538000,
      hasFinal: i % 3 !== 1,
      artifactCount: i === 0 ? 1 : 0,
      audioDeleted: i === 1,
    }));
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (command: string, args?: { id: string }) => {
            if (command === "library_list") {
              if (++reloads > 1) throw "Библиотека меняется";
              return rows;
            }
            if (command !== "library_detail") throw "Неожиданная команда";
            return args?.id === "1"
              ? { documents: [], channels: [] }
              : {
                  channels: ["mic", "system"],
                  documents: [
                    { title: "Расшифровка · v2", body: "", stale: false },
                    {
                      title: "Расшифровка · v1",
                      body: "Предлагаю собрать 50 запросов на русском и английском.\n\nСравним распознавание терминов и названий продуктов.",
                      stale: false,
                    },
                    {
                      title: "Итоги · v1",
                      body: "<img src=x> Итоги",
                      stale: true,
                    },
                  ],
                };
          },
        },
      },
    });
  });
  await page.goto("/");
  await expect(page.locator(".mr-meeting")).toHaveCount(34);
  await expect(page.locator("article")).toContainText("50 запросов");
  await expect(page.locator("textarea,[contenteditable=true]")).toHaveCount(0);
  await page.screenshot({ path: info.outputPath("library-light.png") });
  await page.getByRole("button", { name: "Тёмная" }).click();
  await page.getByRole("combobox").selectOption("2");
  await expect(page.locator("article")).toHaveText("<img src=x> Итоги");
  await expect(page.locator("article img")).toHaveCount(0);
  await expect(page.getByText(/предыдущему тексту/)).toBeVisible();
  await page.getByRole("searchbox").fill("планирование");
  await expect(page.getByText("Запись удалена")).toBeVisible();
  await expect(page.getByText("Нет сохранённого текста")).toBeVisible();
  await page.getByRole("searchbox").clear();
  await page.getByRole("button", { name: /С материалами/ }).click();
  await expect(page.locator(".mr-meeting")).toHaveCount(1);
  await page.getByRole("button", { name: "Обновить" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "Показан предыдущий список",
  );
  await expect(page.locator("article")).toContainText("50 запросов");
  await page.setViewportSize({ width: 740, height: 510 });
  await expect(page.getByRole("combobox")).toBeVisible();
  expect(
    await page
      .locator("main")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);
});

test("Ошибка чтения не подменяется вымышленными встречами", async ({
  page,
}) => {
  await page.goto("/");
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(page.locator(".mr-meeting")).toHaveCount(0);
});
