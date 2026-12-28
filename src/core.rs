use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io::*, net::*, process::Command, sync::{mpsc, Arc, Mutex}, time::*};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Rule { pub trigger: String, pub reply: String, pub alert: String, pub color: String, pub bg: String, pub size: String, pub secs: String, pub sound: String, pub url: String, pub js: String }

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config { pub bot: String, pub channel: String, pub token: String, pub rules: Vec<Rule> }

fn path() -> std::path::PathBuf { dirs::config_dir().unwrap_or_default().join("notified.json") }
impl Config {
    pub fn load() -> Self { std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    pub fn save(&self) {
        let _ = std::fs::write(path(), serde_json::to_vec_pretty(self).unwrap_or_default());
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(path(), std::fs::Permissions::from_mode(0o600)); }
    }
}

#[derive(Default)]
pub struct State { pub cfg: Config, pub log: Vec<String>, pub subs: u32, n: u64, event: serde_json::Value, sound: String }
pub type Shared = Arc<Mutex<State>>;

impl State { pub fn log(&mut self, s: impl Into<String>) { self.log.insert(0, s.into()); self.log.truncate(50); } }

pub fn fire(st: &Shared, r: Rule, user: String, args: String, tx: mpsc::Sender<String>) {
    let st = st.clone();
    std::thread::spawn(move || {
        let fill = |s: &str| s.replace("{user}", &user).replace("{args}", &args);
        if !r.reply.is_empty() { let _ = tx.send(fill(&r.reply)); }
        if !r.alert.is_empty() || !r.sound.is_empty() {
            let mut s = st.lock().unwrap();
            s.n += 1;
            s.sound = r.sound.clone();
            let or = |v: &str, d: &str| if v.is_empty() { d.to_string() } else { v.to_string() };
            s.event = serde_json::json!({"n": s.n, "text": fill(&r.alert), "color": or(&r.color, "#fff"), "bg": or(&r.bg, "#222"),
                "size": r.size.parse::<u32>().unwrap_or(36), "secs": r.secs.parse::<u32>().unwrap_or(5), "sound": !r.sound.is_empty()});
        }
        if !r.url.is_empty() {
            let enc = |v: &str| v.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
            let url = r.url.replace("{user}", &enc(&user)).replace("{args}", &enc(&args));
            if let Err(e) = ureq::get(&url).timeout(Duration::from_secs(10)).call() { st.lock().unwrap().log(format!("Web : {e}")); }
        }
        if !r.js.is_empty() {
            let out = Command::new("docker").args(["run", "--rm", "--network=none", "--memory=128m", "--cpus=0.5", "--pids-limit=64", "--read-only", "--cap-drop=ALL", "--user=node"])
                .arg("-e").arg(format!("USER={user}")).arg("-e").arg(format!("ARGS={args}"))
                .args(["node:22-alpine", "timeout", "10", "node", "-e", &r.js]).output();
            match out {
                Ok(o) if o.status.success() => { if let Some(l) = String::from_utf8_lossy(&o.stdout).lines().next() { let _ = tx.send(l.to_string()); } }
                Ok(o) => st.lock().unwrap().log(format!("JS : {}", String::from_utf8_lossy(&o.stderr))),
                Err(e) => st.lock().unwrap().log(format!("Docker : {e}")),
            }
        }
    });
}

pub fn overlay(st: Shared) {
    std::thread::spawn(move || {
        let Ok(l) = TcpListener::bind("127.0.0.1:4747") else { return st.lock().unwrap().log("Port 4747 occupé") };
        for mut c in l.incoming().flatten() {
            let _ = c.set_read_timeout(Some(Duration::from_secs(1)));
            let mut buf = [0; 1024];
            let n = c.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let (kind, body) = if req.starts_with("GET /e") {
                let s = st.lock().unwrap();
                ("application/json", if s.n == 0 { br#"{"n":0}"#.to_vec() } else { s.event.to_string().into_bytes() })
            } else if req.starts_with("GET /s") {
                let p = st.lock().unwrap().sound.clone();
                ("application/octet-stream", std::fs::read(p).unwrap_or_default())
            } else { ("text/html", include_bytes!("overlay.html").to_vec()) };
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = c.write_all(&body);
        }
    });
}

pub fn twitch(st: Shared) {
    std::thread::spawn(move || loop {
        if let Err(e) = session(&st) { st.lock().unwrap().log(format!("Twitch : {e}")); }
        std::thread::sleep(Duration::from_secs(5));
    });
}

fn session(st: &Shared) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let c = st.lock().unwrap().cfg.clone();
    if c.bot.is_empty() || c.token.is_empty() || c.channel.is_empty() { return Ok(()); }
    let tcp = TcpStream::connect("irc.chat.twitch.tv:6697")?;
    let mut s = native_tls::TlsConnector::new()?.connect("irc.chat.twitch.tv", tcp)?;
    s.get_ref().set_read_timeout(Some(Duration::from_millis(200)))?;
    let chan = c.channel.trim_start_matches('#').to_lowercase();
    write!(s, "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nPASS oauth:{}\r\nNICK {}\r\nJOIN #{chan}\r\n", c.token.trim_start_matches("oauth:"), c.bot.to_lowercase())?;
    st.lock().unwrap().log(format!("Connexion à #{chan}"));
    let (tx, rx) = mpsc::channel::<String>();
    let mut pending = Vec::new();
    let mut last: HashMap<String, Instant> = HashMap::new();
    loop {
        for m in rx.try_iter() {
            // une réponse ne doit jamais devenir une commande de modération
            let m = m.replace(['\r', '\n'], " ");
            let m = m.trim_start_matches(['/', '.', ' ']);
            write!(s, "PRIVMSG #{chan} :{}\r\n", m.chars().take(450).collect::<String>())?;
        }
        if st.lock().unwrap().cfg.token != c.token || st.lock().unwrap().cfg.channel != c.channel { return Ok(()); }
        let mut buf = [0; 4096];
        match s.read(&mut buf) {
            Ok(0) => return Err("connexion fermée".into()),
            Ok(n) => pending.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.into()),
        }
        while let Some(i) = pending.iter().position(|&b| b == b'\n') {
            let line = String::from_utf8_lossy(&pending.drain(..=i).collect::<Vec<_>>()).trim_end().to_string();
            if line.starts_with("PING") { write!(s, "PONG :tmi.twitch.tv\r\n")?; continue; }
            let (tags, rest) = line.strip_prefix('@').and_then(|l| l.split_once(' ')).unwrap_or(("", &line));
            let tag = |k: &str| tags.split(';').find_map(|t| t.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").to_string();
            let mut user = tag("display-name");
            let (trigger, args) = if rest.contains(" PRIVMSG ") {
                let text = rest.split_once(" :").map_or("", |x| x.1);
                let (cmd, args) = text.split_once(' ').unwrap_or((text, ""));
                if !cmd.starts_with('!') { continue; }
                (cmd.to_lowercase(), args.to_string())
            } else if rest.contains(" USERNOTICE ") {
                let kind = match tag("msg-id").as_str() { "sub" => "sub", "resub" => "resub", "subgift" => "gift", "raid" => "raid", _ => continue };
                if kind != "raid" { st.lock().unwrap().subs += 1; }
                (kind.to_string(), tag("msg-param-recipient-display-name"))
            } else {
                if rest.contains(" NOTICE ") { st.lock().unwrap().log(rest.to_string()); }
                continue;
            };
            if user.is_empty() { user = "quelqu'un".into(); }
            let rule = st.lock().unwrap().cfg.rules.iter().find(|r| r.trigger.to_lowercase() == trigger).cloned();
            if let Some(r) = rule {
                if trigger.starts_with('!') && last.get(&trigger).is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { continue; }
                last.insert(trigger.clone(), Instant::now());
                st.lock().unwrap().log(format!("{user} : {trigger}"));
                fire(st, r, user, args, tx.clone());
            }
        }
    }
}
