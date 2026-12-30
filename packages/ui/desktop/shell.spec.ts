import { test, expect, type Page } from "@playwright/test";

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
              external: ["tinyasr", "gigaam-v4", "hybrid-v4-turbo"],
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
  await batch.selectOption("tinyasr");
  await batch.selectOption("gigaam-v4");
  await batch.selectOption("hybrid-v4-turbo");
  await expect(batch).toHaveValue("hybrid-v4-turbo");
  await expect(live.locator('option[value="hybrid-v4-turbo"]')).toHaveCount(0);
  await expect(live).toHaveValue("base");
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

test("Редактор · версия, фрагмент, текст, спикер и глоссарий", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    let ready = false;
    let running = false;
    let speaker = "Система";
    let text = "Обсудим релиз эл эл эм и сроки запуска.";
    const original = text;
    const data = () => ({
      reprocess: ready,
      body: original,
      version: ready ? 2 : 1,
      versions: ready ? [2, 1] : [1],
      revision: "v",
      prepare: !ready,
      speakers: [
        { id: "a", name: "Вы" },
        { id: "b", name: speaker },
      ],
      rows: ready
        ? [
            {
              index: 4,
              start: 1000,
              end: 4500,
              channel: "system",
              text,
              original: text === original ? null : original,
              audio: true,
              speaker: "b",
            },
            {
              index: 5,
              duplicate: true,
              start: 5600,
              end: 10400,
              channel: "mic",
              text: "Сначала сверим результаты тестирования.",
              original: null,
              audio: false,
              speaker: "a",
            },
            {
              index: 6,
              start: 11800,
              end: 16000,
              channel: "system",
              text: "Договорились. Подготовлю отчёт к четвергу.",
              original: null,
              audio: true,
              speaker: "b",
            },
          ]
        : [],
    });
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (
            command: string,
            args: {
              version: number;
              index: number;
              change: { kind: string; text: string; name: string };
            },
          ) => {
            switch (command) {
              case "library_list":
                return [
                  {
                    id: "test",
                    title: "Планирование релиза",
                    duration: 60000,
                    startedAt: 1700000000000,
                    hasFinal: true,
                    artifactCount: 0,
                    audioDeleted: false,
                  },
                ];
              case "library_detail":
                return {
                  channels: ["mic", "system"],
                  documents: [
                    {
                      title: "Расшифровка",
                      body: text,
                      version: ready ? 2 : 1,
                    },
                  ],
                };
              case "recording_status":
                return null;
              case "editor_load":
                if (args.version === 1)
                  return { ...data(), version: 1, rows: [] };
                return data();
              case "model_settings_load":
                return {
                  settings: { batch: "gigaam" },
                  inventory: { automatic: "ggml-base.bin", whisper: ["base"] },
                  external: ["tinyasr", "gigaam-v4"],
                };
              case "editor_prepare":
                sessionStorage.setItem(
                  "chosenEngine",
                  String((args as { model?: string }).model),
                );
                running = true;
                break;
              case "editor_progress":
                if (!running) return null;
                running = false;
                ready = true;
                return { state: "succeeded" };
              case "editor_audio": {
                if (args.version !== 2 || args.index !== 4)
                  throw "Неверная реплика";
                const buf = new ArrayBuffer(32004);
                new DataView(buf).setUint32(0, 16000, true);
                return buf;
              }
              case "editor_save":
                if (["split", "delete"].includes(args.change.kind)) {
                  sessionStorage.setItem(
                    args.change.kind,
                    JSON.stringify(args.change),
                  );
                  const next = data();
                  return {
                    ...next,
                    version: 3,
                    versions: [3, 2, 1],
                    rows: next.rows.filter((r) => r.index !== args.index),
                  };
                }
                if (args.version !== 2 || args.index !== 4)
                  throw "Неверная версия";
                if (args.change.kind === "text") text = args.change.text;
                if (args.change.kind === "rename") speaker = args.change.name;
                if (args.change.kind === "term")
                  sessionStorage.setItem("term", JSON.stringify(args.change));
                return data();
            }
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByText("Редактор расшифровки").click();
  await page.getByLabel("Модель для этой версии").selectOption("tinyasr");
  await page.getByText("Подготовить редактор").click();
  await expect(page.getByLabel("Версия расшифровки")).toHaveValue("2");
  await expect(page.getByLabel("Прослушать реплику")).toHaveCount(2);
  await page.getByLabel("Повторять реплику").click();
  await page.getByLabel("Прослушать реплику").first().click();
  await expect(page.getByLabel("Остановить звук")).toBeVisible();
  await page.getByLabel("Скорость воспроизведения").selectOption("1.5");
  await page.getByLabel("Остановить звук").click();
  await page.getByLabel("Изменить спикера · Система").first().click();
  await page.getByLabel("Кто говорил").selectOption(":rename");
  await page.getByLabel("Имя спикера").fill("Дизайнер");
  await page.getByText("Сохранить", { exact: true }).click();
  await expect(page.getByLabel("Изменить спикера · Дизайнер")).toHaveCount(2);
  await page.getByLabel("Исправить текст").first().click();
  await page
    .getByLabel("Текст реплики")
    .fill("Обсудим релиз LLM и сроки запуска.");
  await page.getByText("Сохранить", { exact: true }).click();
  await expect(page.getByText("Исправлено")).toBeVisible();
  await page
    .locator(".tr-row p")
    .first()
    .evaluate((el) => {
      const sel = window.getSelection()!;
      const pos = el.textContent!.indexOf("LLM");
      sel.setBaseAndExtent(el.firstChild!, pos, el.firstChild!, pos + 3);
    });
  await page.getByLabel("В глоссарий").first().click();
  await expect(page.getByLabel("Как писать")).toHaveValue("LLM");
  await page.getByLabel("Как распознано").fill("эл эл эм");
  await page.getByText("Добавить термин").click();
  await expect(page.getByText("Термин добавлен в глоссарий")).toBeVisible();
  expect(
    await page.evaluate(() => JSON.parse(sessionStorage.getItem("term")!)),
  ).toMatchObject({
    global: false,
    replacement: false,
    surface: "эл эл эм",
    canonical: "LLM",
  });
  await expect(
    page.getByRole("heading", { name: "Планирование релиза" }),
  ).toBeInViewport();
  await expect(page.locator(".tr-title small")).toHaveCSS(
    "white-space",
    "nowrap",
  );
  await page.screenshot({ path: info.outputPath("editor.png") });
  await page.getByText("Дубли · 1").click();
  await expect(page.locator(".tr-row")).toHaveCount(1);
  await expect(page.getByText("Возможный дубль")).toBeVisible();
  await page.getByLabel("Удалить реплику").click();
  await page.getByText("Удалить", { exact: true }).click();
  await expect(page.getByLabel("Версия расшифровки")).toHaveValue("3");
  await page.getByText("Сравнить версии").click();
  await expect(page.locator(".tr-compare [data-changed=true]")).toHaveCount(1);
  await page.getByLabel("С чем сравнить").selectOption("1");
  await expect(page.locator(".tr-compare")).toContainText("эл эл эм");
  await page.getByText("К репликам").click();
  await page.getByLabel("Версия расшифровки").selectOption("2");
  await page.getByText("Повторная обработка", { exact: true }).click();
  await page.getByLabel("Модель для этой версии").selectOption("gigaam-v4");
  await page.getByText("Создать версию").click();
  await expect
    .poll(() => page.evaluate(() => sessionStorage.getItem("chosenEngine")))
    .toBe("gigaam-v4");
  await expect(page.getByLabel("Разделить реплику").first()).toBeEnabled();
  await page.setViewportSize({ width: 740, height: 540 });
  await page.getByRole("button", { name: "Тёмная" }).click();
  await page.getByLabel("Исправить текст").first().click();
  await page.getByText("Вернуть исходный текст").click();
  await page.getByText("Сохранить", { exact: true }).click();
  await expect(page.getByText("Исправлено")).toHaveCount(0);
  await page.getByLabel("Разделить реплику").first().click();
  await page.getByLabel("Граница от начала").fill("1.2");
  await page.getByLabel("Второй спикер").selectOption("a");
  await page.getByText("Разделить", { exact: true }).click();
  await expect(page.getByLabel("Версия расшифровки")).toHaveValue("3");
  expect(
    await page.evaluate(() => JSON.parse(sessionStorage.getItem("split")!)),
  ).toMatchObject({ at: 2200, speaker: "a" });
  await page.getByLabel("Поиск по репликам").fill("тестирования");
  await expect(page.locator(".tr-row")).toHaveCount(1);
  expect(
    await page
      .locator("main")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);
  await page.getByLabel("К встрече").click();
  await expect(page.locator("article")).toContainText("эл эл эм");
});

async function mockLab(page: Page) {
  await page.addInitScript(() => {
    const models = ["base", "large-v3-turbo", "tinyasr-live"];
    const rows = [
      {
        channel: "mic",
        start: 1100,
        end: 5800,
        texts: [
          "Проверим новый релиз эл эл эм.",
          "Проверим новый релиз LLM.",
          "Проверим новый релиз ллм.",
        ],
        choice: null as number | null,
      },
      {
        channel: "system",
        start: 8000,
        end: 11700,
        texts: ["", "Да, проверим.", "Да, проверим."],
        choice: null as number | null,
      },
    ];
    let status = {
      running: false,
      meeting: "one",
      total: 6,
      done: 1,
      model: "base",
      run: "",
      error: "",
    };
    let polls = 0;
    let launch = 0;
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (
            command: string,
            args: {
              request: { models: string[]; preview: boolean };
              index: number;
              choice: number | null;
              cancel: boolean;
              change: {
                index: number;
                text: string | null;
                training: boolean;
                mark?: string;
              };
            },
          ) => {
            const result = JSON.parse(sessionStorage.getItem("lab") ?? "null");
            switch (command) {
              case "library_list":
                return [
                  {
                    id: "one",
                    title: "Синхронизация команды",
                    startedAt: 1700000000000,
                    hasAudio: true,
                    hasFinal: true,
                    duration: 11000,
                    artifactCount: 0,
                  },
                ];
              case "library_detail":
                return { channels: ["mic", "system"], documents: [] };
              case "recording_status":
                return null;
              case "lab_catalog":
                return {
                  models: [
                    ...models,
                    "gigaam",
                    "gigaam-v4",
                    "gigaam-v4-15s",
                    "gigaam-v4-30s",
                    "hybrid-v4-turbo",
                    "tinyasr",
                    "tinyasr-15s",
                    "tinyasr-30s",
                  ],
                  references: JSON.parse(
                    sessionStorage.getItem("examples") ?? "[]",
                  ),
                  history: result
                    ? [
                        {
                          ...result,
                          count: 2,
                          chosen: result.rows.filter(
                            (r: { choice: number | null }) => r.choice !== null,
                          ).length,
                        },
                      ]
                    : [],
                };
              case "lab_start":
                if (args.request.models.length !== 3 || args.request.preview)
                  throw "Неверные параметры";
                launch++;
                polls = 0;
                status = { ...status, running: true, error: "" };
                break;
              case "lab_status":
                if (args.cancel)
                  status = {
                    ...status,
                    error: "Сравнение отменено",
                    running: false,
                  };
                if (status.running && launch === 2 && polls++ > 0) {
                  status = { ...status, running: false, run: "test" };
                  sessionStorage.setItem(
                    "lab",
                    JSON.stringify({
                      id: "test",
                      meeting: "one",
                      language: "ru",
                      models,
                      created: 1700000000000,
                      elapsed: [4310, 11945, 2000],
                      timings: models.map((m) => ({
                        load_ms: 450,
                        clip_us: [120000, 350000],
                        first_ms: m.endsWith("-live")
                          ? [900, null]
                          : [null, null],
                      })),
                      preview: false,
                      rows,
                      block_reader: true,
                      conflicts: [{ LLM: [1, 0, 1] }, {}],
                      corrections: [
                        ["Проверим новый релиз LLM.", null, null],
                        [null, null, null],
                      ],
                      comparison: [
                        {
                          same: false,
                          spoken: [true, true, true],
                          highlights: [[3, 4, 5], [3], [3]],
                        },
                        {
                          same: false,
                          spoken: [false, true, true],
                          highlights: [[], [0, 1], [0, 1]],
                        },
                      ],
                      checked: [null, null],
                      totals: null,
                    }),
                  );
                }
                return status;
              case "lab_forget":
                sessionStorage.removeItem("examples");
                break;
              case "lab_reference": {
                const { index, text, training, mark } = args.change;
                const reference = {
                  channel: "mic",
                  start: 1100,
                  end: 5800,
                  text: text ?? "",
                  mark,
                  training,
                };
                const scores = [3, 0, 1].map((n) => ({
                  words: 4,
                  substitutions: n ? 1 : 0,
                  insertions: n === 3 ? 2 : 0,
                  deletions: 0,
                  rate: n / 4,
                }));
                result.checked[index] = mark
                  ? { reference, scores: [] }
                  : text
                    ? { reference, scores }
                    : null;
                result.totals = text ? scores : null;
                sessionStorage.setItem(
                  "examples",
                  JSON.stringify(text || mark ? [reference] : []),
                );
                sessionStorage.setItem("lab", JSON.stringify(result));
                return result;
              }
              case "lab_run":
                return result;
              case "lab_audio": {
                const buf = new ArrayBuffer(32004);
                new DataView(buf).setUint32(0, 16000, true);
                return buf;
              }
              case "lab_choose":
                result.rows[args.index].choice = args.choice;
                sessionStorage.setItem("lab", JSON.stringify(result));
                break;
              case "lab_delete":
                sessionStorage.removeItem("lab");
                break;
              default:
                throw "Нет команды";
            }
          },
        },
      },
    });
  });
}

test("Лаборатория · общий вариант, быстрый эталон и отметки", async ({
  page,
}, info) => {
  await mockLab(page);
  await page.goto("/");
  await page.evaluate(() => {
    sessionStorage.setItem(
      "lab",
      JSON.stringify({
        id: "test",
        meeting: "one",
        created: 1700000000000,
        preview: false,
        language: "ru",
        models: ["base", "large-v3-turbo", "tinyasr-live"],
        elapsed: [400, 300, 120],
        block_reader: true,
        rows: [
          {
            channel: "mic",
            start: 1100,
            end: 5800,
            texts: ["Давайте начнём.", "Давайте начнем.", "давайте начнём!"],
            choice: null,
          },
        ],
        comparison: [
          { same: true, spoken: [true, true, true], highlights: [[], [], []] },
        ],
        checked: [null],
        totals: null,
      }),
    );
  });
  const open = async () => {
    await page.getByText("Лаборатория", { exact: true }).click();
    await page.locator(".lab-history").click();
  };
  await open();
  await expect(page.getByLabel(/Только различия/)).toBeDisabled();
  await expect(page.locator(".lab mark")).toHaveCount(0);
  await expect(page.getByText("Варианты совпадают")).toBeVisible();
  await page.getByRole("button", { name: "Все варианты верны" }).click();
  await expect(page.getByText("Выбрано 1 из 1")).toBeVisible();
  await page.getByText("Подтвердить как эталон").click();
  await expect(page.getByText("WER · проверено 1 из 1")).toBeVisible();
  await page.reload();
  await open();
  await expect(
    page.getByRole("button", { name: /Все варианты верны/ }),
  ).toBeDisabled();
  await page.getByText("Изменить эталон").click();
  await expect(page.getByLabel("Текст эталона")).toHaveValue("Давайте начнём.");
  await expect(
    page.getByLabel("Включить в выборку для дообучения"),
  ).not.toBeChecked();
  await page.getByRole("button", { name: "Нет речи / шум" }).click();
  await page.getByRole("button", { name: "Заменить эталон" }).click();
  await expect(page.getByText("WER · проверено 0 из 1")).toBeVisible();
  for (const name of ["Эхо / дубль", "Неразборчивая речь"]) {
    const btn = page.getByRole("button", { name, exact: true });
    await btn.click();
    await expect(btn).toBeDisabled();
  }
  await page.reload();
  await open();
  await expect(
    page.getByRole("button", { name: "Неразборчивая речь", exact: true }),
  ).toBeDisabled();
  await page.getByText("Снять отметку").click();
  await expect(page.getByText("Подтвердить как эталон")).toBeVisible();
  await page.getByText("Варианты совпадают").scrollIntoViewIfNeeded();
  await page.screenshot({ path: info.outputPath("common.png") });
});

test("Лаборатория · сравнение, отмена, голосование и история", async ({
  page,
}, info) => {
  await mockLab(page);
  await page.goto("/");
  await page.getByText("Лаборатория", { exact: true }).click();
  await page.getByText("Сравнить гибрид и окна GigaAM").click();
  for (const name of [
    /Гибрид · GigaAM v4/,
    /GigaAM v4 · окна 15 с/,
    /GigaAM v4 · окна 30 с/,
  ])
    await expect(page.getByRole("button", { name })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  await page.getByText("Сравнить нарезку TinyASR").click();
  for (const name of [
    /TinyASR · окна 15 с/,
    /TinyASR · окна 30 с/,
    /TinyASR · по паузам/,
  ])
    await expect(page.getByRole("button", { name })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  await page.reload();
  await page.getByText("Лаборатория", { exact: true }).click();
  await page.getByLabel("Язык записи").selectOption("en");
  await expect(page.getByRole("button", { name: /GigaAM v3/ })).toBeDisabled();
  await page.getByRole("button", { name: /TinyASR · поток/ }).click();
  await page.getByLabel("Язык записи").selectOption("es");
  for (const name of [/TinyASR · поток/, /GigaAM v4 · по паузам/]) {
    const option = page.getByRole("button", { name });
    await expect(option).toBeDisabled();
    await expect(option).toHaveAttribute("aria-pressed", "false");
  }
  await page.getByLabel("Язык записи").selectOption("ru");
  await page.getByRole("button", { name: /TinyASR · поток/ }).click();
  await page.getByLabel("Объём сравнения").selectOption("full");
  await page.getByText("Сравнить модели").click();
  await page.getByText("Отменить", { exact: true }).click();
  await expect(page.getByText("Сравнение отменено")).toBeVisible();
  await page.getByText("Сравнить модели").click();
  await page.getByRole("button", { name: /Whisper large-v3-turbo/ }).click();
  await expect(page.getByText("Выбрано 1 из 2")).toBeVisible();
  await page.getByLabel("Повторять реплику").click();
  await page.getByText("Прослушать").click();
  await expect(page.getByText("Остановить")).toBeVisible();
  await page.getByText("Остановить").click();
  await expect(page.getByText("WER · проверено 0 из 2")).toBeVisible();
  const speed = page.getByRole("table", { name: "Сравнение распознавания" });
  await expect(speed.getByText("900 мс (1/2)")).toBeVisible();
  await expect(speed.getByText("17.87×")).toHaveCount(3);
  await expect(speed.getByText("2/2", { exact: true })).toHaveCount(2);
  await expect(speed.getByText("120 мс")).toHaveCount(3);
  await expect(speed.getByText("350 мс")).toHaveCount(3);
  await page.getByLabel("Фильтр реплик").selectOption("terms");
  await expect(page.getByLabel("Расхождения по терминам")).toContainText("LLM");
  await page.getByLabel("Фильтр реплик").selectOption("glossary");
  await expect(page.getByLabel("Следующая реплика")).toBeDisabled();
  await page.getByText("В черновик эталона").click();
  await expect(page.getByLabel("Текст эталона")).toHaveValue(
    "Проверим новый релиз LLM.",
  );
  await page.getByText("Отменить", { exact: true }).click();
  await expect(page.getByText("WER · проверено 0 из 2")).toBeVisible();
  await page.getByLabel("Фильтр реплик").selectOption("all");
  await page.getByText("Создать эталон").click();
  const draft = page.getByLabel("Текст эталона");
  await expect(draft).toHaveValue("Проверим новый релиз LLM.");
  await expect(page.getByLabel("Следующая реплика")).toBeDisabled();
  await expect(
    page.getByLabel("Включить в выборку для дообучения"),
  ).not.toBeChecked();
  await draft.fill("Проверим новый релиз LLM!");
  await page.getByLabel("Включить в выборку для дообучения").check();
  await page.getByText("Подтвердить эталон").click();
  await expect(page.getByText("WER · проверено 1 из 2")).toBeVisible();
  await expect(page.getByText("WER 75%")).toBeVisible();
  await expect(page.getByText("WER 0%")).toBeVisible();
  await page.screenshot({ path: info.outputPath("lab.png") });
  await page.getByLabel("Следующая реплика").click();
  await page.getByRole("button", { name: /TinyASR · поток/ }).click();
  await page.getByText("Собранный текст").click();
  await expect(page.getByLabel("Эталонная расшифровка")).toHaveValue(
    "00:00:01 · Микрофон\nПроверим новый релиз LLM!",
  );
  await expect(page.getByLabel("Собранный текст")).toHaveValue(
    "00:00:01 · Микрофон\nПроверим новый релиз LLM.\n\n00:00:08 · Система\nДа, проверим.",
  );
  await page.reload();
  await page.getByText("Лаборатория", { exact: true }).click();
  await expect(page.getByText(/В выборке для дообучения · 1/)).toBeVisible();
  await page.locator(".lab-history").click();
  await expect(page.getByText("WER · проверено 1 из 2")).toBeVisible();
  await expect(page.getByText("Выбрано 2 из 2")).toBeVisible();
  await page.getByText("Снять выбор").click();
  await expect(page.getByText("Выбрано 1 из 2")).toBeVisible();
  await page.getByRole("button", { name: "Тёмная" }).click();
  await page.setViewportSize({ width: 740, height: 540 });
  await page.getByLabel(/Только различия/).check();
  await expect(page.getByLabel("Следующая реплика")).toBeEnabled();
  await page.getByLabel("Фильтр реплик").selectOption("0");
  await expect(page.getByLabel(/Только различия/)).not.toBeChecked();
  await expect(page.getByLabel("Реплика", { exact: true })).toHaveValue("1");
  await expect(page.getByLabel("Следующая реплика")).toBeDisabled();
  expect(
    await page
      .locator(".lab")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);
  await page.getByLabel("Удалить прогон").click();
  await page.getByText("Удалить результаты").click();
  await expect(
    page.getByText("Для этой встречи ещё нет сравнений."),
  ).toBeVisible();
  await page.locator(".lab-collection summary").click();
  await page.getByLabel("Только выборка для дообучения").check();
  await page.getByLabel("Удалить эталон").click();
  await page.getByText("Удалить из всех прогонов").click();
  await expect(page.locator(".lab-collection")).toHaveCount(0);
});

test("Выборка · проверка, фильтры, явный экспорт и отмена", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    const items = ["Первая", "Вторая", "Третья"].map((text, i) => ({
      id: i ? "two" : "one",
      reference: {
        start: i * 2000,
        end: i * 2000 + 1000,
        training: i !== 2,
        channel: i ? "system" : "mic",
        text,
      },
    }));
    let cancel: () => void = () => {};
    let attempt = 0;
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (
            command: string,
            args: {
              item: (typeof items)[number];
              items: typeof items;
              training: boolean;
              text: string;
              cancel: boolean;
              key: string;
            },
          ) => {
            switch (command) {
              case "library_list":
                return ["one", "two"].map((id, i) => ({
                  id,
                  title: "Тест " + i,
                  startedAt: 1700000000000 + i,
                  hasAudio: true,
                  hasFinal: true,
                  duration: 9000,
                  artifactCount: 0,
                }));
              case "library_detail":
                return { channels: ["mic", "system"], documents: [] };
              case "recording_status":
                return null;
              case "lab_catalog":
                return { references: [], history: [], models: [], invalid: 0 };
              case "lab_status":
                return { running: false };
              case "dataset_list":
                return {
                  items: structuredClone(items),
                  folder: "/local/exports",
                  unavailable: 0,
                };
              case "dataset_audio": {
                const buf = new ArrayBuffer(64004);
                new DataView(buf).setUint32(0, 16000, true);
                return buf;
              }
              case "dataset_update": {
                const row = items.find(
                  (r) => r.reference.start === args.item.reference.start,
                )!;
                row.reference = {
                  ...row.reference,
                  text: args.text,
                  training: args.training,
                };
                return row.reference;
              }
              case "dataset_progress":
                if (args.cancel) cancel();
                return 0;
              case "dataset_export":
                if (
                  args.items.length !== 1 ||
                  args.items[0].reference.text !== "Правка" ||
                  !args.items[0].reference.training
                )
                  throw "Неверная выборка";
                if (attempt++ === 0)
                  return new Promise((_, reject) => {
                    cancel = () => reject("Экспорт отменён.");
                  });
                return { key: "demo", count: 1, duration_ms: 1000 };
              case "dataset_reveal":
                sessionStorage.setItem("opened", args.key);
                return;
              default:
                throw "Нет команды";
            }
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByText("Лаборатория", { exact: true }).click();
  await page.getByText("Выборка и экспорт").click();
  await expect(page.locator(".dataset-row")).toHaveCount(2);
  await page.getByLabel("Прослушать реплику 1").click();
  await page.getByLabel("Остановить", { exact: true }).click();
  await page.getByLabel("Все доступные").check();
  await page.getByLabel("Канал выборки").selectOption("system");
  await expect(
    page.getByText("Экспортировать", { exact: true }),
  ).toBeDisabled();
  await page.getByText("Исключить из выборки").click();
  await expect(page.locator(".dataset-row")).toHaveCount(0);
  await page.getByLabel("Состав выборки").selectOption("all");
  await expect(page.getByLabel("Выбрать реплику · 3")).toBeDisabled();
  await page.getByLabel("Поиск по эталонам").fill("Третья");
  await page.getByText("Добавить в выборку").click();
  await page.getByText("Править", { exact: true }).click();
  await page.getByLabel("Правка эталона").fill("Правка");
  await page.getByText("Сохранить эталон").click();
  await page.getByLabel("Поиск по эталонам").fill("");
  await page.getByLabel("Встреча в выборке").selectOption("two");
  await page.getByLabel("Все доступные").check();
  await expect(page.getByLabel("Выбрать реплику · 3")).toBeChecked();
  await page.screenshot({ path: info.outputPath("dataset.png") });
  await page.getByText("Экспортировать", { exact: true }).click();
  await page.getByText("Сохранить на устройстве").click();
  await page.getByText("Отменить экспорт").click();
  await expect(page.getByText("Экспорт отменён.")).toBeVisible();
  await page.getByRole("button", { name: "Тёмная" }).click();
  await page.setViewportSize({ width: 740, height: 540 });
  await page.getByText("Экспортировать", { exact: true }).click();
  await page.getByText("Сохранить на устройстве").click();
  await expect(page.getByText(/Датасет сохранён/)).toBeVisible();
  await page.getByText("Открыть папку").click();
  expect(await page.evaluate(() => sessionStorage.getItem("opened"))).toBe(
    "demo",
  );
  expect(
    await page
      .locator(".dataset")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);
});

test("Обучение · контрольная встреча, отмена, WER и удаление копии", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    let cancel = () => {};
    let attempt = 0;
    const before = {
      rate: 0.25,
      words: 4,
      substitutions: 1,
      insertions: 0,
      deletions: 0,
    };
    const report = {
      key: "12345678",
      created: 1700000000000,
      model: "base",
      language: "ru",
      epochs: 2,
      train: 2,
      test: 1,
      holdout: "one",
      loss: [0.6, 0.5, 0.4],
      before,
      after: { ...before, rate: 0.5, substitutions: 2 },
    };
    const items = ["one", "two", "two"].map((id, i) => ({
      id,
      reference: {
        start: i * 2000,
        end: i * 2000 + 1000,
        training: true,
        channel: i ? "system" : "mic",
        text: "Тест",
      },
    }));
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (
            command: string,
            args: {
              request: { items: typeof items; holdout: string; epochs: number };
              cancel: boolean;
              key: string;
            },
          ) => {
            const saved = sessionStorage.getItem("trained");
            switch (command) {
              case "library_list":
                return ["one", "two"].map((id, i) => ({
                  id,
                  title: "Тест " + i,
                  startedAt: 1700000000000 + i,
                  hasAudio: true,
                  hasFinal: true,
                  duration: 9000,
                  artifactCount: 0,
                }));
              case "library_detail":
                return { channels: ["mic", "system"], documents: [] };
              case "recording_status":
                return null;
              case "lab_catalog":
                return {
                  references: [],
                  history: [],
                  models: saved ? ["base", "base@12345678"] : ["base"],
                  invalid: 0,
                };
              case "lab_status":
                return { running: false };
              case "dataset_list":
                return {
                  items: structuredClone(items),
                  folder: "/local/exports",
                  unavailable: 0,
                };
              case "training_catalog":
                return {
                  models: ["base"],
                  reports: saved ? [report] : [],
                  invalid: 0,
                };
              case "training_progress":
                if (args.cancel) cancel();
                return {
                  running: true,
                  stage: "Обучение",
                  cancel: args.cancel,
                  done: 1,
                  total: 8,
                };
              case "training_start":
                if (
                  args.request.items.length !== 3 ||
                  args.request.holdout !== "one" ||
                  args.request.epochs !== 2
                )
                  throw "Неверные настройки";
                if (attempt++ === 0)
                  return new Promise((_, reject) => {
                    cancel = () => reject("Обучение отменено.");
                  });
                sessionStorage.setItem("trained", "yes");
                return report;
              case "training_delete":
                if (args.key === "12345678")
                  sessionStorage.removeItem("trained");
                return;
              default:
                throw "Нет команды";
            }
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByText("Лаборатория", { exact: true }).click();
  await page.getByText("Выборка и экспорт").click();
  const training = page.getByRole("button", {
    name: "Дообучение",
    exact: true,
  });
  await training.click();
  await expect(page.getByText(/хотя бы двух встреч/)).toBeVisible();
  await page.getByText("К выборке").click();
  await page.getByLabel("Все доступные").check();
  await training.click();
  await page.getByLabel("Контрольная встреча").selectOption("one");
  await page.getByLabel("Эпохи").selectOption("2");
  await expect(page.getByText(/Обучение · 2 репл/)).toBeVisible();
  await page.getByText("Начать дообучение").click();
  await page.getByText("Обучить на устройстве").click();
  await expect(page.getByText("К выборке")).toBeDisabled();
  await page.getByText("Отменить обучение").click();
  await expect(page.getByText("Обучение отменено.")).toBeVisible();
  await page.getByText("Начать дообучение").click();
  await page.getByText("Обучить на устройстве").click();
  await expect(page.getByText("WER вырос на 25 п. п.")).toBeVisible();
  await page.screenshot({ path: info.outputPath("training.png") });
  await page.getByText("К выборке").click();
  await page
    .locator(".dataset")
    .getByRole("button", { name: "Лаборатория", exact: true })
    .click();
  await expect(
    page.getByRole("button", { name: /Обученная копия/ }),
  ).toHaveAttribute("aria-pressed", "false");
  await page.getByText("Выборка и экспорт").click();
  await training.click();
  await page.getByRole("button", { name: "Тёмная" }).click();
  await page.setViewportSize({ width: 740, height: 540 });
  await expect(page.getByText("WER вырос на 25 п. п.")).toBeVisible();
  expect(
    await page
      .locator(".training")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBe(0);
  await page.getByLabel("Удалить эксперимент").click();
  await page.getByText("Удалить копию", { exact: true }).click();
  await expect(page.getByText("История экспериментов")).toHaveCount(0);
});

test("Итоги, письмо и собственный шаблон в библиотеке", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    const docs: Record<string, unknown>[] = [
      {
        version: 2,
        body: "Обсудили первый запуск",
        title: "Расшифровка · v2",
        fingerprint: "abc",
      },
      {
        artifact: "previous",
        stale: true,
        template: "builtin.daily",
        title: "Итоги v1",
        body: "Устаревший текст",
      },
    ];
    const templates = [
      {
        id: "builtin.daily",
        name: "Daily",
        letter: false,
        instructions: "Два прохода",
      },
      {
        id: "builtin.brief",
        name: "Обычная встреча",
        letter: false,
        instructions: "Главное",
      },
      {
        id: "builtin.follow_up",
        name: "Follow-up",
        letter: true,
        instructions: "Поблагодари за встречу",
      },
    ];
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (
            command: string,
            args: {
              source: {
                template: string;
                selection?: { mine: number[]; echo: number[] };
                fingerprint: string;
                version: number;
              };
              profile: string;
              body: string;
              item: (typeof templates)[0];
            },
          ) => {
            switch (command) {
              case "library_list":
                return [
                  {
                    id: "a",
                    title: "Обсуждение",
                    startedAt: 1700000000000,
                    duration: 60000,
                    hasFinal: true,
                    artifactCount: 0,
                  },
                ];
              case "library_detail":
                return { channels: ["mic", "system"], documents: docs };
              case "editor_load":
                return {
                  rows: [
                    {
                      index: 3,
                      channel: "mic",
                      start: 62000,
                      text: "Готовлю отчёт",
                    },
                    {
                      index: 5,
                      channel: "mic",
                      start: 72000,
                      text: "Эхо",
                      duplicate: true,
                    },
                  ],
                };
              case "editor_audio": {
                const buf = new ArrayBuffer(64004);
                new DataView(buf).setUint32(0, 16000, true);
                return buf;
              }
              case "summary_templates":
                return templates;
              case "lan_generate":
                document.documentElement.dataset.lanSent = "true";
                return "Письмо из сети";
              case "model_settings_load":
                return {
                  lan: { model: "demo", url: "http://10.0.0.1:8001" },
                  settings: {
                    profiles: [{ id: "local", model: "m", name: "Локальная" }],
                    post: "local",
                  },
                };
              case "summary_template_change":
                return [...templates, { ...args.item, id: "custom" }];
              case "summary_generate":
                if (
                  args.source.fingerprint !== "abc" ||
                  args.source.version !== 2 ||
                  args.profile !== "local"
                )
                  throw "Источник изменён";
                if (args.source.template === "builtin.daily") {
                  if (
                    args.source.selection?.mine[0] !== 3 ||
                    args.source.selection?.echo[0] !== 5
                  )
                    throw "Не передана разметка";
                  return "## Вы · подтверждённые реплики\n- [01:02 · #3] Планы — Готовлю отчёт\n- [01:08 · #4] Проверить — Контекст";
                }
                return args.source.template === "custom"
                  ? "## Решения\n- [01:02 · #3] [01:12 · #5] Черновик итогов"
                  : "Тема письма";
              case "summary_save":
                docs.push({
                  title: "Документ",
                  artifact: "new" + docs.length,
                  playback: args.body.includes(" · #") ? 2 : null,
                  body: args.body,
                });
                return "new" + (docs.length - 1);
              default:
                throw "Нет команды";
            }
          },
        },
      },
    });
  });
  const button = (name: string) =>
    page.getByRole("button", { name, exact: true });
  await page.goto("/");
  await button("Итоги").click();
  await button("Новый шаблон").click();
  await page.getByLabel("Название", { exact: true }).fill("Ретроспектива");
  await page.getByLabel("Инструкции для модели").fill("Что улучшить");
  await button("Сохранить шаблон").click();
  await expect(button("Ретроспектива")).toHaveAttribute("aria-pressed", "true");
  await page.screenshot({ path: info.outputPath("summary-light.png") });
  await button("Составить итоги").click();
  const body = page.getByLabel("Текст документа");
  await expect(body).toHaveValue(/Черновик итогов/);
  await page.getByText("Послушать источники").click();
  await button("Реплика 01:12").click();
  await expect(button("Реплика 01:12")).toHaveAttribute("aria-pressed", "true");
  await body.fill("## Решения\n- [01:02 · #3] [01:12 · #5] Проверенные итоги");
  await button("Сохранить во встрече").click();
  await expect(page.locator("article")).toContainText("Проверенные итоги");
  await expect(page.locator("article .daily-link")).toHaveCount(2);
  await button("Реплика 01:02").click();
  await expect(button("Реплика 01:02")).toHaveAttribute("aria-pressed", "true");
  await page.getByLabel("Материал встречи").selectOption("0");
  await button("Тёмная").click();
  await page.setViewportSize({ width: 740, height: 510 });
  await button("Письмо").click();
  await page.screenshot({ path: info.outputPath("letter-dark.png") });
  await button("Написать письмо").click();
  await expect(body).toHaveValue("Тема письма");
  await button("Закрыть").click();
  await button("Отбросить").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await button("Письмо").click();
  const model = page.getByLabel("Модель постобработки");
  await expect(model).toHaveValue("local");
  await model.selectOption("@lan");
  await button("Написать письмо").click();
  await expect(page.getByText(/HTTP не шифрует/)).toBeVisible();
  await button("Отмена").click();
  await expect(page.locator("html")).not.toHaveAttribute(
    "data-lan-sent",
    "true",
  );
  await button("Написать письмо").click();
  await button("Передать один раз").click();
  await expect(body).toHaveValue("Письмо из сети");
  await button("Закрыть").click();
  await button("Отбросить").click();
  await page.getByLabel("Материал встречи").selectOption("1");
  await button("Пересоздать по v2").click();
  await page.locator(".daily-select summary").click();
  await page.getByLabel("Авторство 01:02").selectOption("mine");
  await page.getByLabel("Авторство 01:12").selectOption("echo");
  await button("Составить итоги").click();
  await expect(body).toHaveValue(/Готовлю отчёт/);
  await page.getByText("Послушать источники").click();
  await button("Реплика 01:02").click();
  await expect(button("Реплика 01:02")).toHaveAttribute("aria-pressed", "true");
  await button("Сохранить во встрече").click();
  await expect(page.locator("article .daily-point").first()).toContainText(
    "Готовлю отчёт",
  );
  await expect(button("Реплика 01:08")).toBeHidden();
  await page.getByText("Проверить и послушать контекст · 1").click();
  await expect(button("Реплика 01:08")).toBeVisible();
  await button("Реплика 01:02").click();
  await expect(button("Реплика 01:02")).toHaveAttribute("aria-pressed", "true");
  await page.screenshot({ path: info.outputPath("daily-check.png") });
});
test("Глоссарий сохраняет область, поддерживает поиск, экспорт и удаление", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    let entries: {
      id: string;
      surface: string;
      canonical: string;
      language: string;
      meeting: string;
      replacement: boolean;
    }[] = [];
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (
            command: string,
            args: {
              request: { entry: (typeof entries)[number]; action: string };
            },
          ) => {
            if (command === "library_list")
              return [
                {
                  id: "m",
                  startedAt: 10,
                  title: "Проверка",
                  duration: 20,
                  artifactCount: 0,
                },
              ];
            if (command === "dictionary") {
              const r = args.request;
              if (r.action === "save") entries = [{ ...r.entry, id: "x" }];
              if (r.action === "delete") entries = [];
              return { entries, revision: "r" };
            }
            return null;
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Глоссарий" }).click();
  await page.getByRole("button", { name: "Добавить", exact: true }).click();
  await page.getByLabel("Как распознано").fill("графану");
  await page.getByLabel("Как писать").fill("Grafana");
  await page.getByLabel("Где применять").selectOption("m");
  await page.getByRole("button", { name: "Сохранить" }).click();
  const q = page.getByLabel("Поиск по словарю");
  await q.fill("другое");
  await expect(page.getByText("Совпадений нет")).toBeVisible();
  await q.fill("graf");
  await expect(
    page.getByText("графану", { exact: false }).first(),
  ).toBeVisible();
  await page.screenshot({ path: info.outputPath("dictionary.png") });
  await page.getByRole("button", { name: "Тёмная" }).click();
  await page.setViewportSize({ width: 740, height: 540 });
  await page.screenshot({
    animations: "disabled",
    path: info.outputPath("dictionary-dark.png"),
  });
  await page.getByText("Экспорт CSV", { exact: true }).click();
  await expect(page.getByLabel("Текст CSV")).toHaveValue(
    /"meeting","m","replacement"/,
  );
  await page.getByText("Закрыть", { exact: true }).click();
  await page.getByLabel("Изменить графану").click();
  await expect(page.getByLabel("Где применять")).toHaveValue("m");
  await page.getByText("Отмена", { exact: true }).click();
  await page.getByLabel("Удалить графану").click();
  await page.getByText("Удалить", { exact: true }).click();
  await expect(page.getByText("Добавьте первый термин")).toBeVisible();
});

test("Итоги · изменения, версия источника, аудио и контекст", async ({
  page,
}, info) => {
  await page.addInitScript(() => {
    const docs = [7, 6, 5].map((v) => ({
      artifact: "b" + v,
      title: "Итоги · v" + v,
      brief_version: v,
      body: "Проверить запуск",
      created: 1700000000000 + v,
      template: "builtin.brief",
    }));
    const cell = (text: string, highlights: number[] = []) => ({
      text,
      highlights,
      line: 1,
      heading: false,
    });
    Object.defineProperty(window, "__TAURI__", {
      value: {
        window: { getCurrentWindow: () => ({ setTheme: async () => {} }) },
        core: {
          invoke: async (command: string, args: Record<string, unknown>) => {
            switch (command) {
              case "library_list":
                return [
                  {
                    id: "demo",
                    title: "Планирование",
                    startedAt: 1700000000000,
                    duration: 90000,
                    hasFinal: true,
                    artifactCount: 4,
                  },
                ];
              case "library_detail":
                return {
                  channels: ["system"],
                  documents: [
                    ...docs,
                    { artifact: "mail", title: "Письмо", body: "Текст" },
                  ],
                };
              case "summary_compare":
                if (args.id !== "demo" || args.after !== "b7")
                  throw "Неверная версия";
                return [
                  {
                    before: cell("Проверить запуск отчёта", [2]),
                    after: cell("Проверить запуск Airflow", [2]),
                    changed: true,
                  },
                  {
                    before: cell("Проверить Grafana"),
                    after: cell("Проверить Grafana"),
                    changed: false,
                  },
                ];
              case "summary_sources": {
                if (args.artifact === "b5")
                  throw "Исходная расшифровка изменилась";
                const version = args.artifact === "b7" ? 7 : 6;
                return {
                  editor: {
                    version,
                    speakers: [],
                    rows: [
                      "До встречи",
                      "Проверить запуск",
                      "Следующий вопрос",
                    ].map((text, index) => ({
                      text,
                      index,
                      start: index * 84000,
                      end: index * 84000 + 2000,
                      audio: version === 7,
                      channel: "system",
                    })),
                  },
                  references: version === 6 ? [1, 2] : [],
                  matches: [1],
                };
              }
              case "editor_audio": {
                sessionStorage.setItem(
                  "played",
                  JSON.stringify([args.id, args.version, args.index]),
                );
                const buf = new ArrayBuffer(32004);
                new DataView(buf).setUint32(0, 16000, true);
                return buf;
              }
              case "recording_status":
                return null;
              default:
                throw "Неожиданная команда";
            }
          },
        },
      },
    });
  });
  await page.goto("/");
  await page.getByText("Сравнить итоги", { exact: true }).click();
  const panel = page.getByRole("dialog");
  await expect(panel.getByLabel("Ранняя версия")).toHaveValue("b6");
  await expect(panel.getByLabel("Поздняя версия")).toHaveValue("b7");
  await expect(panel.locator("del")).toHaveText("отчёта");
  await expect(panel.locator("ins")).toHaveText("Airflow");
  await expect(panel.getByText("Проверить Grafana")).toHaveCount(0);
  await panel.getByLabel(/Только различия/).uncheck();
  await expect(panel.getByText("Проверить Grafana")).toHaveCount(2);
  await page.screenshot({ path: info.outputPath("summary-light.png") });
  await page.emulateMedia({ colorScheme: "dark" });
  await page.setViewportSize({ width: 740, height: 510 });
  await panel.getByRole("button", { name: /К репликам v7 .*Airflow/ }).click();
  await expect(panel.getByText("Возможные источники")).toBeVisible();
  await panel.getByLabel("Прослушать 01:24").click();
  await expect
    .poll(() => page.evaluate(() => sessionStorage.getItem("played")))
    .toBe('["demo",7,1]');
  await panel.getByText("В контексте").click();
  await expect(panel.getByText("Следующий вопрос")).toBeVisible();
  await expect(panel.locator('[data-focus="true"]')).toBeInViewport();
  expect(await panel.evaluate((n) => n.scrollWidth - n.clientWidth)).toBe(0);
  await page.screenshot({ path: info.outputPath("summary-dark.png") });
  await panel.getByLabel("Поиск по расшифровке").fill("вопрос");
  await expect(panel.getByText("До встречи")).toHaveCount(0);
  await panel.getByText("К сравнению").click();
  await panel.getByRole("button", { name: /К репликам v6 .*отчёта/ }).click();
  await expect(panel.getByText("Ссылки из итогов · 2")).toBeVisible();
  await expect(panel.getByText("До встречи")).toHaveCount(0);
  await expect(panel.getByText(/Аудио недоступно/)).toHaveCount(2);
  await panel.getByLabel("Ранняя версия").selectOption("b5");
  await panel.getByRole("button", { name: /К репликам v5 .*отчёта/ }).click();
  await expect(
    panel.getByText("Исходная расшифровка изменилась"),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
});
