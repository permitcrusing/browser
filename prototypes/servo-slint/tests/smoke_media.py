"""Exercise HTML audio and video playback through Servo and GStreamer."""

import functools
import json
import http.server
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.parse import unquote

from smoke_network import browser, serve


PAGE = """<!doctype html>
<body style="background:navy">
<script>
const type = %s;
const source = %s;
const tag = type.startsWith("audio/") ? "audio" : "video";
const player = document.createElement(tag);
player.muted = true;
player.playsInline = true;
document.body.appendChild(player);
const capabilities = {
    direct: player.canPlayType(type),
    mse: typeof MediaSource === "function" &&
        typeof MediaSource.isTypeSupported === "function" &&
        MediaSource.isTypeSupported(type),
    mediaSource: typeof MediaSource === "function",
};
fetch("/caps/" + encodeURIComponent(JSON.stringify(capabilities))).then(() => {
    player.src = source;
    player.play().catch(() => document.body.style.background = "red");
});
player.addEventListener("ended", () => {
    if (player.currentTime > 0.3 && (tag === "audio" || player.videoWidth > 0)) {
        document.body.style.background = "green";
    }
}, {once: true});
player.addEventListener("error", () => document.body.style.background = "red");
</script>
"""

VIDEO = ["-f", "lavfi", "-i", "testsrc2=size=128x72:rate=15", "-t", "1",
         "-pix_fmt", "yuv420p"]
AUDIO = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "1"]

FIXTURES = (
    ("vp8", "video/webm; codecs=vp8", "webm", VIDEO + ["-c:v", "libvpx", "-deadline", "realtime"]),
    ("vorbis", "audio/ogg; codecs=vorbis", "ogg", AUDIO + ["-c:a", "libvorbis"]),
    ("vp9", 'video/webm; codecs="vp09.00.10.08"', "webm",
     VIDEO + ["-c:v", "libvpx-vp9", "-deadline", "realtime"]),
    ("opus", "audio/webm; codecs=opus", "webm", AUDIO + ["-c:a", "libopus"]),
    ("h264", 'video/mp4; codecs="avc1.42C00A"', "mp4",
     VIDEO + ["-c:v", "libx264", "-profile:v", "baseline", "-level:v", "1.0", "-movflags", "+faststart"]),
    ("aac", 'audio/mp4; codecs="mp4a.40.2"', "m4a", AUDIO + ["-c:a", "aac", "-movflags", "+faststart"]),
)


def generate(work):
    for name, kind, extension, command in FIXTURES:
        sample = f"{name}.{extension}"
        subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", *command, sample],
                       cwd=work, check=True, timeout=30)
        (work / f"{name}.html").write_text(
            PAGE % (json.dumps(kind), json.dumps("/" + sample)), encoding="utf-8"
        )


class Origin(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/caps/"):
            self.server.requests.append(json.loads(unquote(self.path.removeprefix("/caps/"))))
            self.send_response(204)
            self.end_headers()
            return
        super().do_GET()

    def log_message(self, fmt, *args):
        if len(args) > 1 and str(args[1]).startswith(("4", "5")):
            super().log_message(fmt, *args)


def main(executable):
    with tempfile.TemporaryDirectory(prefix="route-playback-") as directory:
        work = Path(directory)
        generate(work)
        origin = http.server.ThreadingHTTPServer(
            ("127.0.0.1", 0), functools.partial(Origin, directory=work),
        )
        with serve(origin) as server:
            for codec, *_ in FIXTURES:
                browser(executable, f"http://127.0.0.1:{server.server_port}/{codec}.html",
                        work, event_driven=True)
                capabilities = server.requests[-1]
                print(f"PASS Servo played {codec}; capabilities {json.dumps(capabilities)}",
                      flush=True)


if __name__ == "__main__":
    main(sys.argv[1])
