import { test, expect } from "@playwright/test";
for (const mode of ["light", "dark"]) {
  for (const story of [
    "library",
    "live",
    "summary",
    "transcript",
    "lab",
    "models",
  ]) {
    test(story + " " + mode, async ({ page }, info) => {
      const errors: string[] = [];
      page.on("pageerror", (err) => errors.push(err.message));
      await page.goto(
        "/iframe.html?id=hybrid--" +
          story +
          "&viewMode=story&globals=appearance:" +
          mode,
      );
      await expect(page.locator(".mr")).toHaveCSS(
        "background-color",
        mode === "dark" ? "rgb(17, 21, 27)" : "rgb(255, 255, 255)",
      );
      await expect(page.locator("main h1")).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      await page.screenshot({
        path: info.outputPath(story + "-" + mode + ".png"),
        fullPage: true,
      });
      for (const width of [1280, 950, 740]) {
        await page.setViewportSize({ width, height: 824 });
        expect(
          await page.evaluate(() => document.documentElement.scrollWidth),
        ).toBe(width);
      }
      expect(errors).toEqual([]);
    });
  }
}
test("Профиль и клавиатура", async ({ page }) => {
  await page.goto("/iframe.html?id=hybrid--models&viewMode=story");
  const add = page.getByRole("button", { name: "Добавить модель" });
  await add.click();
  await page.keyboard.press("Escape");
  await expect(add).toBeFocused();
  await add.click();
  await page.getByLabel("Название модели").fill("Локальная 2");
  await page.getByRole("dialog").getByText("Добавить", { exact: true }).click();
  await expect(page.locator("main h2")).toHaveText("Локальная 2");
  await page.getByRole("tab", { name: "Постобработка" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("combobox")).toHaveCount(2);
});
test("Выбранная реплика и статистика", async ({ page }) => {
  await page.goto("/iframe.html?id=hybrid--transcript&viewMode=story");
  await page.getByText("Что осталось до пилота?").click();
  await page.getByText("Сравнить модели").click();
  await page.locator(".mr-comparison").first().click();
  await page.getByText("Подтвердить", { exact: true }).click();
  await expect(page.getByText("Проверено 1 из 6")).toBeVisible();
  await page.getByText("В расшифровку", { exact: true }).click();
  await expect(page.getByLabel("Текст реплики")).toHaveValue(
    "Что осталось до пилота",
  );
});
test("Системная тема и поиск", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto(
    "/iframe.html?id=hybrid--library&viewMode=story&globals=appearance:system",
  );
  const root = page.locator(".mr");
  await expect(root).toHaveCSS("background-color", "rgb(17, 21, 27)");
  await page.getByRole("searchbox").fill("дизайн");
  await page.emulateMedia({ colorScheme: "light" });
  await expect(root).toHaveCSS("background-color", "rgb(255, 255, 255)");
  await expect(page.locator(".mr-meeting")).toHaveCount(1);
});
test("Каталог компонентов", async ({ page, request }) => {
  const index = await (await request.get("/index.json")).json();
  const ids = Object.keys(index.entries).filter(
    (id) => !id.startsWith("hybrid--"),
  );
  expect(ids.length).toBeGreaterThanOrEqual(5);
  for (const id of ids)
    for (const theme of ["light", "dark"]) {
      await page.goto(
        "/iframe.html?id=" + id + "&viewMode=story&globals=appearance:" + theme,
      );
      await expect(page.locator(".catalog")).toBeVisible();
    }
});
