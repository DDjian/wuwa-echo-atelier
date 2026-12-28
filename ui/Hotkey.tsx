import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
export type Binding = {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  code: string;
};
export type Hotkey = {
  binding: Binding;
  revision: number;
  state: "active" | "inactive" | "conflict" | "error";
};
const initial = { ctrl: false, alt: true, shift: false, code: "KeyE" };
export function label(b: Binding) {
  return [
    b.ctrl && "Ctrl",
    b.alt && "Alt",
    b.shift && "Shift",
    b.code.replace(/^(Key|Digit)/, ""),
  ]
    .filter(Boolean)
    .join("+");
}
export function Caps({ binding }: { binding: Binding }) {
  return (
    <span className="caps">
      {label(binding)
        .split("+")
        .map((k) => (
          <kbd key={k}>{k}</kbd>
        ))}
    </span>
  );
}
export function Recorder({
  status,
  accept,
  recording,
}: {
  status: Hotkey;
  accept: (h: Hotkey) => void;
  recording: { current: boolean };
}) {
  const [capture, set] = useState(false),
    [candidate, offer] = useState<Binding>(),
    [busy, wait] = useState(false),
    [message, say] = useState("");
  function stop() {
    recording.current = false;
    set(false);
    offer(undefined);
  }
  useEffect(() => {
    if (!capture) return;
    recording.current = true;
    function key(e: KeyboardEvent) {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Tab") {
        stop();
        return;
      }
      e.stopPropagation();
      e.preventDefault();
      if (e.key === "Escape") {
        stop();
        return;
      }
      if (e.repeat || ["Control", "Shift", "Alt"].includes(e.key)) return;
      const b = {
        ctrl: e.ctrlKey,
        alt: e.altKey,
        shift: e.shiftKey,
        code: e.code,
      };
      if (
        e.metaKey ||
        e.getModifierState("AltGraph") ||
        !(b.ctrl || b.alt || b.shift) ||
        !/^(Key[A-Z]|Digit[0-9]|F([1-9]|1[01]))$/.test(b.code)
      )
        return say("请使用 Ctrl、Alt 或 Shift 搭配字母、数字或 F1–F11");
      if (
        (b.alt && b.code === "F4") ||
        (b.ctrl && !b.alt && /^(Key[ACFLNOPRSTVWXYZ]|F4)$/.test(b.code)) ||
        (b.shift && b.code === "F10")
      )
        return say("系统或编辑保留组合，请换一个");
      stop();
      say("");
      if (label(b) !== label(status.binding) || status.state !== "active")
        offer(b);
    }
    window.addEventListener("keydown", key, true);
    window.addEventListener("blur", stop);
    window.addEventListener("cancel-recording", stop);
    return () => {
      recording.current = false;
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("blur", stop);
      window.removeEventListener("cancel-recording", stop);
    };
  }, [capture, status]);
  async function apply(binding: Binding) {
    wait(true);
    stop();
    say("");
    try {
      accept(
        await invoke<Hotkey>("set_picker_hotkey", {
          binding,
          expectedRevision: status.revision,
        }),
      );
      say("快捷键已保存");
    } catch (e) {
      const err = e as { current?: Hotkey; message?: string };
      if (err.current) accept(err.current);
      say(
        `${label(binding)} · ${err.message || String(e)}${err.current?.state === "active" ? "，仍使用 " + label(err.current.binding) : ""}`,
      );
    } finally {
      wait(false);
    }
  }
  return (
    <section>
      <div className="line">
        <h2>锁角快捷键</h2>
        <Caps binding={candidate ?? status.binding} />
        <span className="spacer" />
        {capture ? (
          <button onClick={stop} autoFocus onBlur={stop}>
            请按组合键…　Esc 取消
          </button>
        ) : candidate ? (
          <>
            <button onClick={stop}>取消</button>
            <button className="primary" onClick={() => apply(candidate)}>
              应用
            </button>
          </>
        ) : (
          <>
            <button
              disabled={busy}
              onClick={() => {
                say("");
                recording.current = true;
                set(true);
              }}
            >
              录制
            </button>
            <button disabled={busy} onClick={() => apply(initial)}>
              恢复默认
            </button>
          </>
        )}
      </div>
      <p>在鸣潮或声骸工坊前台打开快速选角，选中后锁定。</p>
      <span role="status">{message}</span>
    </section>
  );
}
