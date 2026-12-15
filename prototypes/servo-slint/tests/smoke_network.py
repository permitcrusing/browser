"""Run ROUTE against real loopback origins and a local CONNECT proxy."""

import contextlib
import http.server
import os
from pathlib import Path
import select
import socket
import socketserver
import ssl
import subprocess
import sys
import tempfile
import threading
from urllib.parse import urlsplit

from benchmark_page import sample


GREEN = b"<!doctype html><body style='background:green'>Network test</body>"
DOWNLOAD_CONTENT = b"ROUTE download test"
PROFILE_COOKIE = "route-profile=personal"


class Origin(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        cookie = self.headers.get("Cookie", "")
        path = urlsplit(self.path).path
        self.server.requests.append((path, cookie))
        if path in ("/inspector-redirect", "/inspector-resource-redirect"):
            self.send_response(302)
            location = "/inspector" if path == "/inspector-redirect" else "/inspector-missing"
            self.send_header("Location", location + "?private=token")
            self.end_headers()
            return
        if path == "/inspector-missing":
            self.send_error(404)
            return
        if path.startswith("/download-"):
            if cookie or path == "/download-missing.bin":
                self.send_error(404)
                return
            if path == "/download-redirect.bin":
                self.send_response(302)
                self.send_header("Location", "/download-file.bin")
                self.end_headers()
                return
            self.send_response(206 if path == "/download-partial.bin" else 200)
            length = len(DOWNLOAD_CONTENT) + (10 if path == "/download-interrupted.bin" else 0)
            self.send_header("Content-Length", str(length))
            self.end_headers()
            if path == "/download-stall.bin":
                self.wfile.write(DOWNLOAD_CONTENT[:4])
                self.wfile.flush()
                threading.Event().wait(8)
                return
            self.wfile.write(DOWNLOAD_CONTENT)
            return
        expected = {
            "/http": "",
            "/inspector": "",
            "/https": "",
            "/proxy": "",
            "/proxy-refusal": "",
            "/proxy-down": "",
            "/direct-profile": "",
            "/seed": "",
            "/restricted-parent": PROFILE_COOKIE,
            "/restricted-frame": "",
            "/restricted-after": PROFILE_COOKIE,
            "/other-profile": "",
            "/same-profile": PROFILE_COOKIE,
            "/after-clear": "",
            "/site-data-clear": PROFILE_COOKIE,
            "/site-data-check": "",
            "/after-exit": "",
            "/private-check": "",
            "/permissions-check": "",
            "/restored": "",
            "/ad-check": "",
            "/blocked.js": "",
            "/blocked-fetch.json": "",
        }.get(path)

        if expected is None or cookie != expected:
            self.send_error(400, "Unexpected test path or cookie")
            return

        self.send_response(200)
        body = GREEN
        content_type = "text/html"
        if path == "/inspector":
            body = b"""<!doctype html><body style="background:navy">
<script>
fetch('/inspector-resource-redirect').then(response => {
    if (response.status === 404) document.body.style.background = 'green';
});
</script>"""
        elif path == "/restricted-parent":
            body = b"""<!doctype html><body style="background:navy">
<iframe src="/restricted-frame" onload="document.body.style.background='green'"></iframe>
</body>"""
        elif path == "/permissions-check":
            body = b"""<!doctype html><body style="background:navy">
<script>
addEventListener("load", () => {
    navigator.geolocation.getCurrentPosition(
        () => document.body.style.background = "red",
        error => { if (error.code === 1) document.body.style.background = "green"; },
    );
});
</script>"""
        elif path == "/site-data-clear":
            body = b"""<!doctype html><body style="background:navy">
<script>
localStorage.setItem("route-site-test", "1");
sessionStorage.setItem("route-site-test", "1");
document.body.style.background = "green";
</script>"""
        elif path == "/site-data-check":
            body = b"""<!doctype html><body style="background:navy">
<script>
if (!localStorage.getItem("route-site-test")) document.body.style.background = "green";
</script>"""
        elif path == "/ad-check":
            body = b"""<!doctype html><body style="background:navy">
<script>
let failed = 0;
const blocked = () => { if (++failed === 2) document.body.style.background = 'green'; };
fetch('/blocked-fetch.json').catch(blocked);
</script>
<script src="/blocked.js" onerror="blocked()"></script>"""
        elif path == "/blocked.js":
            body = b"document.body.style.background = 'red';"
            content_type = "application/javascript"
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        if path == "/seed":
            self.send_header("Set-Cookie", f"{PROFILE_COOKIE}; Path=/; Max-Age=3600; HttpOnly")
        if path == "/restricted-frame":
            self.send_header("Set-Cookie", "route-frame=blocked; Path=/; Max-Age=3600; HttpOnly")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, fmt, *args):
        pass


class TlsOrigin(http.server.ThreadingHTTPServer):
    def __init__(self, context):
        super().__init__(("127.0.0.1", 0), Origin)
        self.context = context
        self.connections = 0

    def get_request(self):
        raw, address = super().get_request()
        self.connections += 1
        raw.settimeout(10)
        try:
            return self.context.wrap_socket(raw, server_side=True), address
        except OSError:
            raw.close()
            raise


class Proxy(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(10)
        request_line = self.rfile.readline(4096).strip().decode("ascii")
        self.server.requests.append(request_line)
        while self.rfile.readline(4096) not in (b"\r\n", b""):
            pass

        port = self.server.target_port
        if request_line != f"CONNECT 127.0.0.1:{port} HTTP/1.1":
            self.wfile.write(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
            return
        if self.server.refuse:
            self.wfile.write(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")
            return

        with socket.create_connection(("127.0.0.1", port), timeout=10) as origin:
            self.wfile.write(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            peers = {self.connection: origin, origin: self.connection}
            while readable := select.select(list(peers), [], [], 10)[0]:
                for source in readable:
                    data = source.recv(65536)
                    if not data:
                        return
                    peers[source].sendall(data)


class ProxyServer(socketserver.ThreadingTCPServer):
    daemon_threads = True


@contextlib.contextmanager
def serve(server):
    with server:
        server.requests = []
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


def certificates(work, openssl):
    def run(*args):
        result = subprocess.run([openssl, *args], cwd=work, capture_output=True, text=True)
        if result.returncode:
            raise RuntimeError(result.stderr)

    run(
        "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        "-subj", "/CN=ROUTE test CA", "-keyout", "ca.key", "-out", "ca.pem",
        "-addext", "basicConstraints=critical,CA:TRUE",
        "-addext", "keyUsage=critical,keyCertSign,cRLSign",
    )
    run(
        "req", "-newkey", "rsa:2048", "-nodes",
        "-subj", "/CN=127.0.0.1", "-keyout", "site.key", "-out", "site.csr",
    )
    (work / "site.ext").write_text(
        "basicConstraints=critical,CA:FALSE\n"
        "keyUsage=critical,digitalSignature,keyEncipherment\n"
        "extendedKeyUsage=serverAuth\n"
        "subjectAltName=IP:127.0.0.1\n",
        encoding="ascii",
    )
    run(
        "x509", "-req", "-in", "site.csr", "-CA", "ca.pem", "-CAkey", "ca.key",
        "-CAcreateserial", "-days", "1", "-extfile", "site.ext", "-out", "site.pem",
    )


def browser(exe, url, work, *, ca=None, proxy=None, profile=None, fail=False, session=None, clear_cookies=False, private=False, download=False, cancel_download=False, close_download=False, appearance=None, event_driven=False, clear_site=False, download_status=None, permission=False, content_mode=None):
    env = os.environ.copy()
    for key in ("ROUTE_SMOKE_CA", "ROUTE_SMOKE_PROXY", "ROUTE_SMOKE_PROFILE", "ROUTE_SMOKE_SESSION", "ROUTE_SMOKE_CLEAR_COOKIES", "ROUTE_SMOKE_PRIVATE", "ROUTE_SMOKE_DOWNLOAD", "ROUTE_SMOKE_APPEARANCE", "ROUTE_SMOKE_EVENT_DRIVEN", "ROUTE_SMOKE_CLEAR_SITE", "ROUTE_SMOKE_DOWNLOAD_STATUS", "ROUTE_SMOKE_PERMISSION"):
        env.pop(key, None)
    env["LOCALAPPDATA"] = env["XDG_DATA_HOME"] = str(work)
    if ca is not None:
        env["ROUTE_SMOKE_CA"] = str(ca)
    if proxy is not None:
        env["ROUTE_SMOKE_PROXY"] = proxy
    if profile is not None:
        env["ROUTE_SMOKE_PROFILE"] = profile

    if session is not None:
        env["ROUTE_SMOKE_SESSION"] = session
    if private:
        env["ROUTE_SMOKE_PRIVATE"] = "1"
    if clear_cookies:
        env["ROUTE_SMOKE_CLEAR_COOKIES"] = "1"

    if close_download:
        env["ROUTE_SMOKE_DOWNLOAD"] = "close"
    elif cancel_download:
        env["ROUTE_SMOKE_DOWNLOAD"] = "cancel"
    elif download:
        env["ROUTE_SMOKE_DOWNLOAD"] = "1"

    if appearance is not None:
        env["ROUTE_SMOKE_APPEARANCE"] = appearance

    if event_driven:
        env["ROUTE_SMOKE_EVENT_DRIVEN"] = "1"

    if clear_site:
        env["ROUTE_SMOKE_CLEAR_SITE"] = "1" if clear_site is True else clear_site

    if download_status is not None:
        env["ROUTE_SMOKE_DOWNLOAD_STATUS"] = str(download_status)

    if permission:
        env["ROUTE_SMOKE_PERMISSION"] = "1"

    mode = "--smoke-network-failure" if fail else "--smoke-network"
    args = [exe, mode, url] if content_mode is None else [exe, content_mode, mode, url]
    subprocess.run(args, env=env, check=True, timeout=45)


def check(condition, message):
    if not condition:
        raise AssertionError(message)
    print(f"PASS {message}", flush=True)


def main(exe, openssl):
    with tempfile.TemporaryDirectory(prefix="route-network-") as directory:
        work = Path(directory)
        certificates(work, openssl)
        ca = work / "ca.pem"

        with serve(http.server.ThreadingHTTPServer(("127.0.0.1", 0), Origin)) as origin:
            http_url = f"http://127.0.0.1:{origin.server_port}"
            browser(exe, http_url + "/http", work, event_driven=True)
            check(origin.requests == [("/http", "")], "Servo completed HTTP navigation without a polling timer")
            browser(exe, http_url + "/http", work, event_driven=True, content_mode="--multiprocess")
            check(origin.requests[-2:] == [("/http", ""), ("/http", "")],
                  "Servo multiprocess content loaded a real HTTP page")
            browser(exe, http_url + "/http", work, event_driven=True, content_mode="--sandboxed-content")
            check(origin.requests[-2:] == [("/http", ""), ("/http", "")],
                  "Servo can render an HTTP page with sandboxed content processes")

            with tempfile.TemporaryDirectory(prefix="route-bench-check-") as bench:
                metrics = sample(exe, http_url + "/http", Path(bench))
            check(metrics["completed"] and metrics["timings_ms"]["load_complete_ms"] > 0
                  and metrics["peak_working_set_bytes"] > 0 and metrics["frame_timings"],
                  "Page benchmark recorded load time, memory and frame timings")
            browser(exe, http_url + "/inspector-redirect", work, event_driven=True)
            check(origin.requests[-4:] == [
                ("/inspector-redirect", ""), ("/inspector", ""),
                ("/inspector-resource-redirect", ""), ("/inspector-missing", ""),
            ], "Inspector recorded both 302 redirects, the 200 page and 404 subresource")

            browser(exe, http_url + "/http", work, profile="appearance", appearance="save")
            browser(exe, http_url + "/http", work, profile="appearance", appearance="restore")
            check(origin.requests[-2:] == [("/http", ""), ("/http", "")],
                  "all three appearance modes worked and dark persisted across a profile restart")

            browser(exe, http_url + "/permissions-check", work, event_driven=True, permission=True)
            check(origin.requests[-1] == ("/permissions-check", ""),
                  "Servo delivered a location request and ROUTE denied and displayed it")

            browser(exe, http_url + "/seed", work, profile="personal")
            browser(exe, http_url + "/other-profile", work, profile="work")
            browser(exe, http_url + "/same-profile", work, profile="personal")
            check(origin.requests[-3:] == [
                ("/seed", ""), ("/other-profile", ""), ("/same-profile", PROFILE_COOKIE),
            ], "persistent cookie survived restart and stayed within its named profile")

            restricted = work / "ROUTE Browser" / "profiles" / "profile-restricted"
            restricted.mkdir(parents=True)
            (restricted / "restrict-network-cookies").touch()
            browser(exe, http_url + "/seed", work, profile="restricted")
            browser(exe, http_url + "/restricted-parent", work, profile="restricted")
            browser(exe, http_url + "/restricted-after", work, profile="restricted")
            check(origin.requests[-4:] == [
                ("/seed", ""), ("/restricted-parent", PROFILE_COOKIE),
                ("/restricted-frame", ""), ("/restricted-after", PROFILE_COOKIE),
            ], "network cookie restriction suppressed Cookie and Set-Cookie for an embedded frame")

            browser(exe, http_url + "/after-clear", work, profile="personal", clear_cookies=True)
            check(origin.requests[-1] == ("/after-clear", ""),
                  "Privacy Center cleared persistent cookies from the active profile")

            browser(exe, http_url + "/seed", work, profile="site-data")
            browser(exe, http_url + "/site-data-clear", work, profile="site-data", clear_site=True)
            browser(exe, http_url + "/site-data-check", work, profile="site-data")
            check(origin.requests[-2:] == [("/site-data-clear", PROFILE_COOKIE), ("/site-data-check", "")],
                  "Privacy Center cleared the active site's cookies and local storage")

            browser(exe, http_url + "/seed", work, profile="site-retention")
            browser(exe, http_url + "/site-data-clear", work, profile="site-retention", clear_site="exit")
            rules = work / "ROUTE Browser" / "profiles" / "profile-site-retention" / "clear-site-data-on-exit.txt"
            check(rules.read_text(encoding="utf-8").splitlines() == ["127.0.0.1"],
                  "site retention choice was saved")
            browser(exe, http_url + "/site-data-check", work, profile="site-retention")
            check(origin.requests[-2:] == [("/site-data-clear", PROFILE_COOKIE), ("/site-data-check", "")],
                  "per-site retention rule cleared cookies and local storage across restart")

            ephemeral = work / "ROUTE Browser" / "profiles" / "profile-clear-on-exit"
            ephemeral.mkdir(parents=True)
            (ephemeral / "clear-cookies-on-exit").touch()
            browser(exe, http_url + "/seed", work, profile="clear-on-exit")
            jar = ephemeral / "cookie_jar.json"
            check(not jar.exists() or "route-profile" not in jar.read_text(encoding="utf-8"),
                  "cookies were cleared when the profile closed")
            browser(exe, http_url + "/after-exit", work, profile="clear-on-exit")
            check(origin.requests[-1] == ("/after-exit", ""),
                  "auto-clear profile reopened without the previous cookie")

            browser(exe, http_url + "/seed", work, private=True)
            browser(exe, http_url + "/private-check", work, private=True)
            check(origin.requests[-2:] == [("/seed", ""), ("/private-check", "")],
                  "a new private window did not reuse the previous window's cookie")

            browser(exe, http_url + "/restored", work, profile="session-check", session="save")
            browser(exe, http_url + "/restored", work, profile="session-check", session="restore")
            check(origin.requests[-2:] == [("/restored", ""), ("/restored", "")],
                  "opted-in profile restored its last tab after restart")

            ad_profile = work / "ROUTE Browser" / "profiles" / "profile-ad-check"
            ad_profile.mkdir(parents=True)
            (ad_profile / "adblock.txt").write_text(f"|{http_url}/blocked.js|\n|{http_url}/blocked-fetch.json|$xmlhttprequest\n", encoding="utf-8")
            browser(exe, http_url + "/ad-check", work, profile="ad-check")
            check(origin.requests[-1] == ("/ad-check", "")
                  and all(path not in {"/blocked.js", "/blocked-fetch.json"} for path, _ in origin.requests),
                  "adblock-rust blocked the script and Fetch API request before they reached the origin")

            download_dir = work / "ROUTE Browser" / "profiles" / "profile-download-check" / "downloads"
            browser(exe, http_url + "/download-redirect.bin?private=token", work,
                    profile="download-check", download=True, event_driven=True, download_status=200)
            saved = sorted(download_dir.iterdir())
            check(len(saved) == 1 and saved[0].read_bytes() == DOWNLOAD_CONTENT
                  and origin.requests[-2:] == [("/download-redirect.bin", ""), ("/download-file.bin", "")],
                  "explicit download followed a redirect and saved complete bytes without cookies")
            for error, status in (("missing", 404), ("partial", 206), ("interrupted", 200)):
                browser(exe, f"{http_url}/download-{error}.bin", work,
                        profile="download-check", download=True, fail=True, download_status=status)
                check(sorted(download_dir.iterdir()) == saved, f"{error} download left no incomplete file")

            browser(exe, http_url + "/download-stall.bin", work,
                    profile="download-check", cancel_download=True)
            check(origin.requests[-1] == ("/download-stall.bin", "")
                  and sorted(download_dir.iterdir()) == saved,
                  "cancel stopped an in-progress transfer and removed its temporary file")

            browser(exe, http_url + "/download-stall.bin", work,
                    profile="download-check", close_download=True)
            check(origin.requests[-2:] == [("/download-stall.bin", ""), ("/download-stall.bin", "")]
                  and sorted(download_dir.iterdir()) == saved,
                  "window shutdown canceled in-progress work before releasing the profile")

            with serve(ProxyServer(("127.0.0.1", 0), Proxy)) as proxy:
                proxy.target_port = origin.server_port
                proxy.refuse = False
                proxy_profile = work / "ROUTE Browser" / "profiles" / "profile-download-proxy"
                proxy_profile.mkdir(parents=True)
                proxy_url = f"http://127.0.0.1:{proxy.server_address[1]}/"
                (proxy_profile / "proxy.txt").write_text(proxy_url, encoding="ascii")
                target = http_url + "/download-file.bin"
                connect = f"CONNECT 127.0.0.1:{origin.server_port} HTTP/1.1"
                browser(exe, target, work, profile="download-proxy", download=True, event_driven=True)
                files = list((proxy_profile / "downloads").iterdir())
                check(proxy.requests == [connect] and len(files) == 1
                      and files[0].read_bytes() == DOWNLOAD_CONTENT,
                      "explicit HTTP download used the profile proxy")
                proxy.refuse = True
                before = list(origin.requests)
                browser(exe, target, work, profile="download-proxy", download=True, fail=True)
                check(proxy.requests == [connect, connect] and origin.requests == before,
                      "explicit download did not bypass the refusing proxy")

        tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        tls.load_cert_chain(work / "site.pem", work / "site.key")

        with serve(TlsOrigin(tls)) as origin:
            https = f"https://127.0.0.1:{origin.server_port}"
            browser(exe, f"127.0.0.1:{origin.server_port}/https?private=test", work, ca=ca)
            check(origin.requests == [("/https", "")], "an address without a scheme used HTTPS and the test CA")

            with serve(ProxyServer(("127.0.0.1", 0), Proxy)) as proxy:
                proxy.target_port = origin.server_port
                proxy.refuse = False
                proxy_url = f"http://127.0.0.1:{proxy.server_address[1]}/"
                connect = f"CONNECT 127.0.0.1:{origin.server_port} HTTP/1.1"
                proxy_profile = work / "ROUTE Browser" / "profiles" / "profile-proxied"
                proxy_profile.mkdir(parents=True)
                proxy_config = proxy_profile / "proxy.txt"
                proxy_config.write_text(proxy_url, encoding="ascii")
                browser(exe, https + "/proxy", work, ca=ca, profile="proxied", event_driven=True)
                check(proxy.requests == [connect] and origin.requests[-1] == ("/proxy", ""),
                      "named profile loaded its HTTP(S) proxy and reached HTTPS through CONNECT")
                browser(exe, https + "/direct-profile", work, ca=ca, profile="direct")
                check(proxy.requests == [connect] and origin.requests[-1] == ("/direct-profile", ""),
                      "the other profile went direct without inheriting the proxy")

                proxy.refuse = True
                before = list(origin.requests)
                connections_before = origin.connections
                browser(exe, https + "/proxy-refusal", work, ca=ca, profile="proxied", fail=True)
                check(proxy.requests == [connect, connect]
                      and origin.connections == connections_before and origin.requests == before,
                      "CONNECT refusal made no direct origin request")

            with socket.socket() as down:
                down.bind(("127.0.0.1", 0))
                down_url = f"http://127.0.0.1:{down.getsockname()[1]}/"
                proxy_config.write_text(down_url, encoding="ascii")
                browser(exe, https + "/proxy-down", work, ca=ca, profile="proxied", fail=True)
                check(origin.connections == connections_before and origin.requests == before,
                      "unavailable proxy made no direct origin connection")


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve()), sys.argv[2])
