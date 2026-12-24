"""Writes calls.jsonl: the calls of the specification's example conversations, as bytes.

    python make.py path/to/voice-assistant-protocol/protocol

Run `just generate` there first. This uses Python's protobuf library and shares no code with the SDKs, so that it can
check them. Each line is one message:

    method   the path of the method
    way      `in` for a message to the callee, `out` for one to the caller
    message  the protobuf message, in hex
    coap     the CoAP message that carries it, in hex: code, options and payload, as encrypted by OSCORE.
             Every streaming call has number 300. Only the first message of each way in a stream is here, with number 0.
"""

import json
import sys
from pathlib import Path

SPEC = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(SPEC / "tools"))
import check  # noqa: E402  (the specification's own checker)

CALL = 300


def varint(n):
    out = b""
    while n > 127:
        out += bytes([n & 127 | 128])
        n >>= 7
    return out + bytes([n])


def options(*parts):
    """RFC 7252, section 3.1."""
    out, last = b"", 0
    for number, value in parts:
        head, tail = [], b""
        for n in (number - last, len(value)):
            if n < 13:
                head.append(n)
            elif n < 269:
                head.append(13)
                tail += bytes([n - 13])
            else:
                head.append(14)
                tail += (n - 269).to_bytes(2, "big")
        out += bytes([head[0] << 4 | head[1]]) + tail + value
        last = number
    return out


def coap(m, way, body):
    streams = m.client_streaming or m.server_streaming
    if streams:
        body = varint(CALL) + varint(0) + body
    if way == "in":
        start = b"\x02" + options((11, m.containing_service.full_name.encode()), (11, m.name.encode()))
    else:
        start = b"\x02" + options((11, b"d")) if streams else b"\x44"
    return start + (b"\xff" + body if body else b"")


seen = {}
for p in sorted((SPEC / "examples").glob("*.jsonl")):
    for line in p.read_text().splitlines():
        x = json.loads(line)
        m = check.METHODS[x["call"]]
        body = check.parse(m.input_type if x["way"] == "in" else m.output_type, x["body"]).SerializeToString(deterministic=True)
        path = f"/{m.containing_service.full_name}/{m.name}"
        seen[path, x["way"], body] = {"method": path, "way": x["way"], "message": body.hex(), "coap": coap(m, x["way"], body).hex()}
Path(__file__).with_name("calls.jsonl").write_text("".join(json.dumps(x) + "\n" for x in seen.values()))
print(len(seen), "messages of", len({k[0] for k in seen}), "methods")
