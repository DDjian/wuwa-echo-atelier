import gzip
import json
import os
import zlib
from functools import lru_cache

from fastapi import HTTPException

LIMIT = 8 << 20
PANEL = {
    "生命",
    "生命值",
    "攻击",
    "攻击力",
    "防御",
    "防御力",
    "暴击",
    "暴击率",
    "暴击伤害",
    "暴伤",
    "共鸣效率",
}


def fields(obj, names):
    return {
        k: v
        for k in names.split()
        if type(v := obj.get(k)) in (str, int, float, bool) and len(str(v)) <= 80
    }


def props(rows, panel=False):
    if rows is None:
        return None
    return [
        fields(p, "attributeName attributeValue")
        for p in rows
        if not panel or p.get("attributeName") in PANEL
    ]


def echo(e):
    if not e:
        return None
    return {
        **fields(e, "cost level quality"),
        **fields(e.get("phantomProp") or {}, "name"),
        "set": fields(e.get("fetterDetail") or {}, "groupId name"),
        "main": props(e.get("mainProps")),
        "sub": props(e.get("subProps")),
    }


def extract(rows, role_id):
    roles = []
    for row in rows:
        role = fields(
            row["role"], "roleId roleName level breach chainUnlockNum attributeId"
        )
        role.update(fields(row, "level activeBranchId"))
        chains = row.get("chainList")
        if (
            "chainUnlockNum" not in role
            and isinstance(chains, list)
            and chains
            and all(type(c.get("unlocked")) is bool for c in chains)
        ):
            role["chainUnlockNum"] = sum(c["unlocked"] for c in chains)
        if type(role.get("roleId")) is not int:
            raise ValueError()
        if role_id is None:
            roles.append(role)
        elif role["roleId"] == role_id:
            w = row.get("weaponData") or {}
            slots = (row.get("phantomData") or {}).get("equipPhantomList") or []
            return {
                **role,
                "weapon": {
                    **fields(w, "level breach resonLevel"),
                    **fields(w.get("weapon") or {}, "weaponId weaponName"),
                    "main": props(w.get("mainPropList")),
                },
                "panel": props(row.get("roleAttributeList"), True),
                "slots": [echo(e) for e in (slots + [None] * 5)[:5]],
            }
    if role_id is not None:
        raise HTTPException(404)
    return {"roles": roles}


@lru_cache(maxsize=4)
def _read(path, mtime, inode, size, compressed):
    with path.open("rb") as file:
        stat = os.fstat(file.fileno())
        if (stat.st_mtime_ns, stat.st_ino, stat.st_size) != (mtime, inode, size):
            raise HTTPException(409)
        raw = (gzip.GzipFile(fileobj=file) if compressed else file).read(LIMIT + 1)
        if len(raw) > LIMIT:
            raise ValueError()
        return json.loads(raw, parse_constant=lambda _: None)


def snapshot(root, uid, role_id, swap=None, branch=None, expected=None):
    for fallback, name in enumerate(("rawData.json.gz", "rawData.json")):
        try:
            path = root / uid / name
            stat = path.stat()
            if stat.st_size > LIMIT:
                continue
            rows = _read(
                path, stat.st_mtime_ns, stat.st_ino, stat.st_size, not fallback
            )
            if isinstance(rows, list):
                result = dict(
                    extract(rows, role_id),
                    snapshotMtime=stat.st_mtime_ns // 1_000_000,
                    fallback=bool(fallback),
                )
                if role_id is not None:
                    from .scoring import cached, simulate

                    row = next(r for r in rows if r["role"]["roleId"] == role_id)
                    from .branches import prepare_detail

                    if expected is not None and expected != result["snapshotMtime"]:
                        raise HTTPException(409)
                    if swap is not None:
                        swap = swap.copy()
                        branch = swap.pop("branch", None)
                    row, meta = prepare_detail(row, branch)
                    result.update(meta)
                    old = cached(
                        str(path),
                        stat.st_mtime_ns,
                        role_id,
                        json.dumps(row, ensure_ascii=False),
                        branch,
                    )
                    if swap is not None:
                        result = dict(
                            simulate(row, swap, old, result["snapshotMtime"]),
                            roleId=role_id,
                            **meta,
                        )
                    else:
                        result["template"] = old[3] if old and len(old) > 3 else None
                        result["echoScores"] = old[2] if old else None
                        result["panelScore"] = old[0] if old else None
                current = path.stat()
                if (
                    current.st_mtime_ns != stat.st_mtime_ns
                    or current.st_ino != stat.st_ino
                ):
                    raise HTTPException(409)
                return result
        except (
            ValueError,
            OSError,
            EOFError,
            TypeError,
            KeyError,
            AttributeError,
            RecursionError,
            zlib.error,
        ):
            continue
    raise HTTPException(503, "快照不可用，请刷新面板")
