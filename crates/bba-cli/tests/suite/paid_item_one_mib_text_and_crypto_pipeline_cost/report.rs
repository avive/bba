use super::*;

pub(super) struct TempDir(pub(super) PathBuf);

impl TempDir {
    pub(super) fn create() -> Result<Self, String> {
        use std::os::unix::fs::DirBuilderExt as _;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "hgy-paid-item-measure-{}-{nanos}",
            std::process::id()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|e| format!("create temp dir {}: {e}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn ensure(condition: bool, message: String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message) }
}

/// Run `f` `runs` times and return the median wall-clock time and the last result.
pub(super) fn median_time<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
    let started = Instant::now();
    let mut last = std::hint::black_box(f());
    let mut times = vec![started.elapsed()];
    for _ in 1..runs.max(1) {
        let started = Instant::now();
        last = std::hint::black_box(f());
        times.push(started.elapsed());
    }
    times.sort_unstable();
    (times[times.len() / 2], last)
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Decode lowercase or uppercase hex.
pub(super) fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("odd-length hex ({} chars)", text.len()));
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            text.get(i..i + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| format!("bad hex at {i}"))
        })
        .collect()
}

/// `HDR(label)` of `docs/crypto-and-auth-spec.md` §3.1, which starts every signed byte layout:
/// the label, a NUL byte, then `protocol_version` and `signature_suite` as big-endian u16s. The
/// item DTOs are signed with protocol version 2 and ML-DSA-87.
pub(super) fn hdr(label: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(label.len() + 5);
    out.extend_from_slice(label.as_bytes());
    out.push(0);
    out.extend_from_slice(&2u16.to_be_bytes());
    out.extend_from_slice(&(CipherSuiteId::MlDsa87 as u16).to_be_bytes());
    out
}

/// `LP(bytes)`: a u32 big-endian length, then the bytes.
pub(super) fn push_lp(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

pub(super) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Pipe `payload` through a stand-in hook process and return the byte count it read. The real
/// runner (`run_json_hook_command`) is private to the crate; this measures the same spawn and
/// stdin transfer, not the owner's hook.
pub(super) fn pipe_through_stand_in_hook(payload: &[u8]) -> Result<usize, String> {
    let mut child = Command::new("/usr/bin/wc")
        .arg("-c")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn stand-in hook: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(payload)
            .map_err(|e| format!("write stand-in hook stdin: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("wait for stand-in hook: {e}"))?;
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<usize>()
        .map_err(|e| format!("stand-in hook output: {e}"))
}

/// Write `bytes` the way the design writes `--out`: a mode 0600 temporary file, then a rename.
pub(super) fn write_out_atomically(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| format!("open {}: {e}", tmp.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    drop(file);
    std::fs::rename(&tmp, dir.join(name)).map_err(|e| format!("rename {name}: {e}"))
}

pub(super) enum Val {
    Time(Duration),
    Bytes(usize),
    Count(usize),
    Text(String),
}

impl Val {
    pub(super) fn show(&self) -> String {
        match self {
            Self::Time(d) if *d < Duration::from_millis(1) => {
                format!("{:.1} µs", d.as_secs_f64() * 1e6)
            }
            Self::Time(d) => format!("{:.2} ms", d.as_secs_f64() * 1e3),
            Self::Bytes(n) => format!("{} B", grouped(*n)),
            Self::Count(n) => grouped(*n),
            Self::Text(t) => t.clone(),
        }
    }
}

pub(super) struct Row {
    pub(super) stage: &'static str,
    pub(super) metric: String,
    pub(super) val: Val,
}

pub(super) struct Rows {
    pub(super) label: &'static str,
    pub(super) rows: Vec<Row>,
}

impl Rows {
    pub(super) fn new(label: &'static str) -> Self {
        Self {
            label,
            rows: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, stage: &'static str, metric: impl Into<String>, val: Val) {
        let metric = metric.into();
        println!("[{}] {stage} | {metric} | {}", self.label, val.show());
        self.rows.push(Row { stage, metric, val });
    }

    pub(super) fn time(&mut self, stage: &'static str, metric: impl Into<String>, d: Duration) {
        self.push(stage, metric, Val::Time(d));
    }

    pub(super) fn bytes(&mut self, stage: &'static str, metric: impl Into<String>, n: usize) {
        self.push(stage, metric, Val::Bytes(n));
    }

    pub(super) fn count(&mut self, stage: &'static str, metric: impl Into<String>, n: usize) {
        self.push(stage, metric, Val::Count(n));
    }

    pub(super) fn text(
        &mut self,
        stage: &'static str,
        metric: impl Into<String>,
        t: impl Into<String>,
    ) {
        self.push(stage, metric, Val::Text(t.into()));
    }
}

pub(super) fn print_environment() {
    let profile = if cfg!(debug_assertions) {
        "debug (timings not meaningful)"
    } else {
        "release"
    };
    let cpu = Command::new("/usr/sbin/sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let threads = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    println!(
        "environment: {} {} | cpu {cpu} | {threads} hardware threads | profile {profile} | median of {RUNS} runs ({HEAVY_RUNS} for Argon2id)",
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
}

pub(super) fn print_summary(small: &Rows, large: &Rows, once: &Rows) {
    println!("\n| stage | metric | 64 KiB | 1 MiB | 1 MiB / 64 KiB |");
    println!("|---|---|---|---|---|");
    for (s, l) in small.rows.iter().zip(large.rows.iter()) {
        let ratio = match (&s.val, &l.val) {
            (Val::Time(a), Val::Time(b)) if !a.is_zero() => {
                format!("{:.1}x", b.as_secs_f64() / a.as_secs_f64())
            }
            (Val::Bytes(a), Val::Bytes(b)) if *a > 0 => format!("{:.1}x", *b as f64 / *a as f64),
            _ => String::new(),
        };
        let metric = if s.metric == l.metric {
            s.metric.clone()
        } else {
            format!("{} / {}", s.metric, l.metric)
        };
        println!(
            "| {} | {metric} | {} | {} | {ratio} |",
            s.stage,
            s.val.show(),
            l.val.show()
        );
    }
    println!("\n| stage | metric | value |");
    println!("|---|---|---|");
    for r in &once.rows {
        println!("| {} | {} | {} |", r.stage, r.metric, r.val.show());
    }
}
