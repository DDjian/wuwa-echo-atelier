import asyncio
import gzip
import json
import secrets
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from types import SimpleNamespace

from EchoAtelier import PREFIX, chat, install
from EchoAtelier.auth import digest
from fastapi import FastAPI
from fastapi.testclient import TestClient


def fixture(folder, i):
    uid = str(10**8 + i)
    path = folder / uid
    path.mkdir()

    def prop(k, v):
        return dict(attributeName=k, attributeValue=v, secret="private")

    def piece(j):
        cost = [4, 3, 3, 1, 1][j]
        return dict(
            phantomProp=dict(name="样本" + str(j)),
            cost=cost,
            quality=5,
            level=25,
            fetterDetail=dict(groupId=1, name="测试套"),
            mainProps=[
                prop("攻击", {4: "33%", 3: "30%", 1: "18%"}[cost]),
                prop(
                    "生命" if cost == 1 else "攻击",
                    {4: "150", 3: "100", 1: "2280"}[cost],
                ),
            ],
            subProps=[prop("暴击", "6.3%")],
        )

    rows = [
        dict(
            role=dict(roleId=1210, roleName="角色" + str(i)),
            secret="private",
            phantomData=dict(equipPhantomList=[piece(j) for j in range(5)]),
            roleAttributeList=[prop("暴击", "54%"), prop("private", "private")],
        )
    ]
    raw = json.dumps(rows).encode()
    (path / "rawData.json.gz").write_bytes(gzip.compress(raw))
    (path / "rawData.json").write_bytes(raw)
    return uid


def event(i):
    return SimpleNamespace(user_id=str(i), bot_id="qq")


async def lookup(user, bot, verified, selector=None):
    assert verified and bot == "qq"
    return str(10**8 + int(user))


class Plugin(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.ids = [fixture(self.root, i) for i in (1, 2)]
        app = FastAPI()
        assert install(app, self.root, self.root, {}) is None
        self.g = install(app, self.root, self.root, {"enabled": True})
        self.addCleanup(self.g.db.close)
        assert install(app, self.root, self.root, {"enabled": True}) is None
        self.c = TestClient(app, base_url="http://testserver" + PREFIX + "/")
        self.addCleanup(self.c.close)

    def start(self):
        v = secrets.token_urlsafe(32)
        data = self.c.post("pair/start", json=dict(verifier_hash=digest(v))).json()
        return data["code"], dict(pair_id=data["pair_id"], verifier=v)

    def pair(self, i):
        code, args = self.start()
        self.assertTrue(self.c.post("pair/poll", json=args).json()["pending"])
        reply = asyncio.run(chat(self.g, event(i), code, lookup))
        self.assertEqual(
            reply,
            f"✅ 桌面端配对成功（UID 尾号 {i:04}）",
        )
        self.assertNotIn("成功", asyncio.run(chat(self.g, event(3 - i), code, lookup)))
        token = self.c.post("pair/poll", json=args).json()["token"]
        for secret in (args["pair_id"], args["verifier"], token):
            self.assertNotIn(secret, reply)
        self.assertEqual(self.c.post("pair/poll", json=args).status_code, 401)
        return {"Authorization": "Bearer " + token}

    def test_branches(self):
        from unittest.mock import patch
        from EchoAtelier.branches import prepare_detail
        from EchoAtelier.scoring import cached

        raw = dict(
            role=dict(roleId=1109),
            activeBranchId=51,
            skillBranchList=[
                dict(branchId=i, branchName=n) for i, n in [(51, "霜渐"), (52, "声骸")]
            ],
        )
        row, meta = prepare_detail(raw, "1109:声骸")
        self.assertEqual(
            (
                raw["activeBranchId"],
                row["activeBranchId"],
                meta["snapshotBranch"],
                meta["echoModal"],
            ),
            (51, 52, "1109:霜渐", "phantom"),
        )
        self.assertEqual(
            prepare_detail(dict(role=raw["role"]), None)[1]["echoModal"], "phantom"
        )
        h = self.pair(1)
        cached.cache_clear()

        def get(b):
            return self.c.get("role/1210", headers=h, params={"branch": b})

        with patch(
            "EchoAtelier.scoring.calculate",
            side_effect=lambda row: ({"score": row["activeBranchId"]}, [], []),
        ) as calc:
            self.assertEqual(
                [
                    get("1210:" + n).json()["panelScore"]["score"]
                    for n in ["震谐", "聚爆", "震谐"]
                ],
                [1, 2, 1],
            )
            self.assertEqual(calc.call_count, 2)
            self.assertEqual(get("1213:震谐").status_code, 422)
            self.assertEqual(
                self.c.get("role/1210?snapshotMtime=0", headers=h).status_code, 409
            )
            self.assertEqual(
                self.c.post(
                    "role/1210/simulate-swap", headers=h, json={"branch": "bad"}
                ).status_code,
                422,
            )

    def test_simulation(self):
        from unittest.mock import patch
        from EchoAtelier.scoring import cached

        url = "role/1210/simulate-swap"
        response = self.c.post(url)
        self.assertEqual(response.status_code, 401)
        self.assertEqual(response.headers["cache-control"], "private, no-store")
        h = self.pair(1)
        before = self.c.get("role/1210", headers=h).json()
        self.assertIsNone(before["panelScore"])
        body = dict(
            snapshotMtime=before["snapshotMtime"],
            name="异相·样本2",
            cost=3,
            set=1,
            level=5,
            rows=[["攻击", 100], ["小攻击", 300], ["暴击", 69]],
        )

        def post(**kw):
            return self.c.post(url, headers=h, json={**body, **kw})

        self.assertEqual(post(uid=self.ids[1]).status_code, 400)
        self.assertEqual(post(snapshotMtime=0).status_code, 409)
        cached.cache_clear()

        def calculate(row):
            changed = row["phantomData"]["equipPhantomList"][2]["level"] == 5
            return (
                {
                    "score": 115.1 if changed else 114.2,
                    "grade": "SS" if changed else "S",
                },
                [70.6 if changed else 70, 250, 110],
                [33, 10, 35 if changed else 31, 25, 22],
            )

        with patch("EchoAtelier.scoring.calculate", side_effect=calculate) as calc:
            result = post().json()
            self.assertEqual(
                (result["replacedSlot"], result["panelDelta"], result["critDelta"]),
                (3, 0.9, 0.6),
            )
            self.assertEqual(
                self.c.get("role/1210", headers=h).json()["slots"], before["slots"]
            )
            self.assertEqual(calc.call_count, 2)
            self.assertEqual(
                (result["matchMode"], result["testedSlots"], result["replacedName"]),
                ("same_name", 1, "样本2"),
            )
            # Slot 2 is the weakest echo but replacing slot 3 gives a better panel.
            catalog = SimpleNamespace(
                echo_id_data={
                    1: dict(id=7, name="新件", group={"1": dict(name="测试套")})
                }
            )
            with (
                patch(
                    "EchoAtelier.scoring.context",
                    return_value=SimpleNamespace(__package__="fake"),
                ),
                patch.dict("sys.modules", {"fake.ascension.echo": catalog}),
            ):
                result = post(name="新件").json()
                self.assertEqual(
                    (
                        result["matchMode"],
                        result["testedSlots"],
                        result["replacedSlot"],
                        result["echoDelta"],
                    ),
                    ("dynamic_cost", 2, 3, 4),
                )
                self.assertEqual(calc.call_count, 4)
                for panel in [None, {"score": 114.2}]:
                    calc.return_value = (panel, [70, 250, 110], [33, 35, 35, 25, 22])
                    calc.side_effect = None
                    result = post(name="新件").json()
                    self.assertEqual(
                        (result["replacedSlot"], result["echoDelta"]), (2, 25)
                    )
                self.assertEqual(
                    self.c.get("role/1210", headers=h).json()["slots"], before["slots"]
                )

    def test_no_matching_cost(self):
        from EchoAtelier.scoring import simulate

        args = dict(
            name="新件",
            cost=3,
            set=1,
            level=0,
            rows=[["攻击", 60], ["小攻击", 300]],
            snapshotMtime=1,
        )
        row = {
            "phantomData": {"equipPhantomList": [{"cost": c} for c in (4, 4, 1, 1, 1)]}
        }
        result = simulate(row, args, (None, [], []), 1)
        self.assertEqual(
            (result["mode"], result["replacedSlot"], result["testedSlots"]),
            ("none", None, 0),
        )

    def test_parallel(self):
        with ThreadPoolExecutor(2) as pool:
            a, b = pool.map(self.pair, [1, 2])
        for i, h in enumerate([a, b], 1):
            self.assertEqual(
                self.c.get("roles", headers=h).json()["roles"][0]["roleName"],
                "角色" + str(i),
            )
            r = self.c.get("role/1210", headers=h)
            self.assertEqual(r.json()["roleName"], "角色" + str(i))
            self.assertNotIn("private", r.text)
            self.assertEqual(r.headers["cache-control"], "private, no-store")
            self.assertEqual(
                self.c.get("roles?uid=" + self.ids[1], headers=h).status_code, 400
            )
        asyncio.run(chat(self.g, event(1)))
        self.assertEqual(self.c.get("roles", headers=a).status_code, 401)
        self.assertEqual(self.c.get("roles", headers=b).status_code, 200)

    def test_invalid(self):
        code, args = self.start()
        self.assertEqual(
            self.c.post("pair/poll", json=dict(args, verifier="wrong")).status_code, 401
        )
        with self.g.db as db:
            db.execute("UPDATE pairs SET expires=0")
        self.assertNotIn("成功", asyncio.run(chat(self.g, event(1), code, lookup)))
        self.assertEqual(self.c.post("pair/poll", json=args).status_code, 401)
        self.assertEqual(
            self.c.get(
                "roles",
                headers={"Authorization": "Bearer " + secrets.token_urlsafe(32)},
            ).status_code,
            401,
        )

    def test_devices(self):
        first, *others = [self.pair(1) for _ in range(4)]
        self.assertEqual(self.c.get("roles", headers=first).status_code, 401)
        self.g.cfg["token_rpm"] = 1
        self.assertEqual(self.c.get("roles", headers=others[0]).status_code, 200)
        self.assertEqual(self.c.get("roles", headers=others[0]).status_code, 429)
        self.g.cfg["source_rpm"] = 0
        self.assertEqual(self.c.get("health").status_code, 429)

    def test_corrupt(self):
        a = self.pair(1)
        path = self.root / self.ids[0]
        (path / "rawData.json.gz").write_bytes(b"bad")
        self.assertTrue(self.c.get("role/1210", headers=a).json()["fallback"])
        (path / "rawData.json").write_bytes(b"bad")
        self.assertEqual(self.c.get("roles", headers=a).status_code, 503)

    def test_static_and_pending_revoke(self):
        token = secrets.token_urlsafe(32)
        self.g.cfg.update(static_uid=self.ids[1], static_hash=digest(token))
        r = self.c.get("roles", headers={"Authorization": "Bearer " + token})
        self.assertEqual(r.json()["roles"][0]["roleName"], "角色2")
        code, args = self.start()
        asyncio.run(chat(self.g, event(1), code, lookup))
        asyncio.run(chat(self.g, event(1)))
        self.assertEqual(self.c.post("pair/poll", json=args).status_code, 401)

    def test_identity(self):
        import sys
        from unittest.mock import AsyncMock, patch

        from EchoAtelier import identity

        bind = AsyncMock()
        with patch.dict(
            sys.modules,
            {"core_kuro.api": SimpleNamespace(WavesBind=bind, WavesUser=None)},
        ):
            bind.get_uid_list_by_game.return_value = self.ids
            self.assertEqual(asyncio.run(identity("1", "qq", False)), self.ids[0])
            bind.get_uid_list_by_game.return_value = self.ids[:1]
            self.assertEqual(asyncio.run(identity("1", "qq", False)), self.ids[0])
            bind.get_uid_list_by_game.assert_called_with("1", "qq")

    def test_multi_uid_pairing(self):
        import sys
        from unittest.mock import AsyncMock, patch

        bind = AsyncMock()
        active, other = reversed(self.ids)
        bind.get_uid_list_by_game.return_value = [active, other, "200000001"]
        self.g.cfg["require_verified_login"] = False
        with patch.dict(
            sys.modules,
            {"core_kuro.api": SimpleNamespace(WavesBind=bind, WavesUser=None)},
        ):

            def approve(suffix, expected=None):
                code, args = self.start()
                reply = asyncio.run(chat(self.g, event(1), code + suffix))
                result = self.c.post("pair/poll", json=args).json()
                if expected is None:
                    self.assertTrue(result["pending"])
                else:
                    self.assertEqual(
                        self.g.resolve("Bearer " + result["token"]), expected
                    )
                    self.assertNotIn(expected, reply)
                return reply

            approve("", active)
            approve(" " + other, other)
            approve(" 0002", active)
            self.assertIn("完整", approve(" 0001"))
            self.assertIn("未绑定", approve(" 900009999"))
            self.assertIn("未绑定", approve(" 9999"))
            bind.get_uid_list_by_game.assert_called_with("1", "qq")

    def test_limit_and_empty_slots(self):
        h = self.pair(1)
        path = self.root / self.ids[0]
        (path / "rawData.json.gz").write_bytes(gzip.compress(b" " * (9 << 20)))
        raw = path / "rawData.json"
        data = json.loads(raw.read_bytes())
        data[0]["phantomData"]["equipPhantomList"] = [
            None,
            data[0]["phantomData"]["equipPhantomList"][1],
        ]
        data[0]["chainList"] = [{"unlocked": True}, {"unlocked": False}]
        raw.write_text(json.dumps(data))
        d = self.c.get("role/1210", headers=h).json()
        self.assertTrue(d["fallback"])
        self.assertEqual(
            [e and e["name"] for e in d["slots"]], [None, "样本1", None, None, None]
        )
        self.assertEqual(d["chainUnlockNum"], 1)
