"""Gate for the VM test helper (tests/vm/cdp.py): a rejection of the app is never lost.

A refused Tauri `invoke` rejects with plain text, so the protocol answer carries
`exception.value` and no `description`. The helper is fed such answers over a stand-in
socket, so no VM and no browser are needed.

Run:  python tests/cdp_check.py
"""
import asyncio
import json
import os
import sys
import types

# Only `connect` and `ConnectionClosed` are used, and both are replaced below.
sys.modules["websockets"] = types.SimpleNamespace(connect=None, ConnectionClosed=type("ConnectionClosed", (Exception,), {}))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "vm"))
import cdp  # noqa: E402

REASON = "Command close_window not allowed by ACL"
TEXT_REJECTION = {"text": "Uncaught (in promise)", "exception": {"type": "string", "value": REASON}}
ERROR_OBJECT = {"text": "Uncaught", "exception": {"type": "object", "description": "Error: boom\n    at <anonymous>"}}
BARE = {"text": "Uncaught SyntaxError"}


class Socket:
    """Answers every command and then sends `events`; `replies` answer Runtime.evaluate by step."""

    def __init__(self, events=(), replies=()):
        self.queue = []
        self.events = [json.dumps(e) for e in events]
        self.replies = list(replies)

    async def __aenter__(self):
        return self

    async def __aexit__(self, *exc):
        return False

    async def send(self, raw):
        msg = json.loads(raw)
        result = {}
        if msg["method"] == "Runtime.evaluate" and self.replies:
            result = self.replies.pop(0)
        self.queue.append(json.dumps({"id": msg["id"], "result": result}))

    async def recv(self):
        while not (self.queue or self.events):
            await asyncio.sleep(0.01)
        return (self.queue or self.events).pop(0)


def drive(coro_factory, **socket):
    cdp.websockets.connect = lambda *a, **k: Socket(**socket)
    return asyncio.run(coro_factory())


def thrown(details):
    return {"method": "Runtime.exceptionThrown", "params": {"exceptionDetails": details}}


cdp.pick = lambda sub: {"webSocketDebuggerUrl": "ws://stand-in"}
problems = []


def expect(label, got, want):
    if got != want:
        problems.append(f"{label}: got {got!r}, expected {want!r}")


rejected = {"result": {"type": "string", "value": REASON}, "exceptionDetails": TEXT_REJECTION}
expect("eval of a text rejection", drive(lambda: cdp.evaluate("x", "p"), replies=[rejected]),
       {"error": f"Uncaught (in promise) {REASON}"})
expect("eval of an Error", drive(lambda: cdp.evaluate("x", "p"), replies=[{"exceptionDetails": ERROR_OBJECT}]),
       {"error": ERROR_OBJECT["exception"]["description"]})
expect("errors: uncaught events", drive(lambda: cdp.errors("x", 0.2), events=[thrown(TEXT_REJECTION), thrown(BARE)]),
       [f"Uncaught (in promise) {REASON}", "Uncaught SyntaxError"])

# `act` runs the steps 1.5 s apart, so both fit into one run.
cdp.asyncio = types.SimpleNamespace(timeout=asyncio.timeout, ensure_future=asyncio.ensure_future,
                                    sleep=lambda s: asyncio.sleep(0.01))
steps = drive(lambda: cdp.reload("x", -1.5, False, ["a", "b"]), events=[thrown(TEXT_REJECTION)],
              replies=[rejected, {"result": {"type": "object", "subtype": "null", "value": None}}])
expect("act: a rejected step is an error, a good one is not", steps,
       [f"Uncaught (in promise) {REASON}", f"step 1: error: Uncaught (in promise) {REASON}", "step 2: None"])

for p in problems:
    print("FAIL:", p)
print("cdp_check: " + (f"{len(problems)} problem(s)" if problems else "ok"))
sys.exit(1 if problems else 0)
