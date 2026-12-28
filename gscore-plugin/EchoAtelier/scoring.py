"""Read only the host's already loaded calculation modules. No refresh or upload."""

import sys
import threading
from copy import deepcopy
from functools import lru_cache
from fastapi import HTTPException


def context():
    return next(
        (
            m
            for n, m in sys.modules.copy().items()
            if n.endswith("XutheringWavesUID.utils.expression_ctx")
            and hasattr(m, "_builtin_panel")
        ),
        None,
    )


_init_lock = threading.Lock()


def ensure_registered(ctx):
    register = sys.modules.get(ctx.__package__ + ".map.damage.register")
    if register is None or ctx.ScoreDetailRegister._id_cls_map:
        return
    with _init_lock:
        if ctx.ScoreDetailRegister._id_cls_map or not getattr(
            register, "ID_MAPPING", None
        ):
            return
        from importlib import import_module

        registry = import_module(ctx.__package__ + ".damage.abstract")
        for name, func in [
            ("WavesWeaponRegister", register.register_weapon),
            ("WavesEchoRegister", register.register_echo),
            ("ScoreDetailRegister", register.register_score),
            ("WavesCharRegister", register.register_char),
        ]:
            if not getattr(registry, name)._id_cls_map:
                func()


def recommendation(ctx, detail):
    rid = str(detail.role.roleId)
    package = ctx.__package__
    register = sys.modules.get(package + ".map.damage.register")
    key = getattr(register, "ID_MAPPING", {}).get(rid, rid)
    mod = sys.modules.get(package + ".map.waves_build.damage_" + key)
    hp = (
        getattr(mod, f"_pick_{key}_hyper", None)
        or getattr(mod, f"_{key}_hyper", None)
        or getattr(mod, f"_{key}_HYPER", None)
    )
    if callable(hp):
        hp = hp(detail)
    return hp.resolved_anchors()[1] if hp else None


def calculate(row):
    ctx = context()
    if not ctx:
        return None
    ensure_registered(ctx)
    detail = ctx.RoleDetailData(**deepcopy(row))
    calc, _ = ctx._builtin_panel(detail)
    try:
        goal = recommendation(ctx, detail)
    except Exception:
        goal = None
    try:
        report = ctx.overall_report(calc, detail)
    except Exception:
        report = None
    stats = [
        float(str(calc.role_card[k]).rstrip("%"))
        for k in ("暴击", "暴击伤害", "共鸣效率")
    ]
    energy = stats[2]
    panel = None
    if report or goal:
        score = round(report.score, 2) if report else None
        panel = dict(
            score=score,
            maxScore=150,
            grade=sys.modules[ctx.__package__ + ".score"]
            .get_panel_score_grade(report.score)
            .upper()
            if report
            else None,
            improveDirs=list(report.improve_dirs) if report else [],
            mainAdvice=list(report.main_advice) if report else [],
            energyCurrent=energy,
            energyRecommended=goal,
            energyMet=energy >= goal if goal else None,
            energyGap=round(max(0, goal - energy), 2) if goal else None,
        )

    def single(e):
        if not e:
            return None
        value, _ = ctx.calc_phantom_score(
            detail.role.roleId, e.get_props(), e.cost, calc.calc_temp
        )
        return round(min(50, value), 2)

    return (
        panel,
        stats,
        [single(e) for e in detail.phantomData.equipPhantomList],
        calc.calc_temp["name"] if "name" in calc.calc_temp else None,
    )


@lru_cache(maxsize=128)
def cached(path, mtime, role_id, source, branch=None):
    import json

    row = json.loads(source)
    try:
        return calculate(row)
    except Exception:
        return None


def base(name):
    return name.strip().removeprefix("异相").lstrip("·").strip()


def candidate(args):
    if not isinstance(args, dict) or set(args) != {
        "name",
        "cost",
        "set",
        "level",
        "rows",
        "snapshotMtime",
    }:
        raise HTTPException(400)
    name = args["name"]
    cost = args["cost"]
    rows = args["rows"]
    group = args["set"]
    level = args["level"]
    if (
        not isinstance(name, str)
        or not 0 < len(base(name)) <= 48
        or any(
            type(args[k]) is not int for k in ("cost", "level", "set", "snapshotMtime")
        )
        or cost not in (1, 3, 4)
        or not 0 < group < 65536
        or not 0 <= level <= 25
        or not isinstance(rows, list)
        or not 2 <= len(rows) <= 7
    ):
        raise HTTPException(400)
    names = {
        "技能伤害": "共鸣技能伤害加成",
        "解放伤害": "共鸣解放伤害加成",
        "治疗效果": "治疗效果加成",
    }
    props = []
    for pair in rows:
        if not isinstance(pair, list) or len(pair) != 2:
            raise HTTPException(400)
        k, n = pair
        if (
            not isinstance(k, str)
            or k
            not in "生命 攻击 防御 小攻击 小生命 小防御 暴击 暴击伤害 共鸣效率 技能伤害 解放伤害 普攻伤害 重击伤害 热熔伤害 衍射伤害 导电伤害 气动伤害 冷凝伤害 湮灭伤害 治疗效果".split()
            or type(n) is not int
            or not 0 < n <= 100000
        ):
            raise HTTPException(400)
        label = names.get(
            k,
            k + "加成"
            if k.endswith("伤害") and k != "暴击伤害"
            else k.removeprefix("小"),
        )
        props.append(
            dict(
                attributeName=label,
                attributeValue=str(n // 10) if k.startswith("小") else f"{n / 10:.1f}%",
            )
        )
    return dict(
        cost=cost,
        quality=5,
        level=level,
        phantomProp=dict(
            name=name,
            phantomId=0,
            phantomPropId=0,
            quality=5,
            cost=cost,
            iconUrl="",
            skillDescription=None,
        ),
        fetterDetail=dict(groupId=group),
        mainProps=props[:2],
        subProps=props[2:],
    )


def simulate(row, args, old, mtime):
    new = candidate(args)
    if mtime != args["snapshotMtime"]:
        raise HTTPException(409)
    if not old:
        raise HTTPException(503)
    slots = row["phantomData"]["equipPhantomList"]
    eligible = [i for i, e in enumerate(slots) if e and e["cost"] == new["cost"]]
    if not eligible:
        return dict(
            snapshotMtime=mtime,
            mode="none",
            matchMode=None,
            replacedSlot=None,
            replacedName=None,
            testedSlots=0,
        )
    before, stats, scores = old[:3]
    same = [
        i
        for i in eligible
        if base(slots[i]["phantomProp"]["name"]) == base(args["name"])
    ]
    options = same[:1] or eligible
    if not same or slots[same[0]]["fetterDetail"]["groupId"] != args["set"]:
        ctx = context()
        catalog = sys.modules.get(ctx.__package__ + ".ascension.echo") if ctx else None
        entry = next(
            (
                e
                for e in getattr(catalog, "echo_id_data", {}).values()
                if base(e["name"]) == base(args["name"])
                and str(args["set"]) in e["group"]
            ),
            None,
        )
        if not entry:
            raise HTTPException(422)
        eid = int(entry["id"])
        new["phantomProp"].update(
            phantomId=eid, phantomPropId=eid * 10 + 5, name=entry["name"]
        )
        new["fetterDetail"]["name"] = entry["group"][str(args["set"])]["name"]
    else:
        new["phantomProp"] = deepcopy(slots[same[0]]["phantomProp"])
    trials = []
    for i in options:
        trial = deepcopy(row)
        equipped = trial["phantomData"]["equipPhantomList"]
        piece = deepcopy(new)
        if piece["fetterDetail"]["groupId"] == equipped[i]["fetterDetail"]["groupId"]:
            piece["fetterDetail"] = equipped[i]["fetterDetail"]
        equipped[i] = piece
        result = calculate(trial)
        if not result or scores[i] is None or result[2][i] is None:
            raise HTTPException(503)
        after, current, updated = result[:3]
        trials.append(
            _result(
                mtime,
                i,
                slots[i]["phantomProp"]["name"],
                before,
                after,
                stats,
                current,
                scores[i],
                updated[i],
            )
        )
        trials[-1].update(
            oldTemplate=old[3] if len(old) > 3 else None,
            newTemplate=result[3] if len(result) > 3 else None,
        )
        trials[-1]["totalEchoDelta"] = round(
            sum(filter(None, updated)) - sum(filter(None, scores)), 2
        )
    winner = max(
        trials,
        key=lambda t: (
            t["mode"] == "panel",
            t["panelDelta"],
            t["totalEchoDelta"],
            t["echoDelta"],
        ),
    )
    return dict(
        winner,
        matchMode="same_name" if same else "dynamic_cost",
        testedSlots=len(trials),
    )


def _result(mtime, i, name, before, after, stats, current, score, updated):
    before = before or {}
    after = after or {}
    a, b = before.get("score"), after.get("score")
    panel = a is not None and b is not None
    crit, dmg, energy = [round(y - x, 2) for x, y in zip(stats, current)]
    return dict(
        snapshotMtime=mtime,
        mode="panel" if panel else "echo",
        replacedSlot=i + 1,
        replacedName=name,
        oldPanelScore=a,
        newPanelScore=b,
        panelDelta=round(b - a, 2) if panel else None,
        oldGrade=before.get("grade"),
        newGrade=after.get("grade"),
        critDelta=crit,
        critDmgDelta=dmg,
        energyDelta=energy,
        oldEnergyMet=before.get("energyMet"),
        newEnergyMet=after.get("energyMet"),
        oldEchoScore=score,
        newEchoScore=updated,
        echoDelta=round(updated - score, 2),
    )
