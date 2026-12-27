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

test("Независимые назначения и несколько локальных моделей", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (command: string, args?: { settings: unknown }) => {
            if (command === "library_list") return [];
            if (command === "local_models") {
              sessionStorage.setItem("query", "1");
              return ["alpha", "beta"];
            }
            if (command === "model_settings_save")
              sessionStorage.setItem("config", JSON.stringify(args?.settings));
            const saved = sessionStorage.getItem("config");
            return {
              settings: saved
                ? JSON.parse(saved)
                : { live: "auto", batch: "auto", post: null, profiles: [] },
              persisted: !!saved,
              inventory: {
                automatic: "ggml-large-v3-turbo.bin",
                whisper: ["base", "large-v3-turbo"],
                gigaam: true,
              },
            };
          },
        },
      },
    });
  });
  await page.goto("/");
  const models = page.getByRole("button", { name: "Модели", exact: true });
  await models.click();
  const live = page.getByLabel("Живые субтитры");
  const batch = page.getByLabel("Финальная расшифровка");
  const post = page.getByLabel("Постобработка");
  await live.selectOption("base");
  await batch.selectOption("large-v3-turbo");
  for (const name of ["alpha", "beta"]) {
    await page.getByText("Добавить модель", { exact: true }).click();
    await page.getByLabel("Название профиля").fill(name);
    if (name === "alpha") {
      expect(
        await page.evaluate(() => sessionStorage.getItem("query")),
      ).toBeNull();
      await page.getByText("Получить список моделей").click();
      await page.getByLabel("На сервере").selectOption(name);
    } else await page.getByLabel("ID модели").fill(name);
    await page.getByText("Добавить профиль").click();
  }
  await post.selectOption({ label: "beta" });
  await expect(page.getByLabel("Удалить beta")).toBeDisabled();
  await page.getByText("Сохранить", { exact: true }).click();
  await expect(page.getByText(/Сохранено\./)).toBeVisible();
  await page.reload();
  await models.click();
  await expect(live).toHaveValue("base");
  await expect(batch).toHaveValue("large-v3-turbo");
  await expect(post.locator("option:checked")).toHaveText("beta");
  await page.getByRole("button", { name: "Тёмная" }).click();
  await expect(page.locator(".model-box svg").first()).toHaveCSS(
    "width",
    "36px",
  );
  await page.evaluate(() =>
    Promise.all(document.getAnimations().map((a) => a.finished)),
  );
  await page.screenshot({ path: info.outputPath("models.png") });
  await page.setViewportSize({ width: 740, height: 540 });
  await page.getByLabel("Удалить alpha").click();
  await page.getByText("Отменить", { exact: true }).click();
  await expect(page.getByLabel("Удалить alpha")).toBeVisible();
  expect(
    await page
      .locator("main")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);
});

test("Запись двух входов, титры, восстановление окна и возврат в библиотеку", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (command: string) => {
            const status = sessionStorage.getItem("phase") || "idle";
            switch (command) {
              case "recording_status":
                return {
                  status,
                  id: "new",
                  seconds: 73,
                  mic: 0.36,
                  system: 0.78,
                  lines: [
                    { channel: "mic", text: "Обсудим план проекта." },
                    {
                      channel: "system",
                      text: "Давайте начнём с релиза.",
                      partial: true,
                    },
                  ],
                };
              case "recording_start":
                sessionStorage.setItem("phase", "recording");
                break;
              case "recording_stop":
                sessionStorage.setItem("phase", "finished");
                break;
              case "recording_dismiss":
                sessionStorage.setItem("phase", "idle");
                sessionStorage.setItem("saved", "yes");
                break;
              case "library_list":
                return sessionStorage.getItem("saved")
                  ? [
                      {
                        id: "new",
                        title: "Новая встреча",
                        startedAt: 1700000000000,
                        duration: 73000,
                        hasFinal: true,
                        artifactCount: 0,
                        audioDeleted: false,
                      },
                    ]
                  : [];
              case "library_detail":
                return {
                  channels: ["mic", "system"],
                  documents: [
                    { title: "Финал", body: "План релиза", stale: false },
                  ],
                };
              default:
                throw "Нет команды";
            }
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByText("Новая запись").click();
  await page.getByText("Начать запись").click();
  await expect(page.getByText("Идёт запись")).toBeVisible();
  await expect(page.getByRole("meter")).toHaveCount(2);
  await expect(page.getByText("Обсудим план проекта.")).toBeVisible();
  await expect(page.getByText("Давайте начнём с релиза.")).toBeVisible();
  await expect(page.getByText("Модели", { exact: true })).toBeDisabled();
  await page.getByRole("button", { name: "Светлая" }).click();
  await page.reload();
  await expect(page.locator(".rec time")).toHaveText("00:01:13");
  await page.screenshot({ path: info.outputPath("recording.png") });
  await page.setViewportSize({ width: 740, height: 540 });
  await page.getByRole("button", { name: "Тёмная" }).click();
  await expect(page.getByText("Остановить")).toBeInViewport();
  await page.getByText("Остановить").click();
  await page.getByText("Открыть встречу").click();
  await expect(page.getByText("План релиза")).toBeVisible();
});

test("Ошибка системного канала не показывает успешную запись", async ({
  page,
}) => {
  await page.addInitScript(() => {
    let started = false;
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (command: string) => {
            if (command === "library_list") return [];
            if (command === "recording_start") started = true;
            if (command === "recording_dismiss") started = false;
            return {
              status: started ? "error" : "idle",
              id: "",
              seconds: 0,
              lines: [],
              error: started ? "Системный звук недоступен" : "",
            };
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByText("Новая запись").click();
  await page.getByText("Начать запись").click();
  await expect(page.getByRole("alert")).toContainText(
    "Системный звук недоступен",
  );
  await expect(page.getByText("Встреча сохранена")).toHaveCount(0);
  await page.getByText("К библиотеке").click();
  await expect(page.getByText("Новая запись")).toBeEnabled();
});
