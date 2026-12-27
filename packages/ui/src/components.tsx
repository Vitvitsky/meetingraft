import type { ComponentProps, ReactNode } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import * as Tabs from "@radix-ui/react-tabs";
import {
  Search,
  X,
  Check,
  AudioLines,
  Mic,
  Monitor,
  CircleAlert,
} from "lucide-react";

export type ThemeMode = "light" | "dark" | "system";
export function Theme({
  mode,
  children,
}: {
  mode: ThemeMode;
  children: ReactNode;
}) {
  return (
    <div className="mr" data-theme={mode}>
      {children}
    </div>
  );
}

export function Button({
  variant = "normal",
  className = "",
  ...rest
}: ComponentProps<"button"> & {
  variant?: "primary" | "normal" | "quiet" | "danger";
}) {
  return (
    <button
      type="button"
      className={"mr-button " + className}
      data-variant={variant}
      {...rest}
    />
  );
}
export function SearchField({
  label,
  ...props
}: Omit<ComponentProps<"input">, "type"> & { label: string }) {
  return (
    <label className="mr-field">
      <Search />
      <input placeholder={label} aria-label={label} type="search" {...props} />
    </label>
  );
}
export function Badge({
  children,
  tone = "accent",
}: {
  children: ReactNode;
  tone?: "accent" | "success" | "danger";
}) {
  return (
    <span className="mr-badge" data-tone={tone}>
      {children}
    </span>
  );
}
export function Avatar({
  name,
  tone,
}: {
  name: string;
  tone: "blue" | "purple" | "green";
}) {
  return (
    <span className="mr-avatar" data-tone={tone} aria-hidden>
      {name.charAt(0)}
    </span>
  );
}
export function Panel({
  children,
  soft = false,
}: {
  children: ReactNode;
  soft?: boolean;
}) {
  return (
    <section className="mr-panel" data-soft={soft}>
      {children}
    </section>
  );
}
export function Task({
  label,
  ...rest
}: Omit<ComponentProps<"input">, "type"> & { label: string }) {
  return (
    <label className="mr-task">
      <input type="checkbox" {...rest} />
      <span>{label}</span>
    </label>
  );
}
export function TabSet({
  label,
  items,
}: {
  label: string;
  items: { id: string; title: string; content: ReactNode }[];
}) {
  return (
    <Tabs.Root defaultValue={items[0]?.id}>
      <Tabs.List className="mr-tabs" aria-label={label}>
        {items.map((i) => (
          <Tabs.Trigger key={i.id} value={i.id}>
            {i.title}
          </Tabs.Trigger>
        ))}
      </Tabs.List>
      {items.map((i) => (
        <Tabs.Content value={i.id} key={i.id}>
          {i.content}
        </Tabs.Content>
      ))}
    </Tabs.Root>
  );
}
export function Modal({
  trigger,
  title,
  description,
  children,
  closeLabel,
  open,
  onOpenChange,
}: {
  open?: boolean;
  onOpenChange?: (value: boolean) => void;
  trigger: ReactNode;
  title: string;
  description: string;
  children: ReactNode;
  closeLabel: string;
}) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Trigger asChild>{trigger}</Dialog.Trigger>
      <Dialog.Overlay className="mr-shade" />
      <Dialog.Content className="mr-dialog">
        <div className="flex items-center justify-between">
          <Dialog.Title>{title}</Dialog.Title>
          <Dialog.Close asChild>
            <Button variant="quiet" aria-label={closeLabel}>
              <X />
            </Button>
          </Dialog.Close>
        </div>
        <Dialog.Description>{description}</Dialog.Description>
        {children}
      </Dialog.Content>
    </Dialog.Root>
  );
}
export function Feedback({
  message,
  error = false,
}: {
  message: string;
  error?: boolean;
}) {
  return (
    <div role={error ? "alert" : "status"} className="mr-feedback">
      {error ? <CircleAlert /> : <AudioLines />}
      {message}
    </div>
  );
}
export function MeetingRow({
  name,
  meta,
  selected,
  onSelect,
  icon: Icon = AudioLines,
  tone = "blue",
}: {
  icon?: typeof AudioLines;
  tone?: ComponentProps<typeof Avatar>["tone"];
  name: string;
  meta: string;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button className="mr-meeting" aria-pressed={selected} onClick={onSelect}>
      <span data-tone={tone}>
        <Icon />
      </span>
      <div>
        <strong>{name}</strong>
        <small>{meta}</small>
      </div>
    </button>
  );
}
export function Segment({
  name,
  tone,
  time,
  children,
  selected,
  onSelect,
}: {
  name: string;
  tone: ComponentProps<typeof Avatar>["tone"];
  time: string;
  children: ReactNode;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button className="mr-segment" aria-pressed={selected} onClick={onSelect}>
      <Avatar name={name} tone={tone} />
      <span className="grow">
        <span className="flex justify-between">
          <strong data-tone={tone}>{name}</strong>
          <time>{time}</time>
        </span>
        {children}
      </span>
    </button>
  );
}
export function Comparison({
  model,
  selected,
  duration,
  onSelect,
  children,
}: {
  model: string;
  selected: boolean;
  duration: string;
  onSelect: () => void;
  children: ReactNode;
}) {
  return (
    <button
      className="mr-comparison"
      aria-pressed={selected}
      onClick={onSelect}
    >
      <span className="flex items-center gap-2">
        <span className="mr-box">{selected && <Check />}</span>
        <strong>{model}</strong>
        <time className="ml-auto">{duration}</time>
      </span>
      <span>{children}</span>
    </button>
  );
}
export function Track({
  label,
  channel,
  peaks,
  progress,
  onSeek,
}: {
  label: string;
  channel: "mic" | "system";
  peaks: number[];
  progress: number;
  onSeek: (fraction: number) => void;
}) {
  return (
    <label
      className="mr-track"
      data-tone={channel === "mic" ? "blue" : "purple"}
    >
      <span>
        {channel === "mic" ? <Mic /> : <Monitor />}
        {label}
      </span>
      <span>
        <svg aria-hidden viewBox="0 0 720 60" preserveAspectRatio="none">
          {peaks.map((h, i) => {
            const x = ((i + 0.5) * 720) / peaks.length,
              y = Math.min(1, Math.abs(h)) * 28;
            return (
              <path
                key={i}
                d={"M" + x + " " + (30 - y) + "v" + 2 * y}
                stroke="currentColor"
                strokeWidth="2"
              />
            );
          })}
        </svg>
        <input
          aria-label={label}
          type="range"
          min="0"
          max="1"
          step=".001"
          value={progress}
          onChange={(e) => onSeek(e.currentTarget.valueAsNumber)}
        />
      </span>
    </label>
  );
}
