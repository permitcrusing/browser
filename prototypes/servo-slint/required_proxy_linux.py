#!/usr/bin/env python3
"""Launch one ROUTE profile in a Linux network namespace with a fixed TCP proxy relay."""

import argparse
import contextlib
import os
from pathlib import Path
import re
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading
from urllib.parse import urlsplit


def forward(source, destination):
    try:
        while chunk := source.recv(65536):
            destination.sendall(chunk)
    except OSError:
        pass
    finally:
        with contextlib.suppress(OSError):
            destination.shutdown(socket.SHUT_WR)


def relay(left, right):
    with right:
        reader = threading.Thread(target=forward, args=(right, left), daemon=True)
        reader.start()
        forward(left, right)
        reader.join()


class Threaded:
    daemon_threads = True
    block_on_close = False

    @contextlib.contextmanager
    def serving(self):
        worker = threading.Thread(target=self.serve_forever, daemon=True)
        worker.start()
        try:
            yield
        finally:
            self.shutdown()
            worker.join()


class UpstreamServer(Threaded, socketserver.ThreadingUnixStreamServer):
    pass


class LoopbackServer(Threaded, socketserver.ThreadingTCPServer):
    pass


class Upstream(socketserver.BaseRequestHandler):
    def handle(self):
        try:
            upstream = socket.create_connection(self.server.endpoint, timeout=10)
        except OSError:
            return
        upstream.settimeout(None)
        relay(self.request, upstream)


class Loopback(socketserver.BaseRequestHandler):
    def handle(self):
        with socket.socket(socket.AF_UNIX) as upstream:
            try:
                upstream.connect(self.server.bridge)
            except OSError:
                return
            relay(self.request, upstream)


def read_profile(name):
    if not re.fullmatch(r"[a-z0-9-]{1,32}", name):
        raise ValueError("Invalid ROUTE profile name")
    data = Path(os.environ.get("XDG_DATA_HOME", ""))
    if not data.is_absolute():
        data = Path.home() / ".local/share"
    profile = data / "ROUTE Browser" / "profiles" / f"profile-{name}"
    if not (profile / "require-os-proxy").is_file():
        raise ValueError("The profile needs a require-os-proxy marker")
    with (profile / "proxy.txt").open("rb") as config:
        raw = config.read(2049).decode("ascii").strip()
    if len(raw) > 2048:
        raise ValueError("proxy.txt exceeds 2 KiB")
    proxy = urlsplit(raw)
    if (proxy.scheme != "http" or not proxy.hostname or proxy.username or proxy.password
            or proxy.path not in ("", "/") or proxy.query or proxy.fragment
            or proxy.port == 0):
        raise ValueError("proxy.txt must contain an HTTP proxy URL without credentials")
    port = proxy.port or 80
    host = proxy.hostname.lower()
    authority = f"[{host}]" if ":" in host else host
    canonical = f"http://{authority}{'' if port == 80 else f':{port}'}/"
    return canonical, (host, port)


def inside(args):
    with Path("/proc/net/dev").open() as interfaces:
        names = [line.split(":", 1)[0].strip() for line in list(interfaces)[2:]]
    if names != ["lo"]:
        raise RuntimeError("The new network namespace must contain only loopback")
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
    with LoopbackServer(("127.0.0.1", 0), Loopback) as server:
        server.bridge = args.bridge
        env = os.environ | {
            "ROUTE_ISOLATED_PROXY_UPSTREAM": args.upstream,
            "ROUTE_ISOLATED_PROXY_PORT": str(server.server_address[1]),
        }
        with server.serving():
            return subprocess.call([args.browser, "--profile", args.profile], env=env)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("browser")
    parser.add_argument("profile")
    parser.add_argument("--bridge", help=argparse.SUPPRESS)
    parser.add_argument("--upstream", help=argparse.SUPPRESS)
    args = parser.parse_args()
    args.browser = str(Path(args.browser).resolve(strict=True))
    if args.bridge:
        return inside(args)

    canonical, endpoint = read_profile(args.profile)
    with tempfile.TemporaryDirectory(prefix="route-proxy-") as directory:
        bridge = str(Path(directory) / "proxy.sock")
        with UpstreamServer(bridge, Upstream) as server:
            server.endpoint = endpoint
            with server.serving():
                return subprocess.call([
                    "unshare", "--user", "--map-current-user", "--keep-caps", "--net",
                    sys.executable, str(Path(__file__).resolve()), args.browser, args.profile,
                    "--bridge", bridge, "--upstream", canonical,
                ])


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"ROUTE required proxy: {error}")
