"""Exercise HTML audio and video playback through Servo and GStreamer."""

import functools
import http.server
from pathlib import Path
import subprocess
import sys
import tempfile

from smoke_network import browser, serve


PAGE = """<!doctype html>
<body style="background:navy">
<video muted playsinline src="/sample.webm"></video>
<audio muted src="/sample.ogg"></audio>
<script>
const media = [...document.querySelectorAll("video,audio")];
let complete = 0;
for (const element of media) {
    element.addEventListener("ended", () => {
        if (element.currentTime > 0.3 &&
            (element.tagName !== "VIDEO" || element.videoWidth > 0)) {
            if (++complete === media.length) document.body.style.background = "green";
        }
    }, {once: true});
    element.addEventListener("error", () => document.body.style.background = "red");
    element.play().catch(() => document.body.style.background = "red");
}
</script>
"""


def generate(work):
    commands = [
        ["-f", "lavfi", "-i", "testsrc2=size=128x72:rate=15", "-t", "1",
         "-c:v", "libvpx", "-pix_fmt", "yuv420p", "sample.webm"],
        ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "1",
         "-c:a", "libvorbis", "sample.ogg"],
    ]
    for command in commands:
        subprocess.run(["ffmpeg", "-nostdin", "-loglevel", "error", *command],
                       cwd=work, check=True, timeout=30)
    (work / "index.html").write_text(PAGE, encoding="utf-8")


class Origin(http.server.SimpleHTTPRequestHandler):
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
            browser(executable, f"http://127.0.0.1:{server.server_port}/index.html",
                    work, event_driven=True)
    print("PASS Servo played both WebM video and Ogg audio to completion")


if __name__ == "__main__":
    main(sys.argv[1])
