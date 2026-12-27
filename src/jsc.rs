//! Solves the challenges on signed-in stream URLs (the `sig` signature and the `n`
//! throttling parameter) with yt-dlp's EJS solver, run in an embedded QuickJS, so no
//! Node or yt-dlp process is involved.
//!
//! The player script is preprocessed once per player version and cached on disk, along
//! with its compiled bytecode (source and debug info stripped). Loading that takes a
//! fraction of parsing the 4 MB script, so the worker thread can exit soon after each
//! burst of solves and give QuickJS's ~20 MB back instead of holding it all session.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crossbeam_channel::{RecvTimeoutError, Sender};
use rquickjs::{Context, Runtime, qjs};
use tokio::sync::oneshot;

/// yt-dlp/ejs 0.8.0 (Unlicense; bundles meriyah, ISC, and astring, MIT), with the core
/// rebuilt with ejs's 40b7a7d (#81) until a release has it: newer players (92eef845,
/// 05a4ffc0) failed with "not a function" without it.
const LIB: &str = include_str!("../assets/ejs/yt.solver.lib.min.js");
const CORE: &str = include_str!("../assets/ejs/yt.solver.core.min.js");
/// The next one, 0.9.0 (Unlicense; meriyah 7.4.2, astring 1.9.0), by way of Enormeer: the TV
/// clients' scripts need it. A phone uses it for both.
const NEW_LIB: &str = include_str!("../assets/ejs/0.9.0/yt.solver.lib.min.js");
const NEW_CORE: &str = include_str!("../assets/ejs/0.9.0/yt.solver.core.js");
/// What it needs that QuickJS doesn't have: it copies syntax tree nodes, plain data.
const SHIM: &str = "globalThis.structuredClone ??= (x) => JSON.parse(JSON.stringify(x));";
/// A song's resolve and the next one's prefetch solve within seconds of each other.
const IDLE: Duration = Duration::from_secs(20);
/// YouTube rolls out new player versions every few days.
const PLAYER_TTL: Duration = Duration::from_secs(3600);
/// Far longer than preparing a player or a solve takes, even on a slow machine. Nine seconds
/// on a PC are a minute on a cheap phone.
const JS_LIMIT: Duration = Duration::from_secs(if cfg!(target_os = "android") { 180 } else { 60 });
/// How much of its thread's stack a script may use.
const STACK: usize = if cfg!(target_os = "android") { 4 << 20 } else { 64 << 20 };

#[derive(Clone)]
pub struct Player {
    pub id: String,
    pub sts: u32,
}

type Reply<T> = oneshot::Sender<anyhow::Result<T>>;

enum Job {
    Preprocess { base: String, newer: bool, reply: Reply<String> },
    Solve { path: PathBuf, n: Option<String>, sig: Option<String>, reply: Reply<(Option<String>, Option<String>)> },
}

pub struct Solver {
    dir: PathBuf,
    /// The clients' own script: each is answered with challenges for its own.
    script: &'static str,
    /// Prepared with ejs 0.9.0.
    newer: bool,
    worker: Mutex<Option<Sender<Job>>>,
    player: tokio::sync::Mutex<Option<(Player, Instant)>>,
    /// When preparing a player last failed: each song would otherwise download
    /// base.js (~2.5 MB) and preprocess it again.
    failed: Mutex<Option<Instant>>,
}

impl Solver {
    pub fn new(data_dir: &Path) -> Self {
        Self::with(data_dir.join("ejs"), "player_ias.vflset/en_US/base.js", crate::platform::PHONE)
    }

    /// For the TV clients (`tv`).
    pub fn tv(data_dir: &Path) -> Self {
        Self::with(data_dir.join("ejs-tv"), "player_ias_tcl.vflset/en_US/base.js", true)
    }

    fn with(dir: PathBuf, script: &'static str, newer: bool) -> Self {
        Self { dir, script, newer, worker: Mutex::new(None), player: tokio::sync::Mutex::new(None), failed: Mutex::new(None) }
    }

    /// The current player version, preprocessed and ready to solve with.
    pub async fn player(&self, http: &reqwest::Client) -> anyhow::Result<Player> {
        let mut cached = self.player.lock().await;
        if let Some((p, _)) = cached.as_ref().filter(|(_, at)| at.elapsed() < PLAYER_TTL) {
            return Ok(p.clone());
        }
        if self.failed.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(600)) {
            anyhow::bail!("the player couldn't be prepared a moment ago");
        }
        let res = self.prepare(http).await;
        match &res {
            Ok(p) => *cached = Some((p.clone(), Instant::now())),
            Err(_) => *self.failed.lock().unwrap() = Some(Instant::now()),
        }
        res
    }

    async fn prepare(&self, http: &reqwest::Client) -> anyhow::Result<Player> {
        let iframe = http.get("https://www.youtube.com/iframe_api").send().await?.error_for_status()?.text().await?;
        let id = player_id(&iframe).ok_or_else(|| anyhow::anyhow!("no player version in iframe_api"))?;
        let script = self.dir.join(format!("{id}.js"));
        let sts = match std::fs::read_to_string(self.dir.join(format!("{id}.sts"))).ok().and_then(|s| s.trim().parse().ok()) {
            Some(sts) if script.exists() => sts,
            _ => {
                let t = Instant::now();
                let url = format!("https://www.youtube.com/s/player/{id}/{}", self.script);
                let base = http.get(url).send().await?.error_for_status()?.text().await?;
                let sts = signature_timestamp(&base).ok_or_else(|| anyhow::anyhow!("no signatureTimestamp in player {id}"))?;
                let (reply, rx) = oneshot::channel();
                self.send(Job::Preprocess { base, newer: self.newer, reply })?;
                let pre = rx.await?.map_err(|e| e.context(format!("preparing player {id}")))?;
                // Keep only the current player: each is ~4 MB.
                if let Ok(old) = std::fs::read_dir(&self.dir) {
                    for f in old.flatten() {
                        let _ = std::fs::remove_file(f.path());
                    }
                }
                std::fs::create_dir_all(&self.dir)?;
                std::fs::write(&script, pre)?;
                std::fs::write(self.dir.join(format!("{id}.sts")), sts.to_string())?;
                log::info!("player {id} preprocessed in {:?}", t.elapsed());
                sts
            }
        };
        Ok(Player { id, sts })
    }

    /// A player has been prepared, so solving won't wait for a download and preprocess
    /// (an expired one only re-checks the version; a new version is rare).
    pub fn ready(&self) -> bool {
        self.player.try_lock().is_ok_and(|p| p.is_some())
    }

    /// Prepare the current player and load it into the worker ahead of the first song.
    pub async fn warm(&self, http: &reqwest::Client) -> anyhow::Result<()> {
        let player = self.player(http).await?;
        self.solve(&player, None, None).await.map(|_| ())
    }

    pub async fn solve(&self, player: &Player, n: Option<String>, sig: Option<String>) -> anyhow::Result<(Option<String>, Option<String>)> {
        let path = self.dir.join(format!("{}.js", player.id));
        let (reply, rx) = oneshot::channel();
        self.send(Job::Solve { path: path.clone(), n: n.clone(), sig: sig.clone(), reply })?;
        let res = match rx.await {
            Ok(res) => res,
            // The worker hit its idle timeout just as the job arrived; a new one takes it.
            Err(_) => {
                let (reply, rx) = oneshot::channel();
                self.send(Job::Solve { path, n, sig, reply })?;
                rx.await?
            }
        };
        // Which of YouTube's player versions it failed on: a new one can break the solver
        // (#411), and a report's log should say which (#455).
        res.map_err(|e| e.context(format!("player {}", player.id)))
    }

    /// Hand a job to the worker, starting it if it has exited.
    fn send(&self, mut job: Job) -> anyhow::Result<()> {
        let mut worker = self.worker.lock().unwrap();
        if let Some(tx) = worker.as_ref() {
            match tx.send(job) {
                Ok(()) => return Ok(()),
                Err(e) => job = e.0, // it went idle and exited
            }
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        let thread = std::thread::Builder::new().name("jsc".into());
        // Room for what `STACK` lets a script use.
        #[cfg(target_os = "android")]
        let thread = thread.stack_size(8 << 20);
        thread.spawn(move || {
            let mut loaded: Option<(PathBuf, Runtime, Context)> = None;
            loop {
                match rx.recv_timeout(IDLE) {
                    Ok(Job::Preprocess { base, newer, reply }) => {
                        let _ = reply.send(preprocess(&base, newer));
                    }
                    Ok(Job::Solve { path, n, sig, reply }) => {
                        if loaded.as_ref().is_none_or(|(p, ..)| *p != path) {
                            loaded = None;
                            match load(&path) {
                                Ok((rt, ctx)) => loaded = Some((path, rt, ctx)),
                                Err(e) => {
                                    let _ = reply.send(Err(e));
                                    continue;
                                }
                            }
                        }
                        let (_, rt, ctx) = loaded.as_ref().unwrap();
                        watchdog(rt);
                        let _ = reply.send(solve(ctx, n, sig));
                    }
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
                }
            }
        })?;
        tx.send(job).map_err(|_| anyhow::anyhow!("solver thread failed to start"))?;
        *worker = Some(tx);
        Ok(())
    }
}

fn js_err(ctx: &rquickjs::Ctx, e: rquickjs::Error) -> anyhow::Error {
    if matches!(e, rquickjs::Error::Exception) {
        let ex = ctx.catch();
        let msg = ex.as_exception().map(|x| x.to_string()).or_else(|| ex.as_string().and_then(|s| s.to_string().ok()));
        anyhow::anyhow!("js: {}", msg.unwrap_or_else(|| "exception".into()))
    } else {
        anyhow::anyhow!("js: {e}")
    }
}

/// Stop what `rt` runs from now on after `JS_LIMIT`: YouTube's script hanging would
/// otherwise hold up every song's solve for good.
fn watchdog(rt: &Runtime) {
    let deadline = Instant::now() + JS_LIMIT;
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
}

/// Parse the player and extract its solver functions into a standalone script.
fn preprocess(base: &str, newer: bool) -> anyhow::Result<String> {
    let rt = Runtime::new()?;
    rt.set_max_stack_size(STACK);
    watchdog(&rt);
    let ctx = Context::full(&rt)?;
    ctx.with(|ctx| {
        let input = serde_json::json!({"type": "player", "player": base, "output_preprocessed": true, "requests": []});
        let src = if newer {
            format!("{SHIM}\n{NEW_LIB}\nfunction require(name) {{ return lib.lib[name]; }}\n{NEW_CORE}\nJSON.stringify(jsc.default({input}))")
        } else {
            format!("{LIB}\nObject.assign(globalThis, lib);\n{CORE}\nJSON.stringify(jsc({input}))")
        };
        let out: String = ctx.eval(src).map_err(|e| js_err(&ctx, e))?;
        let v: serde_json::Value = serde_json::from_str(&out)?;
        v["preprocessed_player"].as_str().map(str::to_owned).ok_or_else(|| anyhow::anyhow!("solver returned no player: {out:.200}"))
    })
}

fn load(path: &Path) -> anyhow::Result<(Runtime, Context)> {
    let t = std::time::Instant::now();
    let rt = Runtime::new()?;
    rt.set_max_stack_size(STACK);
    watchdog(&rt);
    let ctx = Context::full(&rt)?;
    let cached = path.with_extension("qbc");
    let fresh = match std::fs::read(&cached) {
        Ok(bc) => ctx.with(|ctx| run_bytecode(&ctx, &bc)).inspect_err(|e| log::info!("jsc: cached bytecode unusable ({e:#}); recompiling")).is_err(),
        Err(_) => true,
    };
    if fresh {
        let bc = compile(&std::fs::read_to_string(path)?)?;
        ctx.with(|ctx| run_bytecode(&ctx, &bc))?;
        let _ = std::fs::write(&cached, &bc);
    }
    log::debug!("jsc: loaded solver in {:?}", t.elapsed());
    Ok((rt, ctx))
}

/// Compile the preprocessed solver (a function body that fills `_result`) to bytecode
/// that defines the global `_r`.
fn compile(pre: &str) -> anyhow::Result<Vec<u8>> {
    let rt = Runtime::new()?;
    rt.set_max_stack_size(STACK);
    watchdog(&rt);
    let ctx = Context::full(&rt)?;
    // QuickJS's parser wants a NUL after the source.
    let src = format!("var _r = {{n: null, sig: null}};\n(function (_result) {{\n{pre}\n}})(_r);\n\0");
    ctx.with(|ctx| unsafe {
        let c = ctx.as_raw().as_ptr();
        let flags = (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32;
        let f = qjs::JS_Eval(c, src.as_ptr().cast(), (src.len() - 1) as _, c"solver.js".as_ptr(), flags);
        if qjs::JS_IsException(f) {
            return Err(js_err(&ctx, rquickjs::Error::Exception));
        }
        let mut len = 0;
        let flags = (qjs::JS_WRITE_OBJ_BYTECODE | qjs::JS_WRITE_OBJ_STRIP_SOURCE | qjs::JS_WRITE_OBJ_STRIP_DEBUG) as i32;
        let buf = qjs::JS_WriteObject(c, &mut len, f, flags);
        qjs::JS_FreeValue(c, f);
        anyhow::ensure!(!buf.is_null(), "js: couldn't write bytecode");
        let out = std::slice::from_raw_parts(buf, len as usize).to_vec();
        qjs::js_free(c, buf.cast());
        Ok(out)
    })
}

/// Run bytecode from `compile` in `ctx`.
fn run_bytecode(ctx: &rquickjs::Ctx, bc: &[u8]) -> anyhow::Result<()> {
    unsafe {
        let c = ctx.as_raw().as_ptr();
        let f = qjs::JS_ReadObject(c, bc.as_ptr(), bc.len() as _, qjs::JS_READ_OBJ_BYTECODE as i32);
        if qjs::JS_IsException(f) {
            return Err(js_err(ctx, rquickjs::Error::Exception));
        }
        // Consumes `f`.
        let r = qjs::JS_EvalFunction(c, f);
        if qjs::JS_IsException(r) {
            return Err(js_err(ctx, rquickjs::Error::Exception));
        }
        qjs::JS_FreeValue(c, r);
    }
    Ok(())
}

fn solve(ctx: &Context, n: Option<String>, sig: Option<String>) -> anyhow::Result<(Option<String>, Option<String>)> {
    ctx.with(|ctx| {
        let run = |kind: &str, input: Option<String>| -> anyhow::Result<Option<String>> {
            let Some(input) = input else { return Ok(None) };
            let src = format!("_r.{kind}({})", serde_json::to_string(&input)?);
            let out: String = ctx.eval(src).map_err(|e| js_err(&ctx, e))?;
            Ok(Some(out))
        };
        Ok((run("n", n)?, run("sig", sig)?))
    })
}

/// `player\/5203c085\/` in iframe_api's script.
fn player_id(iframe: &str) -> Option<String> {
    iframe.match_indices("player").find_map(|(i, _)| {
        let rest = iframe[i + 6..].trim_start_matches(['\\', '/']);
        let id = rest.get(..8)?;
        (id.bytes().all(|b| b.is_ascii_hexdigit()) && rest[8..].starts_with(['\\', '/'])).then(|| id.to_owned())
    })
}

/// `signatureTimestamp:20732` (or `sts:20732`) in the player script; `20802001` in the TVs'.
fn signature_timestamp(base: &str) -> Option<u32> {
    ["signatureTimestamp", "sts"].iter().find_map(|key| {
        base.match_indices(key).find_map(|(i, _)| {
            let rest = base[i + key.len()..].trim_start().strip_prefix(':')?.trim_start();
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            matches!(digits.len(), 5 | 8).then(|| digits.parse().ok()).flatten()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_player_id_and_sts() {
        assert_eq!(player_id(r"var a='https:\/\/www.youtube.com\/s\/player\/5203c085\/www-widgetapi.vflset'").as_deref(), Some("5203c085"));
        assert_eq!(signature_timestamp("x={a:1,signatureTimestamp:20732,b:2}"), Some(20732));
        assert_eq!(signature_timestamp("sts:123,sts:20733"), Some(20733));
        assert_eq!(signature_timestamp("{signatureTimestamp:20802001,b:2}"), Some(20802001));
    }

    /// YouTube's scripts of today, prepared and solved with as the app does. Signed out.
    /// `cargo test -- --ignored todays_scripts --nocapture`
    #[tokio::test]
    #[ignore]
    async fn todays_scripts_can_be_solved_with() {
        let dir = std::env::temp_dir().join(format!("umbra-jsc-live-{}", std::process::id()));
        let http = reqwest::Client::new();
        let web = "player_ias.vflset/en_US/base.js";
        for solver in [Solver::with(dir.join("a"), web, false), Solver::with(dir.join("b"), web, true), Solver::tv(&dir)] {
            let t = Instant::now();
            let player = solver.player(&http).await.unwrap();
            let challenge = "AAJAJfQdSswRQIhAKZ1d4K1pP3gX0bT8Yf6hV5n2mQ7cR9sL4wE0uJ3kHxAiBzN8vG1tC6yF2oD5rW7qM9aP4lI0eU3jS8bX6hZ1kT_gA==";
            let (n, sig) = solver.solve(&player, Some("ZdZIqFPQK-Ty8wId".into()), Some(challenge.into())).await.unwrap();
            println!("{} {} sts {}: n {n:?}, signature {} long, in {:?}", solver.script, player.id, player.sts, sig.as_deref().map_or(0, str::len), t.elapsed());
            assert!(n.is_some_and(|n| n != "ZdZIqFPQK-Ty8wId") && sig.is_some_and(|s| s != challenge));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Both versions find their libraries and run in QuickJS: they get as far as telling that
    /// this isn't a player. (The shorthand property is one the newer one's parser copies.)
    #[test]
    fn the_solvers_run_in_quickjs() {
        for newer in [false, true] {
            let e = preprocess("var a = 1, b = {a};", newer).unwrap_err().to_string();
            assert!(e.contains("unexpected structure"), "{newer}: {e}");
        }
    }

    /// A solve that fails says which player version it was, for the log.
    #[tokio::test]
    async fn a_failed_solve_names_the_player() {
        let dir = std::env::temp_dir().join(format!("ytm-solver-test-{}", std::process::id()));
        let player = Player { id: "0badc0de".into(), sts: 0 };
        // No script for it in `dir`: the worker can't load it.
        let e = Solver::new(&dir).solve(&player, Some("abc".into()), None).await.unwrap_err();
        assert!(format!("{e:#}").contains("player 0badc0de"), "{e:#}");
    }
}
