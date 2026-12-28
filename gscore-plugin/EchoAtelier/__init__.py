import json
import re
import sys
from threading import BoundedSemaphore

from fastapi import APIRouter, HTTPException, Request
from fastapi.responses import JSONResponse
from starlette.concurrency import run_in_threadpool

from .auth import Grants
from .snapshot import snapshot

PREFIX = "/echo-atelier/v1"


def install(app, directory, players, cfg):
    if cfg.get("enabled") is not True or getattr(app.state, "echo_atelier", None):
        return None
    grants = Grants(directory / "devices.sqlite", cfg)
    gate = BoundedSemaphore(cfg.get("concurrency", 4))
    router = APIRouter(prefix=PREFIX, include_in_schema=False)

    async def dispatch(request: Request, role_id=None):
        headers = {"Cache-Control": "private, no-store"}
        if not gate.acquire(False):
            return JSONResponse({}, 429, headers)
        try:
            ip = request.client.host if request.client else "local"
            grants.limit(("ip", ip), cfg.get("source_rpm", 600))
            query = request.query_params
            allowed = (
                {"branch", "snapshotMtime"}
                if role_id is not None and request.method == "GET"
                else set()
            )
            if set(query) - allowed or len(query.multi_items()) != len(query):
                raise HTTPException(400)
            path = request.url.path
            if path.endswith("/health"):
                result = {
                    "available": True,
                    "version": 1,
                    "capabilities": ["branchPreviewV1"],
                }
            elif request.method == "POST":
                if role_id is not None:
                    uid = grants.resolve(request.headers.get("authorization", ""))
                body = bytearray()
                async for chunk in request.stream():
                    if len(chunk) + len(body) > 1024:
                        raise HTTPException(413)
                    body.extend(chunk)
                args = json.loads(body)
                if role_id is not None:
                    if not isinstance(args, dict):
                        raise HTTPException(400)
                    result = await run_in_threadpool(
                        snapshot, players, uid, role_id, args
                    )
                    return JSONResponse(result, headers=headers)
                if not isinstance(args, dict) or not all(
                    isinstance(v, str) for v in args.values()
                ):
                    raise HTTPException(400)
                if path.endswith("/start"):
                    grants.limit(("start", ip), 20)
                    if set(args) - {"verifier_hash", "device"} or not re.fullmatch(
                        "[a-f0-9]{64}", args.get("verifier_hash", "")
                    ):
                        raise HTTPException(400)
                    result = grants.start(
                        args["verifier_hash"], args.get("device", "")[:40]
                    )
                else:
                    if set(args) != {"pair_id", "verifier"}:
                        raise HTTPException(400)
                    result = grants.poll(args["pair_id"], args["verifier"])
            else:
                uid = grants.resolve(request.headers.get("authorization", ""))
                result = await run_in_threadpool(
                    snapshot,
                    players,
                    uid,
                    role_id,
                    None,
                    query.get("branch"),
                    int(query["snapshotMtime"]) if "snapshotMtime" in query else None,
                )
            return JSONResponse(result, headers=headers)
        except HTTPException as e:
            return JSONResponse({"detail": e.detail}, e.status_code, headers)
        except (ValueError, RecursionError):
            return JSONResponse({}, 400, headers)
        except Exception:
            return JSONResponse({}, 503, headers)
        finally:
            gate.release()

    async def plain(request: Request):
        return await dispatch(request)

    @router.post("/role/{role_id:int}/simulate-swap")
    @router.get("/role/{role_id:int}")
    async def detail(request: Request, role_id: int):
        return await dispatch(request, role_id)

    for path in ("/health", "/roles", "/pair/start", "/pair/poll"):
        router.add_api_route(
            path, plain, methods=["POST" if path.startswith("/pair") else "GET"]
        )
    app.include_router(router)
    app.state.echo_atelier = grants
    return grants


class PairingError(ValueError):
    pass


async def identity(user, bot, verified, selector=None):
    from core_kuro.api import WavesBind, WavesUser

    ids = await WavesBind.get_uid_list_by_game(user, bot)
    if not ids:
        raise PairingError("请先绑定鸣潮 UID")
    # switch_uid_by_game moves the active UID to the front.
    uid = ids[0]
    if selector is not None:
        if not re.fullmatch(r"[0-9]{4}|[0-9]{9}", selector):
            raise PairingError("请输入 9 位 UID 或 4 位尾号")
        matches = {i for i in ids if len(i) == 9 and i.endswith(selector)}
        if not matches:
            raise PairingError("你未绑定该 UID")
        if len(matches) > 1:
            raise PairingError("尾号重复，请输入完整 9 位 UID")
        uid = matches.pop()
    if verified:
        from gsuid_core.utils.database.base_models import with_read_session
        from sqlalchemy import or_, select

        class Login:
            @classmethod
            @with_read_session
            async def exists(cls, session):
                w = WavesUser
                return await session.scalar(
                    select(w.is_login).where(
                        w.user_id == user,
                        w.bot_id == bot,
                        w.uid == uid,
                        w.game_id == 3,
                        w.is_login.is_(True),
                        or_(w.status.is_(None), w.status == ""),
                    )
                )

        if not await Login.exists():
            return None
    return uid


async def chat(grants, ev, code=None, lookup=identity):
    user, bot = str(ev.user_id), str(ev.bot_id)
    owner = f"{bot}:{user}"
    if code is None:
        return grants.revoke(owner)
    try:
        grants.limit(("chat", owner), 6)
        parts = code.split()
        if len(parts) not in (1, 2):
            return "用法：ww绑定桌面 配对码 [9 位 UID 或 4 位尾号]"
        uid = await lookup(
            user,
            bot,
            grants.cfg.get("require_verified_login", True) is not False,
            parts[1] if len(parts) == 2 else None,
        )
        return grants.approve(owner, uid, parts[0].upper())
    except PairingError as error:
        return str(error)
    except Exception:
        return "暂时无法配对，请稍后重试"


def register():
    from gsuid_core.data_store import gs_data_path
    from gsuid_core.sv import SV, Plugins
    from gsuid_core.web_app import app

    directory = gs_data_path / "EchoAtelier"
    config = directory / "config.json"
    if not config.is_file():
        return
    grants = install(
        app,
        directory,
        gs_data_path / "XutheringWavesUID" / "players",
        json.loads(config.read_text("utf8")),
    )
    if grants is None:
        return
    plugin = Plugins(name="EchoAtelier", prefix=["ww"], allow_empty_prefix=False)
    sv = SV("声骸工坊桌面配对", priority=3, plugins=plugin, plugin_name="EchoAtelier")

    @sv.on_command("绑定桌面", block=True)
    async def bind(bot, ev):
        await bot.send(await chat(grants, ev, ev.text))

    @sv.on_fullmatch("解绑桌面", block=True)
    async def revoke(bot, ev):
        await bot.send(await chat(grants, ev))


if "gsuid_core" in sys.modules:
    register()
