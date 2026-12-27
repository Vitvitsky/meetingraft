export type Recording = { id: string; label: string };
export type Reference = {
  channel: string;
  start: number;
  end: number;
  text: string;
  training: boolean;
};
export const stamp = (ms: number) =>
  [
    Math.floor(ms / 3600000),
    Math.floor(ms / 60000) % 60,
    Math.floor(ms / 1000) % 60,
  ]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
export const channel = (r: { channel: string }) =>
  r.channel === "mic" ? "Микрофон" : "Система";
