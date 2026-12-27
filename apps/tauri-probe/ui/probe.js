const invoke = window.__TAURI__.core.invoke;
const byId = id => document.getElementById(id);
async function update() {
  const r = await invoke("snapshot");
  if (r.status) {
    byId("mic").value = r.mic;
    byId("system").value = r.system;
    byId("caption").textContent = r.caption || "Ждём первую реплику…";
    byId("result").textContent = r.lost ? "Пропали буферы" : "Whisper · событий " + r.events;
    if (r.status === "recording" && r.caption) {
      await invoke("rendered", { events: r.events });
    }
    if (r.status !== "recording") {
      byId("result").textContent = r.status === "finished"
        ? "Микрофон " + r.micMs + " мс · Система " + r.systemMs + " мс"
        : "Ошибка проверки · " + r.status;
      setTimeout(() => invoke("rendered", { events: r.events }), 1200);
      return;
    }
  }
  setTimeout(update, 100);
}
update().catch(() => { byId("result").textContent = "Нет связи с ядром"; });
