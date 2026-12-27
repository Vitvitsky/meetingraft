import { useEffect, useRef, useState } from "react";
import { invoke } from "./bridge";

// Один источник на редактор. Запоздалый ответ IPC не запускает старую реплику.
export function useSegmentPlayer(id: string) {
  const context = useRef<AudioContext | null>(null);
  const source = useRef<AudioBufferSourceNode | null>(null);
  const serial = useRef(0);
  const options = useRef({ speed: 1, loop: false });
  const [playing, setPlaying] = useState<number>();
  const [error, setError] = useState("");
  const [speed, rate] = useState(1);
  const [loop, repeat] = useState(false);
  function stop() {
    serial.current++;
    source.current?.stop();
    source.current = null;
    setPlaying(undefined);
    setError("");
  }
  useEffect(
    () => () => {
      serial.current++;
      source.current?.stop();
      void context.current?.close();
      context.current = null;
    },
    [],
  );
  async function play(
    version:
      number | string | { id: string; reference: import("./labShared").Reference },
    index: number,
  ) {
    stop();
    if (playing === index) return;
    const token = serial.current;
    setPlaying(index);
    try {
      const ctx = (context.current ??= new AudioContext());
      await ctx.resume();
      const bytes =
        typeof version === "object"
          ? await invoke<ArrayBuffer>("dataset_audio", { item: version })
          : typeof version === "string"
            ? await invoke<ArrayBuffer>("lab_audio", {
                id,
                run: version,
                index,
              })
            : await invoke<ArrayBuffer>("editor_audio", { id, version, index });
      if (token !== serial.current) return;
      const view = new DataView(bytes);
      const buffer = ctx.createBuffer(
        1,
        (bytes.byteLength - 4) / 2,
        view.getUint32(0, true),
      );
      const mono = buffer.getChannelData(0);
      for (let i = 0; i < mono.length; i++)
        mono[i] = view.getInt16(4 + i * 2, true) / 32768;
      const node = ctx.createBufferSource();
      node.buffer = buffer;
      node.playbackRate.value = options.current.speed;
      node.loop = options.current.loop;
      node.connect(ctx.destination);
      node.onended = () => {
        if (token === serial.current) {
          source.current = null;
          setPlaying(undefined);
        }
      };
      source.current = node;
      node.start();
    } catch (e) {
      if (token === serial.current) {
        setPlaying(undefined);
        source.current = null;
        setError(
          typeof e === "string" ? e : "Не удалось воспроизвести реплику.",
        );
      }
    }
  }
  return {
    playing,
    play,
    stop,
    error,
    speed,
    loop,
    setSpeed: (value: number) => {
      options.current.speed = value;
      rate(value);
      if (source.current) source.current.playbackRate.value = value;
    },
    toggle: () => {
      options.current.loop = !loop;
      repeat(!loop);
      if (source.current) source.current.loop = !loop;
    },
  };
}
