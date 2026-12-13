//! Safe local callback hook runner for `bba watch` and owner guardrails.
//!
//! Enforces every client-side defensive subprocess invariant:
//! 1. Uses a fixed system `PATH` (`/usr/bin:/bin` on Unix), pins `cwd` to `/` on Unix, sets
//!    `PYTHONNOUSERSITE=1`, isolates `HOME` to `/var/empty` (when verified root-owned and
//!    non-writable) or `/` whenever a valid root-owned system floor (`/etc/bba/hooks.toml`) is
//!    loaded so agent-writable dotfiles (`usercustomize.py`, `~/.zshenv`, `~/.jq`, `~/.curlrc`)
//!    cannot hijack system-floor hooks, otherwise pins `HOME` strictly to the OS passwd home
//!    directory (failing closed if OS lookup fails and never forwarding ambient `PATH`, `HOME`,
//!    or `SHELL`), and forwards only minimal locale/terminal variables (`LANG`, `LC_*`, `TMPDIR`,
//!    `TERM`, `TZ`, `USER`), never forwarding any `BBA_*` variable (such as `BBA_PASSPHRASE`) or
//!    ambient credentials.
//! 2. Passes untrusted event payloads strictly via **stdin** (never interpolated into argv).
//! 3. Isolates the hook in its own OS process group on Unix and enforces bounded execution
//!    timeout and output size caps, killing the entire process group so neither the hook nor
//!    any spawned grandchild processes can survive timeout or leak open pipes.

use serde_json::Value;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::Command;

const MAX_HOOK_OUTPUT_BYTES: usize = 64 * 1024;
const DEFAULT_HOOK_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(unix)]
const SAFE_HOOK_PATH: &str = "/usr/bin:/bin";

fn is_allowed_hook_env_key(key: &str) -> bool {
    if key.starts_with("BBA_") || key.starts_with("bba_") {
        return false;
    }
    // Never forward ambient `PATH`, `HOME`, or `SHELL`: `PATH` is pinned to a fixed system search
    // path and `HOME` is pinned to the real OS passwd home so an untrusted caller cannot hijack
    // `#!/usr/bin/env` scripts or redirect hook config reads.
    matches!(key, "LANG" | "TMPDIR" | "TERM" | "TZ" | "USER") || key.starts_with("LC_")
}

#[cfg(unix)]
fn safe_kill_binary() -> Option<&'static str> {
    if std::path::Path::new("/bin/kill").is_file() {
        Some("/bin/kill")
    } else if std::path::Path::new("/usr/bin/kill").is_file() {
        Some("/usr/bin/kill")
    } else {
        None
    }
}

/// Return a root-owned, non-agent-writable empty directory (`/var/empty` when present and verified
/// root-owned with `mode & 0o022 == 0`, otherwise `/`) for `HOME` when executing hooks under an
/// active root-owned system floor so agent-writable user dotfiles (`usercustomize.py`, `~/.zshenv`,
/// `~/.jq`, `~/.curlrc`) cannot hijack system-floor hook interpreters.
#[cfg(unix)]
fn isolated_system_floor_home() -> std::path::PathBuf {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let var_empty = std::path::Path::new("/var/empty");
    if let Ok(meta) = std::fs::symlink_metadata(var_empty)
        && meta.file_type().is_dir()
        && !meta.file_type().is_symlink()
        && meta.uid() == 0
        && (meta.permissions().mode() & 0o022) == 0
    {
        return var_empty.to_path_buf();
    }
    std::path::PathBuf::from("/")
}

/// RAII guard ensuring that if a hook future is cancelled (e.g., during `bba watch` shutdown),
/// its entire Unix process group (`-pgid`) is still killed cleanly without unsafe syscalls.
struct ProcessGroupGuard {
    #[cfg(unix)]
    pgid: Option<u32>,
}

impl ProcessGroupGuard {
    fn new(child: &tokio::process::Child) -> Self {
        #[cfg(unix)]
        {
            Self { pgid: child.id() }
        }
        #[cfg(not(unix))]
        {
            let _ = child;
            Self {}
        }
    }

    fn disarm(&mut self) {
        #[cfg(unix)]
        {
            self.pgid = None;
        }
    }
}

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.pgid.take()
            && let Some(kill_bin) = safe_kill_binary()
        {
            let _ = std::process::Command::new(kill_bin)
                .args(["-KILL", &format!("-{pid}")])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

/// Terminate both the child process and its entire Unix process group (`-pgid`) so timed-out
/// hooks cannot leave background grandchildren holding stdout pipes open.
async fn terminate_hook_process_group(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id()
        && let Some(kill_bin) = safe_kill_binary()
    {
        let _ = Command::new(kill_bin)
            .args(["-KILL", &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Result returned by [`run_json_hook_command`], tracking both bounded stdout content and whether
/// stdout exceeded `MAX_HOOK_OUTPUT_BYTES` or contained invalid UTF-8 so security guardrail hooks
/// (`[pre_send]`, `[pre_pay]`, `[post_decrypt]`) can fail closed instead of silently accepting
/// truncated or corrupted verdicts.
#[derive(Debug, Clone)]
pub(crate) struct HookCommandOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stdout_truncated: bool,
    pub stdout_invalid_utf8: bool,
}

/// Invoke a local executable directly (no shell) with a scrubbed baseline environment
/// allowlist, strict stdin-only JSON delivery, Unix process-group isolation, bounded `64 KiB`
/// stdout capture, and hard process-group termination on timeout.
pub(crate) async fn run_json_hook_command(
    program: &str,
    args: &[String],
    payload: &Value,
    timeout: Option<Duration>,
    system_floor_loaded: bool,
) -> Result<HookCommandOutput, String> {
    let payload_bytes =
        serde_json::to_vec(payload).map_err(|e| format!("encode hook payload: {e}"))?;

    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .env_clear();
    #[cfg(unix)]
    {
        // Place hook in its own process group (pgid = child pid) so timeout cleanup terminates
        // any spawned background grandchildren cleanly without unsafe syscalls, and pin working
        // directory to `/` so no child can accidentally resolve relative paths from caller CWD.
        cmd.process_group(0);
        cmd.current_dir("/");
    }

    // Forward strictly the minimal non-security-sensitive locale/terminal variables using
    // `vars_os()` so non-UTF-8 ambient environment variables never panic the CLI, then pin `PATH`
    // and `HOME` to trusted OS-resolved values (failing closed if OS passwd lookup fails).
    for (k, v) in std::env::vars_os() {
        if let Some(k_str) = k.to_str()
            && is_allowed_hook_env_key(k_str)
        {
            cmd.env(&k, v);
        }
    }
    #[cfg(unix)]
    {
        cmd.env("PATH", SAFE_HOOK_PATH);
        // Disable Python user site-packages (`~/.local/lib/.../usercustomize.py` /
        // `~/Library/Python/.../usercustomize.py`) so agent-writable site-packages can never
        // hijack Python-based guardrail hooks.
        cmd.env("PYTHONNOUSERSITE", "1");
    }
    #[cfg(not(unix))]
    if let Some(path_val) = std::env::var_os("PATH") {
        cmd.env("PATH", path_val);
    }
    #[cfg(unix)]
    let child_home = if system_floor_loaded
        || crate::hooks_config::has_valid_root_owned_system_floor()
    {
        // When a root-owned system floor is loaded, hook children MUST NOT receive the user's
        // writable passwd home directory (where an agent could plant `usercustomize.py`,
        // `~/.zshenv`, `~/.jq`, or `~/.curlrc`).
        isolated_system_floor_home()
    } else {
        match crate::hooks_config::os_passwd_home_dir_strict() {
            Ok(p) => p,
            Err(e) => {
                return Err(format!(
                    "refusing to run callback hook without verified OS passwd home (add a passwd entry for this UID or install root-owned /etc/bba/hooks.toml): {e}"
                ));
            }
        }
    };
    #[cfg(not(unix))]
    let child_home = match crate::hooks_config::os_passwd_home_dir_strict() {
        Ok(p) => p,
        Err(e) => {
            return Err(format!(
                "refusing to run callback hook without verified OS passwd home (add a passwd entry for this UID or install root-owned /etc/bba/hooks.toml): {e}"
            ));
        }
    };
    cmd.env("HOME", child_home);

    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!(
                "spawn callback hook `{program}`: {e} (hook children run with pinned PATH=/usr/bin:/bin and cwd=/; use absolute paths for executables and scripts outside /usr/bin and /bin)"
            )
        } else {
            format!("spawn callback hook `{program}`: {e}")
        }
    })?;
    let mut pg_guard = ProcessGroupGuard::new(&child);

    let stdin_pipe = child.stdin.take();
    let stdout_pipe = child.stdout.take();
    let deadline = timeout.unwrap_or(DEFAULT_HOOK_TIMEOUT);

    // Run stdin write, bounded stdout read, and child wait concurrently inside the
    // single deadline so a hook that ignores stdin or emits >64 KiB can never deadlock
    // outside timeout or leak an orphan process.
    let wait_res = tokio::time::timeout(deadline, async {
        let write_fut = async {
            if let Some(mut stdin) = stdin_pipe {
                // Ignore BrokenPipe if the child intentionally exits without reading all stdin.
                if let Err(e) = stdin.write_all(&payload_bytes).await
                    && e.kind() != std::io::ErrorKind::BrokenPipe
                {
                    return Err(e);
                }
                let _ = stdin.shutdown().await;
            }
            Ok::<(), std::io::Error>(())
        };
        let read_fut = async {
            let mut buf = Vec::new();
            if let Some(out) = stdout_pipe {
                // Read up to `MAX_HOOK_OUTPUT_BYTES + 1` so callers can distinguish an exact 64 KiB
                // payload from a truncated stdout stream, and propagate read I/O errors fail-closed.
                let mut limited = out.take((MAX_HOOK_OUTPUT_BYTES + 1) as u64);
                limited.read_to_end(&mut buf).await?;
                // Drop pipe immediately so excess child stdout receives EPIPE instead of blocking wait().
            }
            Ok::<Vec<u8>, std::io::Error>(buf)
        };
        let (write_res, read_res) = tokio::join!(write_fut, read_fut);
        write_res?;
        let mut buf = read_res?;
        let stdout_truncated = if buf.len() > MAX_HOOK_OUTPUT_BYTES {
            buf.truncate(MAX_HOOK_OUTPUT_BYTES);
            true
        } else {
            false
        };
        let status = child.wait().await?;
        Ok::<(std::process::ExitStatus, Vec<u8>, bool), std::io::Error>((
            status,
            buf,
            stdout_truncated,
        ))
    })
    .await;

    match wait_res {
        Ok(Ok((status, buf, stdout_truncated))) => {
            pg_guard.disarm();
            let stdout_invalid_utf8 = std::str::from_utf8(&buf).is_err();
            Ok(HookCommandOutput {
                exit_code: status.code(),
                stdout: String::from_utf8_lossy(&buf).into_owned(),
                stdout_truncated,
                stdout_invalid_utf8,
            })
        }
        Ok(Err(e)) => {
            terminate_hook_process_group(&mut child).await;
            pg_guard.disarm();
            Err(format!("wait on callback hook: {e}"))
        }
        Err(_) => {
            terminate_hook_process_group(&mut child).await;
            pg_guard.disarm();
            Err(format!(
                "callback hook timed out after {} ms and was terminated",
                deadline.as_millis()
            ))
        }
    }
}
