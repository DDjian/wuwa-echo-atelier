"""Offline integration test: host the actual router on an ephemeral loopback socket."""

import os
import socket
import subprocess
import tempfile
import threading
import time
from pathlib import Path

import uvicorn
from EchoAtelier import PREFIX, chat, install
from fastapi import FastAPI
from tests.test_plugin import event, fixture, lookup

with tempfile.TemporaryDirectory() as tmp, socket.socket() as sock:
    folder = Path(tmp)
    fixture(folder, 1)
    app = FastAPI()
    grants = install(app, folder, folder, {"enabled": True})

    @app.post(PREFIX + "/simulate")
    async def simulate(body: dict):
        return await chat(grants, event(1), body["code"], lookup)

    sock.bind(("127.0.0.1", 0))
    url = "http://127.0.0.1:" + str(sock.getsockname()[1])
    server = uvicorn.Server(uvicorn.Config(app, log_level="warning"))
    thread = threading.Thread(target=server.run, kwargs={"sockets": [sock]})
    thread.start()
    try:
        for _ in range(100):
            if server.started:
                break
            time.sleep(0.02)
        assert server.started
        subprocess.run(
            [
                "cargo",
                "test",
                "--release",
                "--locked",
                "-p",
                "echo-core",
                "sync::tests::loopback",
                "--",
                "--ignored",
                "--nocapture",
            ],
            env=dict(os.environ, ATELIER_LOOPBACK=url),
            check=True,
        )
    finally:
        server.should_exit = True
        thread.join()
        grants.db.close()
