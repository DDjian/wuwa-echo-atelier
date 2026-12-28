import hashlib
import re
import secrets
import sqlite3
import time
from collections import Counter
from threading import RLock

from fastapi import HTTPException


def digest(s):
    return hashlib.sha256(s.encode()).hexdigest()


class Grants:
    def __init__(self, path, cfg):
        self.cfg = cfg
        self.lock = RLock()
        self.db = sqlite3.connect(path, check_same_thread=False)
        self.db.executescript("""
        CREATE TABLE IF NOT EXISTS grants(hash TEXT PRIMARY KEY, owner TEXT, uid TEXT, device TEXT, expires INTEGER);
        CREATE TABLE IF NOT EXISTS pairs(id TEXT PRIMARY KEY, code TEXT UNIQUE, challenge TEXT, device TEXT, expires INTEGER, owner TEXT, uid TEXT);
        """)
        self.window = 0
        self.hits = Counter()

    def limit(self, key, n):
        with self.lock:
            minute = int(time.monotonic() / 60)
            if self.window != minute:
                self.window = minute
                self.hits.clear()
            if len(self.hits) >= 20000 and key not in self.hits:
                raise HTTPException(429)
            self.hits[key] += 1
            if self.hits[key] > n:
                raise HTTPException(429)

    def start(self, challenge, device):
        with self.lock, self.db as db:
            now = int(time.time())
            db.execute("DELETE FROM pairs WHERE expires<=?", (now,))
            if db.execute("SELECT count(*) FROM pairs").fetchone()[0] >= 1000:
                raise HTTPException(429)
            key = secrets.token_urlsafe(24)
            for _ in range(8):
                code = f"EA-{secrets.randbelow(1000000):06}"
                if db.execute(
                    "INSERT OR IGNORE INTO pairs VALUES(?,?,?,?,?,NULL,NULL)",
                    (key, code, challenge, device, now + 180),
                ).rowcount:
                    return dict(pair_id=key, code=code, expires_in=180)
            raise HTTPException(429)

    def approve(self, owner, uid, code):
        if not uid or not re.fullmatch("[0-9]{9}", uid):
            return "请确认所选账号的绑定及登录状态"
        with self.lock, self.db as db:
            if db.execute(
                "UPDATE pairs SET owner=?,uid=? WHERE code=? AND expires>? AND owner IS NULL",
                (owner, uid, code, int(time.time())),
            ).rowcount:
                return "✅ 桌面端配对成功（UID 尾号 " + uid[-4:] + "）"
            return "配对码无效或已过期"

    def revoke(self, owner):
        with self.lock, self.db as db:
            for table in ("grants", "pairs"):
                db.execute(f"DELETE FROM {table} WHERE owner=?", (owner,))
        return "已解绑全部桌面设备"

    def poll(self, key, verifier):
        with self.lock, self.db as db:
            db.execute("BEGIN IMMEDIATE")
            now = int(time.time())
            row = db.execute(
                "SELECT challenge,owner,uid,device FROM pairs WHERE id=? AND expires>?",
                (key, now),
            ).fetchone()
            if not row or not secrets.compare_digest(digest(verifier), row[0]):
                raise HTTPException(401)
            _, owner, uid, device = row
            if not owner:
                return {"pending": True}
            db.execute("DELETE FROM pairs WHERE id=?", (key,))
            token = secrets.token_urlsafe(32)
            db.execute("DELETE FROM grants WHERE expires<=?", (now,))
            db.execute(
                "INSERT INTO grants VALUES(?,?,?,?,?)",
                (digest(token), owner, uid, device, now + 90 * 86400),
            )
            db.execute(
                "DELETE FROM grants WHERE rowid IN (SELECT rowid FROM grants WHERE owner=? ORDER BY rowid DESC LIMIT -1 OFFSET ?)",
                (owner, max(1, self.cfg.get("max_devices", 3))),
            )
            return {"token": token}

    def resolve(self, header):
        if not re.fullmatch("Bearer [A-Za-z0-9_-]{43,128}", header):
            raise HTTPException(401)
        h = digest(header[7:])
        with self.lock:
            static = self.cfg.get("static_uid", "")
            if re.fullmatch("[0-9]{9}", static) and secrets.compare_digest(
                h, self.cfg.get("static_hash", "")
            ):
                uid = static
            else:
                row = self.db.execute(
                    "SELECT uid FROM grants WHERE hash=? AND expires>?",
                    (h, int(time.time())),
                ).fetchone()
                if not row:
                    raise HTTPException(401)
                uid = row[0]
            self.limit(("token", h), self.cfg.get("token_rpm", 180))
            return uid
