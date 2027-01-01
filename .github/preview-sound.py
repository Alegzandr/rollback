"""Asks the engine to play the sound of a saved clip at each of these volumes, as the slider of the
settings does: each one cuts the one before."""

import getpass
import json
import sys
import time

name = getpass.getuser().lower().encode().hex()
with open(rf"\\.\pipe\rollback-{name}", "r+b", buffering=0) as pipe:
    for number, volume in enumerate(sys.argv[1:], 1):
        pipe.write(json.dumps({"id": number, "method": "alert.preview", "params": int(volume)}).encode() + b"\n")
        line, answer = b"", {}
        # Events come through the same pipe.
        while answer.get("id") != number:
            line += pipe.read(1)
            if line.endswith(b"\n"):
                line, answer = b"", json.loads(line)
        if "error" in answer:
            sys.exit(f"refused: {answer}")
        time.sleep(0.4)
