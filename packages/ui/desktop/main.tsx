import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Moon, Sun, Monitor } from "lucide-react";
import { Theme, type ThemeMode } from "../src";
import { Hybrid } from "../src/Hybrid";
import "../src/styles.css";
import "./shell.css";
import { Library } from "./Library";

declare global {
  interface Window {
    __TAURI__?: {
      core: {
        invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
      };
      window: {
        getCurrentWindow(): {
          setTheme(value: "light" | "dark" | null): Promise<void>;
        };
      };
    };
  }
}

const modes = [
  ["system", "Системная", Monitor],
  ["light", "Светлая", Sun],
  ["dark", "Тёмная", Moon],
] as const;
const key = "meetingraft.appearance";
function savedMode(): ThemeMode {
  try {
    const saved = localStorage.getItem(key);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // Без доступа к хранилищу тема действует в текущем окне.
  }
  return "system";
}

function Desktop() {
  const [demo, setDemo] = useState(false);
  const [mode, setMode] = useState<ThemeMode>(savedMode);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    setError("");
    try {
      localStorage.setItem(key, mode);
    } catch {
      setError("Тема изменена только до закрытия окна.");
    }
    window.__TAURI__?.window
      .getCurrentWindow()
      .setTheme(mode === "system" ? null : mode)
      .catch(() => {
        if (current)
          setError("Не удалось изменить оформление заголовка macOS.");
      });
    return () => {
      current = false;
    };
  }, [mode]);
  useEffect(() => {
    function shortcut(e: KeyboardEvent) {
      if (
        e.defaultPrevented ||
        e.metaKey ||
        e.altKey ||
        e.ctrlKey ||
        e.repeat ||
        e.code !== "KeyD" ||
        document.querySelector('[role="dialog"]')
      )
        return;
      if (
        e.target instanceof HTMLElement &&
        (e.target.isContentEditable ||
          e.target.matches("input,textarea,select"))
      )
        return;
      setMode((old) =>
        (
          old === "system"
            ? matchMedia("(prefers-color-scheme: dark)").matches
            : old === "dark"
        )
          ? "light"
          : "dark",
      );
    }
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, []);
  const tools = (
    <div className="appearance" role="group" aria-label="Тема окна">
      {modes.map(([id, label, Icon]) => (
        <button
          type="button"
          key={id}
          title={label}
          aria-pressed={mode === id}
          onClick={() => setMode(id)}
        >
          <Icon aria-hidden />
          {label}
        </button>
      ))}
    </div>
  );
  return (
    <Theme mode={mode}>
      {demo ? (
        <Hybrid
          headerTools={
            <>
              <button className="library-link" onClick={() => setDemo(false)}>
                К библиотеке
              </button>
              {tools}
            </>
          }
        />
      ) : (
        <Library tools={tools} showDemo={() => setDemo(true)} />
      )}
      {error && (
        <div className="appearance-error" role="alert">
          {error}
        </div>
      )}
    </Theme>
  );
}
createRoot(document.getElementById("root")!).render(<Desktop />);
