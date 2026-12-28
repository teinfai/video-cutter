use crate::{lock, App, Failure, Result};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
pub fn keep_awake() -> Option<impl Drop> {
    struct Awake(std::process::Child);

    impl Drop for Awake {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    Command::new("/usr/bin/caffeinate")
        .args(["-i", "-w", &std::process::id().to_string()])
        .spawn()
        .ok()
        .map(Awake)
}

#[derive(Default)]
pub struct Control {
    processes: Mutex<Processes>,
}

#[derive(Default)]
struct Processes {
    stopped: bool,
    children: Vec<u32>,
}

fn log_command(app: &App, command: &Command) {
    let args = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|arg| format!("{arg:?}"))
        .collect::<Vec<_>>();
    app.log(format!("[{}]", args.join(" ")));
}

fn kill_tree(app: &App, pid: u32) -> io::Result<()> {
    #[cfg(unix)]
    let mut command = {
        let mut cmd = Command::new("/bin/kill");
        cmd.args(["-9", "--", &format!("-{pid}")]);
        cmd
    };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("taskkill");
        cmd.args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x08000000);
        cmd
    };
    log_command(app, &command);
    let output = command.output()?;
    let _ = lock(&app.log_file).write_all(&output.stderr);
    let status = output.status;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(status.to_string()))
    }
}

impl Control {
    pub fn stop(&self, app: &App) {
        let mut processes = lock(&self.processes);
        processes.stopped = true;
        for &pid in &processes.children {
            if let Err(err) = kill_tree(app, pid) {
                app.log(err);
            }
        }
    }

    pub fn stopped(&self) -> bool {
        lock(&self.processes).stopped
    }
}

pub enum Event<'a> {
    Line {
        text: &'a str,
        stderr: bool,
        complete: bool,
    },
    Tick,
}

fn read_lines(pipe: impl Read, stderr: bool, tx: mpsc::Sender<(bool, Vec<u8>)>) -> io::Result<()> {
    let mut reader = BufReader::new(pipe);
    loop {
        let mut bytes = Vec::new();
        if reader.read_until(b'\n', &mut bytes)? == 0 {
            break;
        }
        if tx.send((stderr, bytes)).is_err() {
            break;
        }
    }
    Ok(())
}

impl App {
    pub fn run(
        &self,
        control: &Control,
        dir: Option<&Path>,
        name: &str,
        args: &[String],
        event: impl FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        let mut cmd = Command::new(self.bin(name));
        cmd.args(args);
        self.run_with(control, dir, cmd, name, None, None, event)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_with(
        &self,
        control: &Control,
        dir: Option<&Path>,
        mut cmd: Command,
        name: &str,
        input: Option<Box<dyn FnOnce(ChildStdin) + Send + '_>>,
        output: Option<Stdio>,
        mut event: impl FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        cmd.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(output.unwrap_or_else(Stdio::piped))
        .stderr(Stdio::piped());
        log_command(self, &cmd);
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = {
            let mut processes = lock(&control.processes);
            if processes.stopped {
                return Err("stopped".into());
            }
            let child = cmd.spawn()?;
            processes.children.push(child.id());
            child
        };
        let pid = child.id();
        drop(cmd);
        let stdout = child.stdout.take();
        let stderr = child.stderr.take().expect("piped stderr");
        let stdin = child.stdin.take();
        let mut denied = false;
        let redirected = stdout.is_none();
        let kill = || {
            if let Err(e) = kill_tree(self, pid) {
                self.log(e);
            }
        };
        let mut result = thread::scope(|scope| -> Result<()> {
            if let (Some(pipe), Some(input)) = (stdin, input) {
                scope.spawn(move || input(pipe));
            }
            let (tx, rx) = mpsc::channel();
            let stdout = stdout.map(|pipe| {
                let tx = tx.clone();
                scope.spawn(move || read_lines(pipe, false, tx))
            });
            let stderr = scope.spawn(move || read_lines(stderr, true, tx));
            let mut tick = Instant::now();
            let mut result = Ok(());
            loop {
                let interval = Duration::from_millis(200);
                let received = rx.recv_timeout(interval.saturating_sub(tick.elapsed()));
                let step = match received {
                    Ok((stderr, bytes)) => {
                        let text = String::from_utf8_lossy(&bytes);
                        if stderr && name != "codex" {
                            let _ = lock(&self.log_file).write_all(&bytes);
                            denied |= text.contains("Sign in to confirm you");
                        }
                        if result.is_ok() {
                            event(Event::Line {
                                text: text.trim(),
                                stderr,
                                complete: bytes.ends_with(b"\n"),
                            })
                        } else {
                            Ok(())
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => Ok(()),
                };
                let step = step.and_then(|()| {
                    if tick.elapsed() >= interval {
                        tick = Instant::now();
                        if result.is_ok() {
                            event(Event::Tick)
                        } else {
                            Ok(())
                        }
                    } else {
                        Ok(())
                    }
                });
                if let Err(err) = step {
                    kill();
                    result = Err(err);
                }
            }
            if let Some(reader) = stdout {
                reader.join().map_err(|_| "stdout reader stopped")??;
            }
            stderr.join().map_err(|_| "stderr reader stopped")??;
            result
        });
        let status = loop {
            let mut processes = lock(&control.processes);
            match child.try_wait() {
                Ok(None) => {
                    drop(processes);
                    if redirected && result.is_ok() {
                        result = event(Event::Tick).inspect_err(|_| kill());
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                status => {
                    processes.children.retain(|&other| other != pid);
                    break status?.expect("child has exited");
                }
            }
        };
        result?;
        if status.success() {
            Ok(())
        } else if denied {
            Err(Failure::new(
                "blocked",
                "YouTube blocked this download. If a VPN is on, turn it off, then try again.",
            )
            .into())
        } else {
            Err(format!("{name}: {status}").into())
        }
    }

    pub fn output(&self, control: &Control, name: &str, args: &[String]) -> Result<String> {
        let mut out = String::new();
        self.run(control, None, name, args, |event| {
            if let Event::Line {
                text,
                stderr: false,
                ..
            } = event
            {
                out.push_str(text);
                out.push('\n');
            }
            Ok(())
        })?;
        Ok(out)
    }
}
