import { useState, useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";

type Connection = {
  paired: boolean;
  root: string;
  code?: string;
  roles?: { roleId: number; roleName: string }[];
  mtime?: number;
  fallback?: boolean;
};
type Option = {
  slot: number;
  same: boolean;
  cost: number | null;
  old: string;
  before: number | null;
  after: number | null;
  delta: number | null;
  notes: string[];
  changes: { key: string; diff: number; estimate: number | null }[];
};
type Comparison = { name: string; role: string; options: Option[] };
const score = (n: number | null) => (n === null ? "—" : (n / 100).toFixed(2));
const signed = (n: number, d: number) =>
  (n > 0 ? "+" : "") + (n / 10 ** d).toFixed(d);
export function Panel({
  off,
  context,
  onSync,
  onSnapshots,
  compareRoles,
  page,
  manual,
  live,
  select,
  revision,
}: {
  off: boolean;
  context: string;
  onSnapshots: (rows: NonNullable<Connection["roles"]>) => void;
  onSync: (ids: number[]) => void;
  compareRoles: (a: number, b: number) => number;
  page: number;
  manual: object | null;
  live: string;
  select: (i: number) => void;
  revision: number;
}) {
  const [root, setRoot] = useState(""),
    [state, setState] = useState<Connection>(),
    [busy, setBusy] = useState(false),
    [msg, message] = useState("");
  const [name, rename] = useState(""),
    [result, show] = useState<Comparison>(),
    [reason, warn] = useState("");
  async function run(action: string) {
    setBusy(true);
    message("");
    try {
      const next = await invoke<Connection>("panel", { action, root });
      setState(next);
      if (next.root) setRoot(next.root);
      if (action === "clear") {
        setRoot("");
        show(undefined);
      }
      if (action === "poll" && next.paired) {
        setState(
          await invoke<Connection>("panel", { action: "refresh", root: "" }),
        );
      }
    } catch (e) {
      message(String(e));
      if (action === "poll") setState((s) => (s?.paired ? s : undefined));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    if (state) onSnapshots(state.paired ? (state.roles ?? []) : []);
    if (state)
      onSync(state.paired ? (state.roles ?? []).map((r) => r.roleId) : []);
  }, [state, onSync]);
  useEffect(() => {
    void run("status");
    const off = listen("panel-hydrated", () => void run("status"));
    return () => {
      void off.then((f) => f());
    };
  }, []);
  useEffect(() => {
    if (!state?.code || busy) return;
    const t = setTimeout(() => void run("poll"), 2500);
    return () => clearTimeout(t);
  }, [state, busy]);
  useEffect(() => {
    let active = true;
    show(undefined);
    warn("");
    if (off || !state?.roles?.length || (page !== 0 && page !== 4)) return;
    invoke<Comparison>("compare", { manual, name: manual ? name : "" })
      .then((v) => {
        if (active) show(v);
      })
      .catch((e) => {
        if (active) warn(String(e));
      });
    return () => {
      active = false;
    };
  }, [off, context, manual, name, live, state, page, revision]);
  const [trial, setTrial] = useState("");
  useEffect(() => {
    setTrial("");
    if (!result || !manual || !name.trim()) return;
    let current = true;
    const timer = setTimeout(() => {
      if (current) setTrial("综合分计算中…");
      invoke<string>("trial", { manual, name })
        .then((v) => {
          if (current) setTrial(v);
        })
        .catch(() => {
          if (current) setTrial("综合分暂不可用 · 展示本地五件分");
        });
    }, 400);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [result, manual, name, context]);
  const command = `ww绑定桌面 ${state?.code}`;
  if (page !== 0 && page !== 4) return null;
  return (
    <div className="panel-sync">
      {page === 4 && (
        <>
          <h1>面板同步</h1>
          {!state?.paired ? (
            <>
              <p>
                可选 · 仅连接你信任的群主服务。配对后可读取该账号的角色面板。
              </p>
              <div className="line">
                <input
                  aria-label="gscore HTTPS 根地址"
                  placeholder="gscore HTTPS 根地址"
                  disabled={busy || !!state?.code}
                  value={root}
                  onChange={(e) => setRoot(e.target.value)}
                />
                {!state?.code && (
                  <button
                    disabled={busy || !root.trim()}
                    onClick={() => run("start")}
                  >
                    发起群聊配对
                  </button>
                )}
              </div>
              {state?.code && (
                <article>
                  <strong>{command}</strong>{" "}
                  <button
                    onClick={() =>
                      navigator.clipboard.writeText(command).then(
                        () => message("已复制"),
                        () => message("请手动复制命令"),
                      )
                    }
                  >
                    复制命令
                  </button>{" "}
                  <button disabled={busy} onClick={() => run("clear")}>
                    取消
                  </button>
                  <p>
                    在群聊发送上方命令，3 分钟内有效。仅批准自己发起的配对。
                  </p>
                </article>
              )}
            </>
          ) : (
            <>
              <p>
                {state.root} · 已同步 {state.roles?.length ?? 0} 个角色
              </p>
              <div className="line">
                <button disabled={busy} onClick={() => run("refresh")}>
                  {busy ? "同步中…" : "一键刷新快照"}
                </button>
                <button
                  disabled={busy}
                  onClick={() =>
                    confirm("断开面板并清除本机缓存？") && run("clear")
                  }
                >
                  断开并清除本机缓存
                </button>
              </div>
              <p>
                快照时间{" "}
                {state.mtime ? new Date(state.mtime).toLocaleString() : "—"}{" "}
                {state.fallback && "· 备用 JSON，可能过期"}
                <br />
                群内发送 ww解绑桌面 可撤销所有设备。
              </p>
              <p>点角色进入手工验算，不改变实时锁定</p>
              {state.roles
                ?.slice()
                .sort((a, b) => compareRoles(a.roleId, b.roleId))
                .map((r) => (
                  <button key={r.roleId} onClick={() => select(r.roleId)}>
                    {r.roleName}
                  </button>
                ))}
            </>
          )}
          {msg && <p role="status">{msg}</p>}
        </>
      )}
      {!off && !!state?.roles?.length && (
        <>
          <h2>换装对比 · 当前实值</h2>
          {manual && (
            <input
              aria-label="新声骸名称"
              placeholder="填新声骸名称以判断同名与合鸣"
              value={name}
              onChange={(e) => rename(e.target.value)}
            />
          )}
          {reason && <p>{reason}</p>}
          {result && (
            <>
              <p>
                {!manual && "最近一次有效识别 · "}
                {result.role} · {result.name || "名称待填"} · 同 COST 优先 ·
                被动/条件增益未计入
              </p>
              {trial && <p>{trial}</p>}
              {result.options.map((o) => (
                <details key={o.slot}>
                  <summary>
                    <strong>
                      槽 {o.slot}　{o.old || "空位 / 未知"}　
                      {o.same ? "同 COST · " : ""}总 COST {o.cost ?? "—"}
                    </strong>
                    <div>
                      五件 {score(o.before)} → {score(o.after)}　
                      <b>Δ {o.delta === null ? "—" : signed(o.delta, 2)}</b>
                    </div>
                  </summary>
                  {o.changes.map((c) => (
                    <span key={c.key}>
                      {c.key} {signed(c.diff, 1)}%
                      {c.estimate !== null
                        ? `（估 ${(c.estimate / 10).toFixed(1)}%）`
                        : ""}
                      　
                    </span>
                  ))}
                  {o.notes.length > 0 && (
                    <div className="caution">{o.notes.join(" · ")}</div>
                  )}
                </details>
              ))}
            </>
          )}
        </>
      )}
    </div>
  );
}
