use std::{
    ffi::OsString,
    io,
    os::{unix::fs::FileTypeExt, unix::process::CommandExt},
    path::Path,
    process::Command,
};

const BWRAP: &str = "/usr/bin/bwrap";
const CHILD_ENV: &str = "ROUTE_SANDBOX_CONTENT";
const CHILD: &str = "/run/route/content";
const IPC: &str = "/run/route/servo-ipc";

fn sandbox() -> Command {
    let mut command = Command::new(BWRAP);
    command.args([
        "--unshare-all",
        "--unshare-user",
        "--disable-userns",
        "--cap-drop",
        "ALL",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "XDG_CACHE_HOME",
        "/tmp",
        "--chdir",
        "/",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/run/route",
    ]);
    for directory in ["/usr", "/lib", "/lib64", "/etc/fonts"] {
        command.args(["--ro-bind-try", directory, directory]);
    }
    command
}

pub fn launch_parent(arguments: impl Iterator<Item = OsString>) -> io::Error {
    let probe = sandbox().args(["--", "/usr/bin/true"]).status();
    match probe {
        Ok(status) if status.success() => {}
        Ok(status) => {
            return io::Error::other(format!("Content sandbox preflight failed: {status}"));
        }
        Err(error) => return io::Error::other(format!("Could not start bubblewrap: {error}")),
    }
    match std::env::current_exe() {
        Ok(executable) => Command::new(executable)
            .arg("--multiprocess")
            .args(arguments)
            .env(CHILD_ENV, "1")
            .exec(),
        Err(error) => error,
    }
}

pub fn enabled() -> bool {
    std::env::var(CHILD_ENV).as_deref() == Ok("1")
}

pub fn launch_child(token: &str) -> io::Error {
    let socket = Path::new(token);
    let valid_socket = socket.is_absolute()
        && socket
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.file_type().is_socket());
    if !valid_socket {
        return io::Error::other("Invalid Servo bootstrap socket");
    }
    let executable = match std::env::current_exe() {
        Ok(executable) => executable,
        Err(error) => return error,
    };
    sandbox()
        .arg("--ro-bind")
        .arg(executable)
        .arg(CHILD)
        .arg("--ro-bind")
        .arg(socket)
        .arg(IPC)
        .args(["--", CHILD, "--sandboxed-servo-child"])
        .exec()
}

pub fn run_child() {
    servo::run_content_process(IPC.into());
}
