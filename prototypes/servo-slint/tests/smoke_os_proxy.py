"""Verify the Linux namespace denies direct sockets while keeping the fixed relay usable."""

import os
from pathlib import Path
import socketserver
import subprocess
import sys
import tempfile
import threading


class Proxy(socketserver.BaseRequestHandler):
    def handle(self):
        if self.request.recv(64) == b"route relay probe":
            self.request.sendall(b"proxy reached")


def main():
    launcher = Path(__file__).resolve().parents[1] / "required_proxy_linux.py"
    with tempfile.TemporaryDirectory(prefix="route-isolation-check-") as directory:
        root = Path(directory)
        profile = root / "ROUTE Browser" / "profiles" / "profile-os-test"
        profile.mkdir(parents=True)
        (profile / "require-os-proxy").touch()
        child = root / "network-check"
        child.write_text(f"""#!{sys.executable}
import errno
import os
import socket

host_port = int(os.environ["ROUTE_TEST_HOST_PORT"])
for address in [("127.0.0.2", host_port), ("192.0.2.1", 443), ("2001:db8::1", 443)]:
    try:
        direct = socket.create_connection(address, timeout=1)
    except OSError as error:
        assert error.errno in (errno.ENETUNREACH, errno.ECONNREFUSED, errno.EADDRNOTAVAIL)
    else:
        direct.close()
        raise RuntimeError(f"Direct connection escaped the namespace: {{address}}")

with socket.create_connection(("127.0.0.1", int(os.environ["ROUTE_ISOLATED_PROXY_PORT"])), timeout=3) as relay:
    relay.sendall(b"route relay probe")
    assert relay.recv(64) == b"proxy reached"
""")
        child.chmod(0o700)
        with socketserver.TCPServer(("127.0.0.2", 0), Proxy) as proxy:
            worker = threading.Thread(target=proxy.serve_forever, daemon=True)
            worker.start()
            port = proxy.server_address[1]
            (profile / "proxy.txt").write_text(f"http://127.0.0.2:{port}/")
            try:
                subprocess.run([sys.executable, launcher, child, "os-test"], check=True,
                               env=os.environ | {"XDG_DATA_HOME": directory,
                                                "ROUTE_TEST_HOST_PORT": str(port)})
            finally:
                proxy.shutdown()
                worker.join()


if __name__ == "__main__":
    main()
