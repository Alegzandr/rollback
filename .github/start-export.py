"""Starts an export of the newest clip, as the interface would, and leaves."""

import getpass
import json

pipe = open(rf"\\.\pipe\rollback-{getpass.getuser().lower().encode().hex()}", "r+b", buffering=0)


def call(number, method, params=None):
    pipe.write(json.dumps({"id": number, "method": method, "params": params}).encode() + b"\n")
    answer = b""
    while True:
        # Events come in between.
        while not answer.endswith(b"\n"):
            answer += pipe.read(1)
        message = json.loads(answer)
        if message.get("id") == number:
            return message["result"]
        answer = b""


clip = max(call(1, "snapshot")["clips"], key=lambda clip: clip["takenAt"])
call(2, "export.start", {"clipId": clip["id"], "destination": "vertical", "stretch": False})
