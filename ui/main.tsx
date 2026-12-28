import { version } from "../package.json";
import { Recorder, Hotkey, label as shortcut } from "./Hotkey";
import {
  catalogOrder,
  rolePool,
  visibleRoster,
  groups,
  gridMove,
  rosterOrder,
} from "./order";
import { Panel } from "./Panel";
import { useState, useEffect, useRef, useLayoutEffect } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
type Shape = {
  x: number;
  y: number;
  w: number;
  h: number;
  color: number;
  alpha: number;
  radius: number;
  text: string;
  size: number;
  right: boolean;
};
type Scene = { x: number; y: number; w: number; h: number; items: Shape[] };
function Art({ a }: { a: Scene }) {
  return (
    <svg width={a.w} height={a.h} viewBox={`0 0 ${a.w} ${a.h}`}>
      {a.items.map(
        ({ x, y, w, h, color, alpha, radius, text, size, right }, i) => {
          const fill = "#" + color.toString(16).padStart(6, "0");
          return text ? (
            <text
              key={i}
              x={right ? x + w : x}
              y={y + h / 2}
              dominantBaseline="central"
              textAnchor={right ? "end" : "start"}
              fontWeight="bold"
              fontSize={size}
              fill={fill}
            >
              {text}
            </text>
          ) : (
            <rect
              key={i}
              x={x}
              y={y}
              width={w}
              height={h}
              rx={radius}
              fill={fill}
              opacity={alpha}
            />
          );
        },
      )}
    </svg>
  );
}
type Build = {
  id: string;
  roleId: number;
  parts: number[];
  alternative: boolean;
  scenario: string;
};
type Patch = {
  basedOn: number;
  star: Record<number, boolean>;
  pin: Record<number, boolean>;
  target: string | null;
  targets: Record<number, string>;
  branches: Record<number, string>;
  energy: Record<number, number>;
  zoom: number | null;
  offsets: number[][];
  sources: string[];
  updates: {
    repo: string;
    branch: string;
    proxies: { enabled: boolean; template: string }[];
  };
};
type Index = {
  builds: Record<string, Build>;
  roles: Record<number, string[]>;
  sets: Record<number, string[]>;
};
type Catalog = {
  roles: Record<
    number,
    {
      name: string;
      element: string;
      search: string;
      releaseOrder: number;
      starLevel: number;
      group: string;
      releasedOn: string | null;
      energyRecommendedBp: number | null;
      energySource?: string | null;
      energyRules: { chainMin: number; bp: number }[];
      branches?: { id: string; name: string; echoModal: string }[];
      panelFallback?: string;
    }
  >;
  sets: Record<
    number,
    { name: string; effects: Record<number, string>; boundOnly: boolean }
  >;
  tiers: Record<string, number[]>;
  revision: number;
  builtin: number;
  patch: Patch;
  legacy: boolean;
  warning: boolean;
  hotkey: Hotkey;
};
type Pair = [string, number];
type Item = {
  role: number;
  cost: number;
  set: number;
  phantom: boolean;
  feather: boolean;
  rows: Pair[];
};
type Result = [
  {
    kind: string;
    card?: {
      role: string;
      grade: string;
      score: string;
      rows: { score: string; current?: string; class: string }[];
    };
  },
  Scene | null,
  Index,
  [number, string, string][],
];
const a: Pair[] = [
  ["攻击", 180],
  ["小生命", 22800],
  ["暴击伤害", 138],
  ["小生命", 4700],
  ["解放伤害", 116],
  ["普攻伤害", 86],
  ["暴击", 93],
];
const samples: [string, number, number, Pair[]][] = [
  ["爱弥斯 · 成品", 1210, 27, structuredClone(a)],
  ["尤诺 · 成品", 1410, 20, a],
  [
    "奥古斯塔 · 成品",
    1306,
    20,
    [
      ...a.slice(0, 2),
      ["小攻击", 400],
      ["暴击", 75],
      ["小防御", 600],
      ["共鸣效率", 108],
      ["暴击伤害", 138],
    ],
  ],
  ["夏空 · 成品", 1407, 17, a],
  ["尤诺 · 3/5", 1410, 20, a.slice(0, 5)],
  ["安娜 · 恒谐", 1213, 39, a.slice(0, 4)],
  ["安娜 · 震谐", 1213, 24, a.slice(0, 5)],
];
function sample(i: number): Item {
  const [, role, set, rows] = samples[i];
  return {
    role,
    set,
    rows: structuredClone(rows),
    cost: 1,
    phantom: true,
    feather: false,
  };
}
const stats: Record<number, Record<string, number>> = {
  1: { 攻击: 180, 生命: 228, 防御: 180 },
  3: {
    攻击: 300,
    生命: 300,
    防御: 380,
    共鸣效率: 320,
    ...Object.fromEntries(
      "冷凝 热熔 导电 气动 衍射 湮灭".split(" ").map((e) => [e + "伤害", 300]),
    ),
  },
  4: {
    暴击: 220,
    暴击伤害: 440,
    治疗效果: 264,
    攻击: 330,
    生命: 330,
    防御: 418,
  },
};
const shape = (n: number) => [[5], [3, 2], [1, 2, 2]][n - 1];
const options = (a: string[]) => a.map((x) => <option key={x}>{x}</option>);
const gradeOptions = ["A", "S", "SS", "SSS"].map((grade, index) => (
  <option key={grade} value={grade}>{grade} - {150 + index * 25}</option>
));
function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  const win = getCurrentWindow();
  useEffect(() => {
    const sync = () =>
      win.isMaximized().then(setMaximized).catch(console.error);
    void sync();
    const off = win.onResized(sync);
    return () => {
      void off.then((unlisten) => unlisten());
    };
  }, []);
  const controls = [
    ["最小化", "M2 8h12", () => win.minimize()],
    [
      maximized ? "还原" : "最大化",
      maximized ? "M5 5V2h9v9h-3 M2 5h9v9H2Z" : "M2.5 2.5h11v11h-11Z",
      () => win.toggleMaximize(),
    ],
    ["关闭", "M3 3l10 10M13 3 3 13", () => win.close()],
  ] as const;
  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <img
        width="28"
        height="28"
        aria-hidden="true"
        alt=""
        src={
          new URL("./assets/echo-mark-small.svg?no-inline", import.meta.url)
            .href
        }
      />
      <strong>
        声骸工坊 <span>· Echo Atelier</span>
      </strong>
      <div className="window-controls" data-tauri-drag-region="false">
        {controls.map(([label, path, run]) => (
          <button
            key={label}
            title={label}
            aria-label={label}
            onClick={() => void run().catch(console.error)}
          >
            <svg
              aria-hidden="true"
              width="15"
              height="15"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.35"
              strokeLinejoin="round"
            >
              <path d={path} />
            </svg>
          </button>
        ))}
      </div>
    </header>
  );
}
function App() {
  const [c, setC] = useState<Catalog>(),
    [error, fail] = useState(""),
    [key, changeKey] = useState<Hotkey>();
  const accept = (h: Hotkey) =>
    changeKey((prev) => (prev && prev.revision > h.revision ? prev : h));
  async function load() {
    fail("");
    try {
      const next = await invoke<Catalog>("catalog");
      if (!Object.keys(next.roles).length || !Object.keys(next.sets).length)
        throw Error("角色或套装目录为空");
      accept(next.hotkey);
      setC(next);
    } catch (e) {
      fail(String(e));
    }
  }
  useEffect(() => {
    const off = listen<Hotkey>("hotkey_status", (e) => accept(e.payload));
    void off.then(load).catch((e) => fail(String(e)));
    return () => {
      void off.then((f) => f());
    };
  }, []);
  return (
    <>
      <TitleBar />
      <small className="app-version">v{version.replace(/\.0$/, "")}</small>
      {c && key ? (
        <Desk c={c} reload={load} hotkey={key} accept={accept} />
      ) : (
        <main>
          {error ? (
            <>
              {error} <button onClick={load}>重试</button>
            </>
          ) : (
            "正在载入声骸档案…"
          )}
        </main>
      )}
    </>
  );
}
type Snapshot = {
  previews?: Record<
    string,
    { score?: number; goal?: number; echoes?: (number | null)[] }
  >;
  roleId: number;
  chainUnlockNum?: number;
  snapshotBranch?: string;
  effectiveBranch?: string;
  energyRecommended?: number;
};
function RoleGrid({
  roles,
  p,
  synced,
  current,
  choose,
  change,
  intent,
  locked,
  onLock,
}: {
  roles: Catalog["roles"];
  p: Patch;
  synced: number[];
  current: number | null;
  choose: (id: number) => void;
  locked: number | null;
  onLock: (id: number | null) => void;
  change: (fn: (p: Patch) => void) => void;
  intent: "browse" | "manual" | "lock";
}) {
  const [all, scope] = useState(false),
    [group, filter] = useState("全部"),
    [query, search] = useState(""),
    [cursor, move] = useState(0),
    [element, setElement] = useState("");
  const grid = useRef<HTMLUListElement>(null),
    input = useRef<HTMLInputElement>(null);
  const {
    cards: ids,
    stars,
    family,
  } = visibleRoster(Object.keys(roles).map(Number), synced, locked, p.star);
  const values = rosterOrder(
    roles,
    rolePool(ids, synced, stars, all),
    group,
  ).filter(
    (i) =>
      (!element || roles[i].element === element) &&
      `${roles[i].name} ${roles[i].search} ${family(i).join(" ")}`
        .toLowerCase()
        .includes(query.trim().toLowerCase()),
  );
  useLayoutEffect(() => {
    move(0);
    grid.current?.scrollTo(0, 0);
  }, [query, group, all, element]);
  useEffect(() => {
    if (intent !== "browse" || document.activeElement === input.current)
      grid.current?.children[cursor]?.scrollIntoView({ block: "nearest" });
  }, [cursor, intent]);
  useLayoutEffect(() => {
    if (intent === "browse")
      grid.current
        ?.querySelector('[aria-current="true"]')
        ?.scrollIntoView({ block: "nearest" });
  }, [current, intent, synced]);
  function toggleStar(i: number) {
    change((d) => {
      for (const id of family(i)) delete d.star[id];
      if (!stars[i]) d.star[i] = true;
    });
  }
  const favorites = rosterOrder(
    roles,
    ids.filter((i) => stars[i]),
    "全部",
  );
  return (
    <div className="roster">
      <div className="favorites">
        <h2>收藏</h2>
        <div className="favorite-list">
          {!favorites.length && <p>悬停卡片，点星标收藏</p>}
          {favorites.map((i) => (
            <div key={i} className="favorite">
              <button className={roles[i].name.length > 4 ? "long" : ""} aria-current={current === i} onClick={() => choose(i)}>
                {roles[i].name}
              </button>
              {intent === "browse" && (
                <button
                  aria-pressed={locked === i}
                  aria-label={
                    (locked === i ? "解锁 " : "锁定 ") + roles[i].name
                  }
                  title={locked === i ? "恢复自动推荐" : "锁定评分角色"}
                  onClick={() => onLock(locked === i ? null : i)}
                >
                  <svg
                    width="16"
                    height="16"
                    viewBox="0 0 20 20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.6"
                    strokeLinecap="round"
                  >
                    <rect x="3.5" y="8" width="13" height="10" rx="2.5" />
                    <path
                      d={
                        locked === i
                          ? "M6 8V6a4 4 0 018 0v2"
                          : "M6 8V6a4 4 0 018 0"
                      }
                    />
                    <path d="M10 12v2" />
                  </svg>
                </button>
              )}
              <button className="remove-star" aria-label={"移出收藏 " + roles[i].name}
                title="取消收藏" onClick={() => toggleStar(i)}>
                <svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M3 5h14M7 5V3h6v2M5 5l1 12h8l1-12M8.5 8.5v5M11.5 8.5v5" />
                </svg>
              </button>
            </div>
          ))}
        </div>
        <small className="role-count">当前网格 · {values.length} 位</small>
      </div>
      <div
        className="role-grid"
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || e.keyCode === 229 || !grid.current)
            return;
          if (
            e.target === input.current &&
            e.key === "Enter" &&
            values[cursor]
          ) {
            e.preventDefault();
            choose(values[cursor]);
            return;
          }
          if (
            e.target instanceof HTMLSelectElement ||
            !e.key.startsWith("Arrow")
          )
            return;
          const cols = getComputedStyle(grid.current).gridTemplateColumns.split(
            " ",
          ).length;
          e.preventDefault();
          move(gridMove(cursor, values.length, cols, e.key));
          input.current?.focus();
        }}
      >
        <div className="grid-tools">
          <input
            ref={input}
            aria-label="搜索角色"
            placeholder="姓名、拼音、别名或 ID"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          {intent === "browse" && (
            <select
              aria-label="角色属性"
              value={element}
              onChange={(e) => setElement(e.target.value)}
            >
              <option value="">全部属性</option>
              {options([...new Set(ids.map((i) => roles[i].element))])}
            </select>
          )}
          <div className="segments" aria-label="角色范围">
            {["我的角色", "全部"].map((v, i) => (
              <button
                key={v}
                disabled={!i && !synced.length}
                aria-pressed={!!i === (all || !synced.length)}
                onClick={() => scope(!!i)}
              >
                {v}
              </button>
            ))}
          </div>
        </div>
        <div className="segments versions">
          {groups.map((g) => (
            <button
              key={g}
              aria-pressed={g === group}
              onClick={() => filter(g)}
            >
              {g}
            </button>
          ))}
        </div>
        <ul ref={grid}>
          {values.map((i, n) => {
            const role = roles[i];
            return (
              <li
                key={i}
                className="role-row"
                aria-current={
                  intent === "browse" ? current === i : n === cursor
                }
                data-cursor={n === cursor}
              >
                <button
                  className={role.name.length > 4 ? "name long" : "name"}
                  onClick={() => choose(i)}
                  onFocus={() => move(n)}
                >
                  {role.name}
                </button>
                <button
                  className="star"
                  aria-pressed={!!stars[i]}
                  aria-label={(stars[i] ? "取消收藏 " : "收藏 ") + role.name}
                  onClick={(event) => {
                    event.stopPropagation();
                    toggleStar(i);
                  }}
                >
                  ★
                </button>
              </li>
            );
          })}
          {!values.length && (
            <li className="empty">
              没有匹配角色{" "}
              <button
                onClick={() => {
                  scope(true);
                  search("");
                  setElement("");
                  filter("全部");
                }}
              >
                清空筛选并查看全部
              </button>
            </li>
          )}
        </ul>
      </div>
    </div>
  );
}

type Mode = "live" | "off" | "manual";
function Desk({
  c,
  reload,
  hotkey,
  accept,
}: {
  c: Catalog;
  reload: () => Promise<void>;
  hotkey: Hotkey;
  accept: (h: Hotkey) => void;
}) {
  const { roles, sets, tiers } = c;
  const initial = () => samples.findIndex(([, r, s]) => roles[r] && sets[s]);
  const [p, setP] = useState(c.patch),
    [manualItem, setX] = useState(() =>
      initial() >= 0
        ? sample(initial())
        : {
            ...sample(0),
            role: +Object.keys(roles)[0],
            set: +Object.keys(sets)[0],
          },
    ),
    [page, go] = useState(1),
    [mode, setMode] = useState<Mode>("live"),
    [checking, setChecking] = useState(false),
    [liveStatus, setLiveStatus] = useState(""),
    [result, put] = useState<Result>(),
    [msg, say] = useState(
      [
        c.legacy ? "已使用同源配装，原有自定义数据仍保留在本机" : "",
        c.warning ? "快捷键配置异常，暂用默认组合" : "",
      ]
        .filter(Boolean)
        .join(" · "),
    ),
    [synced, setSynced] = useState<number[]>([]),
    [snapshots, setSnapshots] = useState<Snapshot[]>([]),
    [scoring, setScoring] = useState<number | null>(null),
    [picker, pick] = useState(false),
    [intent, setIntent] = useState<"manual" | "lock">("lock"),
    [requestedLock, lock] = useState<number | null>(null),
    [browseRoleId, browseRole] = useState(manualItem.role),
    [browseSetId, browseSet] = useState(manualItem.set),
    [setQ, findSet] = useState("");
  const roster = visibleRoster(
    Object.keys(roles).map(Number),
    synced,
    requestedLock,
    p.star,
  );
  const lockedRoleId =
    requestedLock === null ? null : roster.resolve(requestedLock);
  const fromGame = useRef(false),
    opened = useRef(false),
    recording = useRef(false),
    dialog = useRef<HTMLDialogElement>(null),
    returnPage = useRef(1),
    returnMode = useRef<Mode>("live"),
    confirmed = useRef({ mode, manualItem, lockedRoleId, p }),
    seq = useRef(0),
    queue = useRef(Promise.resolve()),
    started = useRef(false),
    focus = useRef<HTMLElement | null>(null);
  const auto = mode === "live",
    r = roster.resolve(browseRoleId),
    s = sets[manualItem.set] ? manualItem.set : 27,
    role = roles[r],
    set = sets[browseSetId] ?? sets[27];
  const { setIds, compareRoles } = catalogOrder(roles, sets, p.star, p.pin);
  function change(fn: (d: Patch) => void) {
    setP((old) => {
      const d = structuredClone(old);
      fn(d);
      d.basedOn = c.revision;
      return d;
    });
    say("");
  }
  const item = (v: Partial<Item>) => setX({ ...manualItem, ...v });
  useEffect(() => {
    if (!roles[manualItem.role] || s !== manualItem.set) {
      item({ role: roles[manualItem.role] ? manualItem.role : 1210, set: s });
      return;
    }
    const token = ++seq.current;

    queue.current = queue.current.then(async () => {
      if (token !== seq.current) return;
      try {
        const next = await invoke<Result>("render", {
          item: manualItem,
          patch: p,
          enhance: false,
          visible: mode !== "off",
          auto,
          lockedRoleId,
          save: confirmed.current.p !== p,
          synced,
        });
        confirmed.current = { mode, manualItem, lockedRoleId, p };
        if (token === seq.current) {
          put(next);
          if (!started.current) {
            started.current = true;
            if (p.updates.repo && p.updates.proxies.some((v) => v.enabled))
              void update("refresh");
          }
        }
      } catch (e) {
        if (token === seq.current) {
          say(String(e));
          const old = confirmed.current;
          setMode(old.mode);
          setP(old.p);
          lock(old.lockedRoleId);
          setX(old.manualItem);
        }
      }
    });
  }, [manualItem, p, mode, c, lockedRoleId, synced]);
  useEffect(() => {
    setLiveStatus("");
    if (!auto) return;
    let active = true,
      busy = false;
    const timer = setInterval(async () => {
      if (busy) return;
      busy = true;
      try {
        const text = await invoke<[string, number | null]>("live_status");
        if (active) {
          setLiveStatus(text[0]);
          setScoring(text[1]);
        }
      } catch (e) {
        if (active) say(String(e));
      } finally {
        busy = false;
      }
    }, 750);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [auto, lockedRoleId, c.revision]);
  function close() {
    if (!opened.current) return;
    opened.current = false;
    dialog.current?.close();
    pick(false);
    if (fromGame.current) void invoke("dismiss").catch((e) => say(String(e)));
    else focus.current?.focus();
    fromGame.current = false;
  }
  function toggle(game: boolean, kind: "lock" | "manual" = "lock") {
    if (recording.current) {
      window.dispatchEvent(new Event("cancel-recording"));
      return;
    }
    if (opened.current) {
      close();
      return;
    }
    focus.current = document.activeElement as HTMLElement;
    fromGame.current = game;
    opened.current = true;
    setIntent(kind);
    pick(true);
  }
  useEffect(() => {
    const off = listen<boolean>("picker", (e) => toggle(e.payload));
    return () => {
      void off.then((f) => f());
    };
  }, []);
  useEffect(() => {
    if (picker) {
      dialog.current?.showModal();
      dialog.current?.querySelector("input")?.focus();
    }
  }, [picker]);
  function choose(i: number) {
    if (intent === "manual") item({ role: i, feather: false });
    else lock(i);
    close();
  }
  function branchControl(i: number | null) {
    if (!i) return null;
    const spec = roles[i];
    if (!spec?.branches?.length) return null;
    const snapshot = snapshots.find((z) => z.roleId === i);
    const synced = snapshot?.snapshotBranch;
    const base = synced || spec.panelFallback || spec.branches[0].id;
    const active = p.branches[i] || base;
    const preview = snapshot?.previews?.[active];
    const score = preview?.score;
    const echoes = preview?.echoes
      ?.slice(0, 5)
      .map((n) => (typeof n === "number" ? n.toFixed(2) : "—"));
    const shared = spec.branches.every((b) => !b.echoModal);
    return (
      <div className="branch">
        <div className="line">
          {picker && <strong>{spec.name}</strong>}
          <div className="segments" aria-label="评分模态">
            {spec.branches.map((b) => (
              <button
                key={b.id}
                aria-pressed={active === b.id}
                onClick={() =>
                  change((d) => {
                    if (b.id === base) delete d.branches[i];
                    else d.branches[i] = b.id;
                  })
                }
              >
                {b.name}
                {b.id === synced && <span>已同步</span>}
              </button>
            ))}
          </div>
          <b aria-live="polite">
            综合 {score != null ? score.toFixed(2) : "—"}
          </b>
        </div>
        <div className="branch-info">
          <small>
            {shared ? "单件权重相同" : "单件权重随模态切换"} ·{" "}
            {score != null ? "综合分按模态环境重算" : "同步面板后查看综合分"}
          </small>
          {!shared && !!echoes?.length && (
            <small aria-live="polite">槽位分　{echoes.join("　")}</small>
          )}
        </div>
      </div>
    );
  }
  function unlock() {
    lock(null);
    close();
  }
  function enter() {
    returnPage.current = page;
    returnMode.current = mode;
    setMode("manual");
    go(0);
  }
  const [view, art, idx, hits] = result ?? [
    undefined,
    null,
    { builds: {}, roles: {}, sets: {} } as Index,
    [],
  ];
  const group =
    page === 2
      ? [...(idx.sets[browseSetId] ?? [])].sort((a, b) =>
          compareRoles(idx.builds[a].roleId, idx.builds[b].roleId),
        )
      : (idx.roles[r] ?? []);
  const label = (b: Build) =>
    b.parts
      .map((v, i) => sets[v]?.name + " ×" + shape(b.parts.length)[i])
      .join(" + ");
  const setOpts = (a: number[]) =>
    a.map((i) => (
      <option key={i} value={i}>
        {i} · {sets[i].name}
      </option>
    ));
  const target = (r: number) => (
    <select
      value={p.targets[r] ?? p.target ?? "S"}
      onChange={(e) =>
        change((d) => {
          if (e.target.value !== (d.target || "S")) d.targets[r] = e.target.value;
          else delete d.targets[r];
        })
      }
    >
      {gradeOptions}
    </select>
  );
  function line(i: number, k: string, v: number) {
    const rows = [...manualItem.rows];
    rows[i] = [k, v];
    item({ rows });
  }
  const manual = (
    <>
      <div className="row">
        {samples.map(
          ([name, id, group], i) =>
            roles[id] &&
            sets[group] && (
              <button
                key={name}
                onClick={() => {
                  const next = sample(i);

                  setX(next);
                }}
              >
                {name}
              </button>
            ),
        )}
      </div>
      <div className="line">
        <button aria-label="验算角色" onClick={() => toggle(false, "manual")}>
          {roles[manualItem.role].name} ▾
        </button>
        <select value={s} onChange={(e) => item({ set: +e.target.value })}>
          {setOpts(setIds)}
        </select>
        <select
          value={manualItem.cost}
          onChange={(e) => {
            const cost = +e.target.value;
            const [k, v] = Object.entries(stats[cost])[0];
            item({
              cost,
              rows: [
                [k, v],
                cost === 1
                  ? ["小生命", 22800]
                  : ["小攻击", cost === 3 ? 1000 : 1500],
                ...manualItem.rows.slice(2),
              ],
            });
          }}
        >
          {[1, 3, 4].map((n) => (
            <option key={n} value={n}>
              COST {n}
            </option>
          ))}
        </select>
        目标 {target(manualItem.role)}
      </div>
      {manualItem.role === 1109 && (
        <label>
          <input
            type="checkbox"
            checked={manualItem.feather}
            onChange={() => item({ feather: !manualItem.feather })}
          />
          按羽落五件预览
        </label>
      )}
      {manualItem.rows.map(([k, v], i) => {
        const keys =
          i === 0
            ? Object.keys(stats[manualItem.cost])
            : i === 1
              ? [k]
              : Object.keys(tiers).filter(
                  (n) =>
                    n === k ||
                    !manualItem.rows.slice(2).some(([key]) => key === n),
                );
        const row = view?.card?.rows[i];
        return (
          <div key={i} className={"stat " + row?.class}>
            <small>
              {i < 2 ? "主" : "副"} {i < 2 ? i + 1 : i - 1}
            </small>
            <select
              disabled={i === 1}
              value={k}
              onChange={(e) => {
                const name = e.target.value;
                line(
                  i,
                  name,
                  i === 0 ? stats[manualItem.cost][name] : tiers[name][0],
                );
              }}
            >
              {options(keys)}
            </select>
            {i < 2 ? (
              <label>
                <input
                  type="number"
                  min="0"
                  step="0.1"
                  value={v / 10}
                  onChange={(e) => line(i, k, Math.round(+e.target.value * 10))}
                />
                {k.startsWith("小") ? "" : "%"}
              </label>
            ) : (
              <select value={v} onChange={(e) => line(i, k, +e.target.value)}>
                {tiers[k].map((t) => (
                  <option key={t} value={t}>
                    {t / 10}
                    {k.startsWith("小") ? "" : "%"}
                  </option>
                ))}
              </select>
            )}
            <b>
              {row?.score}
              {row?.current && (
                <small style={{ display: "block", color: "#abbccd" }}>
                  ({row.current})
                </small>
              )}
            </b>
            {i > 1 && (
              <button
                onClick={() =>
                  item({ rows: manualItem.rows.filter((_, j) => i !== j) })
                }
              >
                −
              </button>
            )}
          </div>
        );
      })}
      {manualItem.rows.length < 7 && (
        <button
          onClick={() => {
            const name = Object.keys(tiers).find(
              (n) => !manualItem.rows.slice(2).some(([k]) => k === n),
            )!;
            line(manualItem.rows.length, name, tiers[name][0]);
          }}
        >
          ＋ 添加副词条
        </button>
      )}
      <h3>适用方案</h3>
      {!hits.length && <p>没有匹配方案</p>}
      {hits.map(([i, id, score]) => (
        <button
          className="line wide"
          key={id}
          onClick={() => item({ role: i, feather: false })}
        >
          {roles[i].name} · {idx.builds[id].scenario} · {label(idx.builds[id])}
          <b>{score}</b>
        </button>
      ))}
    </>
  );
  const builds = (
    <>
      <h2>
        {page === 2 ? "适用角色" : "推荐配装"}　<small>{group.length}</small>
      </h2>
      {!group.length && <p>当前规则暂无推荐{page === 2 ? "角色" : "配装"}</p>}
      {group.map((id) => {
        const b = idx.builds[id];
        return (
          <article key={id}>
            <div className="line">
              <strong>
                {b.alternative ? "备选" : "主推"} · {b.scenario || "通用"}
              </strong>
              <span>{label(b)}</span>
              {page === 2 && (
                <button
                  onClick={() => {
                    browseRole(b.roleId);
                    go(1);
                  }}
                >
                  查看 {roles[b.roleId].name} ›
                </button>
              )}
            </div>
            {page === 1 &&
              b.parts.map((part, n) => (
                <div key={n}>
                  <button
                    className="link"
                    onClick={() => {
                      browseSet(part);
                      findSet("");
                      go(2);
                    }}
                  >
                    查看套装 · {sets[part].name} ›
                  </button>
                  {Object.entries(sets[part].effects).map(([count, v]) => (
                    <p key={count}>
                      {count} 件　{v}
                    </p>
                  ))}
                </div>
              ))}
          </article>
        );
      })}
    </>
  );
  const snapshot = snapshots.find((z) => z.roleId === r);
  const serviceGoal = p.branches[r]
    ? snapshot?.previews?.[p.branches[r]]?.goal
    : snapshot?.energyRecommended;
  const goal =
    p.energy[r] ??
    (serviceGoal
      ? Math.round(serviceGoal * 100)
      : (role.energyRules?.find(
          (rule) => rule.chainMin <= (snapshot?.chainUnlockNum ?? 0),
        )?.bp ?? role.energyRecommendedBp));
  const rolesPage = (
    <div className="split roster-page">
      <aside>
        <RoleGrid
          locked={lockedRoleId}
          onLock={lock}
          roles={roles}
          p={p}
          change={change}
          synced={synced}
          current={r}
          choose={browseRole}
          intent="browse"
        />
      </aside>
      <section>
        <div className="line">
          <h1>{role.name}</h1>
          <small>{role.element}</small>
          <span className="spacer" />
        </div>
        {!picker && branchControl(r)}
        <div className="goals">
          <div className="line">评分目标 {target(r)}</div>
          <div className="line">
            <label>
              共鸣效率{" "}
              <input
                key={`${r}:${goal}:${p.energy[r]}`}
                type="number"
                min="0"
                step="0.01"
                placeholder="—"
                defaultValue={goal ? goal / 100 : ""}
                onBlur={(e) => {
                  const v = e.target.value;
                  if (v === e.target.defaultValue) return;
                  if (!e.target.checkValidity()) {
                    e.target.value = e.target.defaultValue;
                    return;
                  }
                  change((d) => {
                    if (!+v) {
                      delete d.energy[r];
                      e.target.value = e.target.defaultValue;
                    } else d.energy[r] = Math.round(+v * 100);
                  });
                }}
              />{" "}
              %{" "}
            </label>
            <small>{p.energy[r] ? "自定目标" : goal ? (serviceGoal ? "小维推荐" : role.energySource || "小维推荐") : "—"}</small>
            <button
              disabled={!p.energy[r]}
              onClick={() => change((d) => delete d.energy[r])}
            >
              恢复默认
            </button>
          </div>
        </div>
        {builds}
      </section>
    </div>
  );
  useLayoutEffect(() => {
    if (page === 2)
      document
        .querySelector('.set[aria-current="true"]')
        ?.scrollIntoView({ block: "center" });
  }, [page, browseSetId]);
  const setsPage = (
    <div className="split">
      <aside>
        <h2>套装</h2>
        <input
          placeholder="搜索套装"
          value={setQ}
          onChange={(e) => findSet(e.target.value)}
        />
        <ul>
          {setIds
            .filter((i) => `${i} ${sets[i].name}`.includes(setQ.trim()))
            .map((i) => (
              <li key={i}>
                <button
                  aria-current={i === browseSetId}
                  className="set"
                  onClick={() => browseSet(i)}
                >
                  {i}　{sets[i].name}
                </button>
              </li>
            ))}
        </ul>
      </aside>
      <section>
        <h1>{set.name}</h1>
        <small>{set.boundOnly ? "专属 · 仅核心绑定" : "通用 · 允许搭档"}</small>
        {Object.entries(set.effects).map(([k, v]) => (
          <p key={k}>
            {k} 件　{v}
          </p>
        ))}
        {builds}
      </section>
    </div>
  );
  async function update(cmd: string, previous = false) {
    if (
      checking ||
      (cmd === "rollback" &&
        !confirm(`确认回滚至${previous ? "上一可信版" : "内置基线"}？`))
    )
      return;
    try {
      setChecking(true);
      await queue.current;
      say(cmd === "refresh" ? "正在检查…" : "正在回滚…");
      const note = await invoke<string>(cmd, { sources: p.updates, previous });
      await reload();
      say(note || "已回滚内置数据");
    } catch (e) {
      say(String(e));
    } finally {
      setChecking(false);
    }
  }
  const settings = (
    <>
      <h1>设置与更新</h1>
      <Recorder status={hotkey} accept={accept} recording={recording} />
      <section>
        <h2>显示与目标</h2>
        <div className="row">
          默认目标
          <select
            value={p.target || "S"}
            onChange={(e) => change((d) => (d.target = e.target.value))}
          >
            {gradeOptions}
          </select>
          字号 {p.zoom ?? 100}%
          <input
            type="range"
            min="80"
            max="160"
            value={p.zoom ?? 100}
            onChange={(e) => change((d) => (d.zoom = +e.target.value))}
          />
        </div>
        {p.offsets.map((pair, i) => (
          <p key={i}>
            {i ? "强化" : "装配"}偏移{" "}
            {pair.map((v, j) => (
              <label key={j}>
                {j ? " Y " : " X "}
                <input
                  type="number"
                  key={v}
                  defaultValue={v}
                  min={-2000}
                  max={2000}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") e.currentTarget.blur();
                  }}
                  onBlur={(e) => {
                    const el = e.target;
                    if (!el.value || !el.checkValidity()) {
                      el.value = String(v);
                      say("偏移应为 −2000 到 2000 的整数");
                    } else if (+el.value !== v)
                      change((d) => (d.offsets[i][j] = +el.value));
                  }}
                />
              </label>
            ))}
          </p>
        ))}
      </section>
      <section>
        <h2>
          小维同源模板 · 数据版本 r{c.revision} ·{" "}
          {c.revision === c.builtin ? "内置基线" : "Ed25519 已验签"}
        </h2>
        {!p.updates.repo && <p>当前离线 · 未配置更新仓库</p>}
        <details>
          <summary>高级来源</summary>
          <div className="row">
            <input
              aria-label="GitHub 仓库"
              placeholder="owner/repo"
              value={p.updates.repo}
              onChange={(e) =>
                change((d) => (d.updates.repo = e.target.value.trim()))
              }
            />
            <input
              aria-label="分支或标签"
              placeholder="分支或标签"
              value={p.updates.branch}
              onChange={(e) =>
                change((d) => (d.updates.branch = e.target.value.trim()))
              }
            />
          </div>
          <p>按顺序检查所有启用来源，选择最高可信版本。仓库留空时离线使用。</p>
          {p.updates.proxies.map(({ enabled, template }, i) => (
            <div key={i} className="row proxy">
              <input
                aria-label="启用来源"
                type="checkbox"
                checked={enabled}
                onChange={(e) =>
                  change(
                    (d) => (d.updates.proxies[i].enabled = e.target.checked),
                  )
                }
              />
              <input
                aria-label="代理模板"
                placeholder="https://proxy.example/{url}"
                value={template}
                onChange={(e) =>
                  change(
                    (d) =>
                      (d.updates.proxies[i].template = e.target.value.trim()),
                  )
                }
              />
              {[-1, 1].map((n) => (
                <button
                  key={n}
                  disabled={!p.updates.proxies[i + n]}
                  onClick={() =>
                    change((d) => {
                      const a = d.updates.proxies;
                      a.splice(i + n, 0, ...a.splice(i, 1));
                    })
                  }
                >
                  {n < 0 ? "上移" : "下移"}
                </button>
              ))}
              <button
                onClick={() => change((d) => d.updates.proxies.splice(i, 1))}
              >
                删除
              </button>
            </div>
          ))}
          <button
            disabled={p.updates.proxies.length >= 10}
            onClick={() =>
              change((d) =>
                d.updates.proxies.push({ enabled: true, template: "" }),
              )
            }
          >
            添加来源
          </button>
        </details>
        <button
          disabled={checking || !p.updates.repo}
          onClick={() => update("refresh")}
        >
          检查更新
        </button>
        <button disabled={checking} onClick={() => update("rollback", true)}>
          上一可信版
        </button>
        <button disabled={checking} onClick={() => update("rollback")}>
          回滚内置基线
        </button>
      </section>
    </>
  );
  const manualPage = (
    <>
      <div className="line">
        <button onClick={() => navigate(returnPage.current)}>‹ 返回</button>
        <h1>手工验算</h1>
        {lockedRoleId && <button onClick={unlock}>解锁</button>}
      </div>
      <p className="warn">手工样本会显示在游戏中，不会随画面更新。</p>
      <div className="manual">
        <section>{manual}</section>
        <section>
          <h2>样本预览</h2>
          {art ? <Art a={art} /> : <p>{view ? "词条待确认" : "计算中…"}</p>}
        </section>
      </div>
    </>
  );
  function navigate(i: number) {
    if (mode === "manual") setMode(returnMode.current);
    go(i);
  }
  const pages = ["手工验算", "角色", "套装", "设置与更新", "面板同步"];
  return (
    <>
      <nav>
        {[1, 2, 4, 3].map((i) => (
          <button
            key={i}
            aria-current={page === i ? "page" : undefined}
            onClick={() => navigate(i)}
          >
            <span>{pages[i]}</span>
          </button>
        ))}
        <div className="live">
          <button
            className="manual-entry"
            onClick={() => (page ? enter() : navigate(returnPage.current))}
          >
            {page ? "手工验算 ↗" : "退出验算"}
          </button>
          <button
            role="switch"
            aria-checked={auto}
            title={
              auto
                ? liveStatus || "仅鸣潮前台时按需识别，切窗自动休眠"
                : "开启实时识别"
            }
            onClick={() => {
              if (!page) go(returnPage.current);
              setMode(auto ? "off" : "live");
            }}
          >
            实时识别 <i />
          </button>
          <div className={lockedRoleId ? "lock-badge" : "auto-badge"}>
            <button
              title={`快速选角 · ${shortcut(hotkey.binding)}`}
              onClick={() => toggle(false)}
            >
              {lockedRoleId
                ? `已锁 · ${roles[lockedRoleId].name}`
                : "自动推荐 ▾"}
            </button>
            {lockedRoleId && (
              <button aria-label="恢复自动推荐" onClick={unlock}>
                ×
              </button>
            )}
          </div>
        </div>
      </nav>
      <main className={page === 1 || page === 2 ? "browser" : ""}>
        {msg && (
          <button role="status" className="notice" onClick={() => say("")}>
            {msg} ×
          </button>
        )}
        {["conflict", "error"].includes(hotkey.state) && (
          <button className="notice conflict" onClick={() => navigate(3)}>
            {shortcut(hotkey.binding)}{" "}
            {hotkey.state === "conflict" ? "已被占用" : "注册失败"}
            ，请修改快捷键
          </button>
        )}
        {[manualPage, rolesPage, setsPage, settings][page]}
        <Panel
          onSync={setSynced}
          onSnapshots={setSnapshots}
          compareRoles={compareRoles}
          page={page}
          manual={mode === "manual" ? manualItem : null}
          off={mode === "off"}
          context={`${manualItem.role}:${lockedRoleId}:${JSON.stringify(p.branches)}:${JSON.stringify(p.energy)}`}
          live={liveStatus}
          revision={c.revision}
          select={(i) => {
            if (roles[i]) {
              item({ role: i, feather: false });
              enter();
            } else say("当前规则暂无该角色");
          }}
        />
      </main>
      {picker && (
        <dialog
          ref={dialog}
          aria-label="快速选角"
          onCancel={(e) => {
            e.preventDefault();
            close();
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) {
              if (e.key === "Escape") e.preventDefault();
              return;
            }
            if (e.key === "Tab") {
              const controls = Array.from(
                e.currentTarget.querySelectorAll<HTMLElement>(
                  "button:enabled,input",
                ),
              );
              const first = controls[0],
                last = controls[controls.length - 1];
              if (e.shiftKey && document.activeElement === first) {
                e.preventDefault();
                last.focus();
              } else if (!e.shiftKey && document.activeElement === last) {
                e.preventDefault();
                first.focus();
              }
            }
            if (e.key === "Escape") {
              e.preventDefault();
              close();
              return;
            }
          }}
        >
          <div className="line">
            <h2>{intent === "manual" ? "验算角色" : "快速选角"}</h2>
            <span className="spacer" />
            {intent === "lock" &&
              (lockedRoleId ? (
                <button className="primary" onClick={unlock}>
                  解锁 · 恢复自动（已锁：{roles[lockedRoleId].name}）
                </button>
              ) : (
                <small className="auto-badge">当前：自动推荐</small>
              ))}
            <button onClick={close}>Esc</button>
          </div>
          {intent === "lock" && branchControl(lockedRoleId ?? scoring)}
          <RoleGrid
            locked={lockedRoleId}
            onLock={lock}
            roles={roles}
            p={p}
            change={change}
            synced={synced}
            current={lockedRoleId}
            choose={choose}
            intent={intent}
          />
          <small>
            方向键移动　 Enter{" "}
            {intent === "manual" ? "选择样本角色" : "选择并锁定"}　 Esc 取消
          </small>
        </dialog>
      )}
    </>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
