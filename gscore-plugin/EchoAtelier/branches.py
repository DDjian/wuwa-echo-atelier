"""Only canonical role-qualified branch names cross the wire."""

from copy import deepcopy
from fastapi import HTTPException

OPTIONS = {
    1109: ("霜渐", "声骸"),
    1213: ("恒谐", "震谐"),
    1210: ("震谐", "聚爆"),
    1211: ("聚爆", "集谐"),
    1311: ("同奏", "电磁"),
    1509: ("震谐", "集谐"),
}


def prepare_detail(raw, branch: str | None):
    row = deepcopy(raw)
    rid = row["role"]["roleId"]
    names = OPTIONS.get(rid, ())
    options = {f"{rid}:{name}": name for name in names}
    if branch is not None and (not isinstance(branch, str) or branch not in options):
        raise HTTPException(422)
    runtime = {
        key: b["branchId"]
        for b in row.get("skillBranchList") or []
        for key, name in options.items()
        if name in b["branchName"] and b["branchId"]
    }
    original = next(
        (k for k, v in runtime.items() if v == row.get("activeBranchId")), None
    )
    effective = (
        branch
        or original
        or next(iter(reversed(options) if rid == 1109 else options), None)
    )
    if branch:
        if branch not in runtime:
            runtime = {k: i for i, k in enumerate(options, 1)}
            row["skillBranchList"] = [
                dict(
                    branchId=runtime[k],
                    branchName="共鸣模态·" + name,
                    activePic="",
                    desc="",
                    pic="",
                    skillIcon="",
                )
                for k, name in options.items()
            ]
        row["activeBranchId"] = runtime[branch]
    return row, dict(
        supportedBranches=list(options),
        snapshotBranch=original,
        effectiveBranch=effective,
        branchSource="manual" if branch else "snapshot" if original else "default",
        echoModal={"1109:声骸": "phantom", "1109:霜渐": "frost"}.get(effective, ""),
    )
