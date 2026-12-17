#![recursion_limit = "256"]
mod capture;
mod config;
mod cursor;
mod motion;
mod nis_coeff;
mod osd;
mod pacing;
mod render;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::BOOL,
};

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    unsafe {
        let mut buf = [0; 512];
        if IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
            && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
        {
            let n = GetWindowTextW(hwnd, &mut buf);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if n > 0 && pid != std::process::id() {
                let list = &mut *(data.0 as *mut Vec<Value>);
                list.push(json!({"title":String::from_utf16_lossy(&buf[..n as usize]),"hwnd":(hwnd.0 as usize).to_string(),"pid":pid}));
            }
        }
    }
    BOOL(1)
}

type State = Arc<Mutex<Value>>;
#[derive(Default)]
struct Host {
    labels: Arc<Mutex<[String; 3]>>,
    state: State,
    hide: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Host {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        *self.state.lock().unwrap() = json!({"state":"idle"});
    }
    fn command(&mut self, r: &Value) -> Result<Value> {
        if let Some(labels) = r
            .get("preview")
            .and_then(|v| serde_json::from_value::<[String; 3]>(v.clone()).ok())
        {
            *self.labels.lock().unwrap() = labels;
        }
        match r["command"].as_str().context("missing command")? {
            "hello" => return Ok(json!({"protocol":1,"engine":"fluxscale-engine"})),
            "list_windows" => {
                let mut list = Vec::<Value>::new();
                unsafe {
                    EnumWindows(Some(collect), LPARAM(&mut list as *mut _ as isize))?;
                }
                return Ok(json!({"windows":list}));
            }
            "start" => {
                ensure!(
                    self.worker.as_ref().is_none_or(|w| w.is_finished()),
                    "engine.active"
                );
                let handle = r["hwnd"].as_str().context("hwnd")?.parse::<usize>()?;
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(HWND(handle as _), Some(&mut pid));
                }
                ensure!(
                    pid != 0 && pid != std::process::id() && Some(pid as u64) == r["pid"].as_u64(),
                    "engine.closed"
                );
                let labels = self.labels.clone();
                let mut options = config::Config::parse(&r);
                self.stop.store(false, Ordering::Release);
                self.pause.store(false, Ordering::Release);
                self.hide.store(false, Ordering::Release);
                let hide = self.hide.clone();
                let pause = self.pause.clone();
                let stop = self.stop.clone();
                let state = self.state.clone();
                *state.lock().unwrap() = json!({"state":"starting"});
                self.worker = Some(thread::spawn(move || {
                    let mut retries = 0;
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        loop {
                            let result = render::run(
                                handle,
                                &mut options,
                                &stop,
                                &pause,
                                &state,
                                &labels,
                                &hide,
                            );
                            options.initial_start = false;
                            let Err(ref failure) = result else {
                                break result;
                            };
                            let msg = failure.to_string();
                            if msg != "engine.resize" {
                                if retries >= 2
                                    || ![
                                        "engine.timeout",
                                        "engine.noFrames",
                                        "engine.lost",
                                        "engine.surface",
                                        "engine.capture",
                                    ]
                                    .iter()
                                    .any(|s| msg.starts_with(s))
                                {
                                    break result;
                                }
                                retries += 1;
                                eprintln!("Recovery {retries}/2: {failure:#}");
                            }
                            *state.lock().unwrap() = json!({"state":"resuming"});
                            // Wait for a stable client size before allocating the next texture ring.
                            let mut last = None;
                            let mut stable = 0;
                            while stable < 4 {
                                if stop.load(Ordering::Acquire) {
                                    return Ok(());
                                }
                                thread::sleep(std::time::Duration::from_millis(50));
                                let mut current = 0;
                                let mut rect = windows::Win32::Foundation::RECT::default();
                                let hwnd = HWND(handle as _);
                                unsafe {
                                    GetWindowThreadProcessId(hwnd, Some(&mut current));
                                    if current != pid || GetClientRect(hwnd, &mut rect).is_err() {
                                        return Ok(());
                                    }
                                    if IsIconic(hwnd).as_bool()
                                        || rect.right <= 0
                                        || rect.bottom <= 0
                                    {
                                        stable = 0;
                                        continue;
                                    }
                                }
                                let size = (rect.right, rect.bottom);
                                stable = if last == Some(size) { stable + 1 } else { 0 };
                                last = Some(size);
                            }
                        }
                    }));
                    *state.lock().unwrap() = match result {
                        Ok(Ok(())) => json!({"state":"idle"}),
                        Ok(Err(e)) => json!({"state":"error","message":format!("{e:#}")}),
                        Err(_) => {
                            json!({"state":"error","message":"engine.gpuError"})
                        }
                    };
                }));
            }
            "toggle_osd" => {
                self.hide.fetch_xor(true, Ordering::AcqRel);
            }
            "toggle_pause" => {
                ensure!(
                    self.worker.as_ref().is_some_and(|w| !w.is_finished()),
                    "engine.inactive"
                );
                self.pause.fetch_xor(true, Ordering::AcqRel);
            }
            "status" => {}
            "stop" | "shutdown" => self.stop(),
            other => bail!("unknown command: {other}"),
        }
        Ok(self.state.lock().unwrap().clone())
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}
fn main() -> Result<()> {
    use windows::Win32::System::WinRT::*;
    // Keep the MTA alive across capture worker restarts.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    if std::env::args().nth(1).as_deref() == Some("--benchmark") {
        return render::benchmark::benchmark(std::env::args().nth(2));
    }
    let mut host = Host::default();
    host.stop();
    let mut out = io::stdout().lock();
    writeln!(out, "{}", json!({"event":"ready","protocol":1}))?;
    out.flush()?;
    for line in io::stdin().lock().lines() {
        let r: Value = serde_json::from_str(&line?).unwrap_or_default();
        let reply = match host.command(&r) {
            Ok(result) => json!({"id":r["id"],"ok":true,"result":result}),
            Err(e) => json!({"id":r["id"],"ok":false,"error":{"message":format!("{e:#}")}}),
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
        if r["command"] == "shutdown" {
            break;
        }
    }
    Ok(())
}
