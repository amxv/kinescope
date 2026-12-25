"""Presses the mouse on a page for some time, as a person or a tool does.
With `pass`, the pointer only comes by for that time.

    python3 bench/click.py PORT PAGE_ID X Y MILLISECONDS [pass]
"""
import base64, json, os, socket, struct, sys, time

port, page, x, y, ms = sys.argv[1], sys.argv[2], *map(float, sys.argv[3:6])
browser = socket.create_connection(("127.0.0.1", int(port)), timeout=5)
browser.sendall(f"GET /devtools/page/{page} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
answers = browser.makefile("rb")
while answers.readline().strip():
    pass


def mouse(kind, x=x, y=y, **more):
    """Returns once the page has handled it."""
    data = json.dumps({"id": 1, "method": "Input.dispatchMouseEvent", "params": {"type": kind, "x": x, "y": y, **more}}).encode()
    # Masked with zeros, which leaves it as it is.
    browser.sendall(b"\x81" + (bytes([0x80 | len(data)]) if len(data) < 126 else b"\xfe" + struct.pack(">H", len(data))) + bytes(4) + data)
    length = answers.read(2)[1]
    answers.read(length if length < 126 else struct.unpack(">H", answers.read(2))[0])


mouse("mouseMoved")
if "pass" in sys.argv:
    time.sleep(ms / 1000)
    mouse("mouseMoved", x=1, y=1)
    sys.exit()
time.sleep(0.1)
mouse("mousePressed", button="left", clickCount=1)
time.sleep(ms / 1000)
mouse("mouseReleased", button="left", clickCount=1)
