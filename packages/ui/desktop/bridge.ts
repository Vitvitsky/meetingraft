export async function invoke<T>(
  command: string,
  args?: Record<string, unknown>,
) {
  if (!window.__TAURI__)
    throw "Для работы с локальными данными откройте MeetingRaft Desktop.";
  return window.__TAURI__.core.invoke<T>(command, args);
}
