export function catalogOrder(
  roles: Record<number, { releaseOrder: number }>,
  sets: Record<number, unknown>,
  star: Record<number, boolean>,
  pin: Record<number, boolean> = {},
) {
  const compareRoles = (a: number, b: number) =>
    Number(!!pin[b]) - Number(!!pin[a]) ||
    Number(!!star[b]) - Number(!!star[a]) ||
    (roles[b]?.releaseOrder ?? 0) - (roles[a]?.releaseOrder ?? 0) ||
    a - b;
  return {
    compareRoles,
    ids: Object.keys(roles).map(Number).sort(compareRoles),
    setIds: Object.keys(sets)
      .map(Number)
      .sort((a, b) => b - a),
  };
}

export function rolePool(
  ids: number[],
  synced: number[],
  star: Record<number, boolean>,
  all: boolean,
) {
  if (all || !synced.length) return ids;
  const owned = new Set(synced);
  return ids.filter((i) => owned.has(i) || star[i]);
}
export const groups = ["全部", "4.0", "3.0", "2.0", "1.0", "常驻", "4星"];
export function upcoming(date?: string | null) {
  return !!date && date > new Date().toLocaleDateString("sv-SE");
}
export function rosterOrder(
  roles: Record<
    number,
    { releaseOrder: number; releasedOn?: string | null; group: string }
  >,
  ids: number[],
  group: string,
) {
  return ids
    .filter((i) => group === "全部" || roles[i].group === group)
    .sort(
      (a, b) =>
        Number(upcoming(roles[a].releasedOn)) -
          Number(upcoming(roles[b].releasedOn)) ||
        Number(!roles[a].group) - Number(!roles[b].group) ||
        roles[b].releaseOrder - roles[a].releaseOrder ||
        a - b,
    );
}
export function gridMove(
  index: number,
  count: number,
  columns: number,
  key: string,
) {
  const delta: Record<string, number> = {
    ArrowUp: -columns,
    ArrowDown: columns,
    ArrowLeft: -1,
    ArrowRight: 1,
  };
  return Math.max(0, Math.min(count - 1, index + (delta[key] ?? 0)));
}

// Collapse only the four known Rover pairs. Never merge unrelated names or
// substitute display IDs in persisted preferences and snapshot requests.
const rovers = [
  [1501, 1502],
  [1604, 1605],
  [1406, 1408],
  [1309, 1310],
];
export function visibleRoster(
  ids: number[],
  synced: number[],
  locked: number | null,
  star: Record<number, boolean>,
) {
  const representative = new Map<number, number>();
  const members = new Map<number, number[]>();
  for (const pair of rovers) {
    const present = pair.filter((i) => ids.includes(i));
    if (!present.length) continue;
    const id =
      present.find((i) => synced.includes(i)) ??
      present.find((i) => i === locked) ??
      present.find((i) => star[i]) ??
      present[0];
    for (const i of present) representative.set(i, id);
    members.set(id, present);
  }
  const resolve = (i: number) => representative.get(i) ?? i;
  const family = (i: number) => members.get(resolve(i)) ?? [i];
  const cards = ids.filter((i) => resolve(i) === i);
  const stars = Object.fromEntries(
    cards.map((i) => [i, family(i).some((k) => star[k])]),
  );
  return { cards, stars, resolve, family };
}
