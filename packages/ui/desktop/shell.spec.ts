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
