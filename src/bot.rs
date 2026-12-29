use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io::*, net::*, process::Command, sync::{mpsc, Arc, Mutex}, time::*};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Rule { pub trigger: String, pub reply: String, pub alert: String, pub color: String, pub bg: String, pub size: String, pub secs: String, pub sound: String, pub url: String, pub js: String, pub image: String, pub anim: String, pub font: String, pub name: String, pub off: bool, pub sub: String, pub x: String, pub y: String, pub w: String, pub opacity: String, pub align: String, pub volume: String }

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config { pub bot: String, pub channel: String, pub token: String, pub client_id: String, pub refresh: String, pub rules: Vec<Rule>, pub nodes: Vec<crate::graph::Node> }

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
pub struct State { pub cfg: Config, pub log: Vec<String>, pub open: Option<String>, pub subs: u32, pub follows: u32, chat: Option<mpsc::Sender<String>>, n: u64, event: serde_json::Value, sound: String, image: String, font: String }
pub type Shared = Arc<Mutex<State>>;

impl State { pub fn log(&mut self, s: impl Into<String>) { self.log.insert(0, s.into()); self.log.truncate(50); } }

pub fn fire(st: &Shared, r: Rule, user: String, args: String, tier: String, tx: mpsc::Sender<String>) {
    let st = st.clone();
    std::thread::spawn(move || {
        let fill = |s: &str| { let mut t = s.replace("{user}", &user).replace("{username}", &user).replace("{tier}", &tier); for k in ["{args}", "{months}", "{bits}", "{viewers}"] { t = t.replace(k, &args); } t };
        if !r.reply.is_empty() { let _ = tx.send(fill(&r.reply)); }
        if !r.alert.is_empty() || !r.sound.is_empty() || !r.image.is_empty() {
            let mut s = st.lock().unwrap();
            s.n += 1;
            s.sound = r.sound.clone(); s.image = r.image.clone(); s.font = r.font.clone();
            let or = |v: &str, d: &str| if v.is_empty() { d.to_string() } else { v.to_string() };
            s.event = serde_json::json!({"n": s.n, "text": fill(&r.alert), "color": or(&r.color, "#fff"), "bg": or(&r.bg, "#222"),
                "size": r.size.parse::<u32>().unwrap_or(36), "secs": r.secs.parse::<u32>().unwrap_or(5), "sound": !r.sound.is_empty(), "image": if r.image.starts_with("http") { r.image.clone() } else if r.image.is_empty() { String::new() } else { format!("/i?{}", s.n) },
                "sub": fill(&r.sub), "x": r.x.parse::<u32>().unwrap_or(200), "y": r.y.parse::<u32>().unwrap_or(30), "w": r.w.parse::<u32>().unwrap_or(400),
                "opacity": r.opacity.parse::<u32>().unwrap_or(100), "align": r.align, "volume": r.volume.parse::<u32>().unwrap_or(100), "fontfile": r.font.contains(['/', '\\']), "anim": r.anim, "font": r.font});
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
            } else if req.starts_with("GET /i") || req.starts_with("GET /f") {
                let s = st.lock().unwrap();
                let p = if req.starts_with("GET /i") { s.image.clone() } else { s.font.clone() };
                drop(s);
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
    st.lock().unwrap().chat = Some(tx.clone());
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
                let bits = tag("bits");
                if !bits.is_empty() { ("bits".to_string(), bits) }
                else if cmd.starts_with('!') { (cmd.to_lowercase(), args.to_string()) }
                else { continue }
            } else if rest.contains(" USERNOTICE ") {
                let kind = match tag("msg-id").as_str() { "sub" => "sub", "resub" => "resub", "subgift" => "gift", "raid" => "raid", _ => continue };
                if kind != "raid" { st.lock().unwrap().subs += 1; }
                let mut kind = kind.to_string();
                let prime = format!("{kind}-prime");
                if tag("msg-param-sub-plan") == "Prime" && st.lock().unwrap().cfg.rules.iter().any(|r| !r.off && r.trigger == prime) { kind = prime; }
                let arg = if kind == "gift" { tag("msg-param-recipient-display-name") } else if kind == "raid" { tag("msg-param-viewerCount") } else { tag("msg-param-cumulative-months") };
                (kind, arg)
            } else {
                if rest.contains(" NOTICE ") { st.lock().unwrap().log(rest.to_string()); }
                continue;
            };
            if user.is_empty() { user = "quelqu'un".into(); }
            let rule = st.lock().unwrap().cfg.rules.iter().find(|r| !r.off && r.trigger.to_lowercase() == trigger).cloned();
            let in_graph = st.lock().unwrap().cfg.nodes.iter().any(|n| n.kind == 0 && n.text.trim().eq_ignore_ascii_case(&trigger));
            if rule.is_some() || in_graph {
                if trigger.starts_with('!') && last.get(&trigger).is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { continue; }
                last.insert(trigger.clone(), Instant::now());
                st.lock().unwrap().log(format!("{user} : {trigger}"));
                let tier = match tag("msg-param-sub-plan").as_str() { "2000" => "2", "3000" => "3", "Prime" => "Prime", _ => "1" }.to_string();
                crate::graph::run(st, &trigger, user.clone(), args.clone(), tier.clone(), tx.clone());
                if let Some(r) = rule { fire(st, r, user, args, tier, tx.clone()); }
            }
        }
    }
}

pub fn follows(st: Shared) {
    std::thread::spawn(move || loop {
        if let Err(e) = eventsub(&st) { st.lock().unwrap().log(format!("Follows : {e}")); }
        std::thread::sleep(Duration::from_secs(15));
    });
}

fn json(r: ureq::Response) -> std::result::Result<serde_json::Value, Box<dyn std::error::Error>> { Ok(serde_json::from_reader(r.into_reader())?) }

fn eventsub(st: &Shared) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let c = st.lock().unwrap().cfg.clone();
    if c.token.is_empty() || c.channel.is_empty() { return Ok(()); }
    let token = c.token.trim_start_matches("oauth:");
    let me = json(ureq::get("https://id.twitch.tv/oauth2/validate").set("Authorization", &format!("OAuth {token}")).timeout(Duration::from_secs(10)).call()?)?;
    if !me["scopes"].as_array().is_some_and(|a| a.iter().any(|s| s == "moderator:read:followers")) { return Err("le jeton n'a pas le droit moderator:read:followers".into()); }
    let id = me["client_id"].as_str().unwrap_or_default();
    let auth = format!("Bearer {token}");
    let chan = c.channel.trim_start_matches('#').to_lowercase();
    let users = json(ureq::get("https://api.twitch.tv/helix/users").query("login", &chan).set("Authorization", &auth).set("Client-Id", id).timeout(Duration::from_secs(10)).call()?)?;
    let broadcaster = users["data"][0]["id"].as_str().ok_or("chaîne introuvable")?.to_string();
    let (mut ws, _) = tungstenite::connect("wss://eventsub.wss.twitch.tv/ws")?;
    if let tungstenite::stream::MaybeTlsStream::NativeTls(s) = ws.get_ref() { s.get_ref().set_read_timeout(Some(Duration::from_secs(30)))?; }
    loop {
        let msg = ws.read()?;
        {
            let s = st.lock().unwrap();
            if s.cfg.token != c.token || s.cfg.channel != c.channel { return Ok(()); }
        }
        if !msg.is_text() { continue; }
        let v: serde_json::Value = serde_json::from_str(msg.to_text()?)?;
        match v["metadata"]["message_type"].as_str() {
            Some("session_welcome") => {
                let body = serde_json::json!({"type": "channel.follow", "version": "2",
                    "condition": {"broadcaster_user_id": broadcaster, "moderator_user_id": me["user_id"]},
                    "transport": {"method": "websocket", "session_id": v["payload"]["session"]["id"]}});
                ureq::post("https://api.twitch.tv/helix/eventsub/subscriptions").set("Authorization", &auth).set("Client-Id", id)
                    .set("Content-Type", "application/json").timeout(Duration::from_secs(8)).send_string(&body.to_string())?;
                st.lock().unwrap().log("Follows : abonné aux événements");
            }
            Some("notification") => {
                let user = v["payload"]["event"]["user_name"].as_str().unwrap_or("quelqu'un").to_string();
                let (rule, tx) = {
                    let mut s = st.lock().unwrap();
                    s.follows += 1;
                    s.log(format!("{user} : follow"));
                    (s.cfg.rules.iter().find(|r| !r.off && r.trigger.eq_ignore_ascii_case("follow")).cloned(), s.chat.clone())
                };
                let tx = tx.unwrap_or_else(|| mpsc::channel().0);
                crate::graph::run(st, "follow", user.clone(), String::new(), String::new(), tx.clone());
                if let Some(r) = rule { fire(st, r, user, String::new(), String::new(), tx); }
            }
            Some("session_reconnect") => return Ok(()),
            _ => {}
        }
    }
}

const OAUTH: &str = "https://id.twitch.tv/oauth2/";
const SCOPES: &str = "chat:read chat:edit moderator:read:followers";

fn store(st: &Shared, v: &serde_json::Value) {
    let mut s = st.lock().unwrap();
    s.cfg.token = v["access_token"].as_str().unwrap_or_default().into();
    s.cfg.refresh = v["refresh_token"].as_str().unwrap_or_default().into();
    s.cfg.save();
}

/// Connexion par code d'appareil : pas de secret à embarquer.
pub fn connect(st: Shared) {
    std::thread::spawn(move || {
        let run = || -> std::result::Result<(), Box<dyn std::error::Error>> {
            let id = st.lock().unwrap().cfg.client_id.clone();
            let d = json(ureq::post(&format!("{OAUTH}device")).send_form(&[("client_id", &id), ("scopes", SCOPES)])?)?;
            {
                let mut s = st.lock().unwrap();
                s.open = d["verification_uri"].as_str().map(String::from);
                s.log(format!("Autorise le compte du bot dans le navigateur, code {}", d["user_code"].as_str().unwrap_or("?")));
            }
            let code = d["device_code"].as_str().ok_or("pas de code")?;
            for _ in 0..d["expires_in"].as_u64().unwrap_or(600) / 5 {
                std::thread::sleep(Duration::from_secs(5));
                let r = ureq::post(&format!("{OAUTH}token")).send_form(&[("client_id", &id), ("device_code", code), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")]);
                let Ok(r) = r else { continue };
                store(&st, &json(r)?);
                let token = st.lock().unwrap().cfg.token.clone();
                let me = json(ureq::get(&format!("{OAUTH}validate")).set("Authorization", &format!("OAuth {token}")).call()?)?;
                let login = me["login"].as_str().unwrap_or_default().to_string();
                let mut s = st.lock().unwrap();
                if s.cfg.bot.is_empty() { s.cfg.bot = login.clone(); }
                if s.cfg.channel.is_empty() { s.cfg.channel = login.clone(); }
                s.cfg.save();
                s.log(format!("Connecté : {login}"));
                return Ok(());
            }
            Err("code expiré".into())
        };
        if let Err(e) = run() { st.lock().unwrap().log(format!("Connexion Twitch : {e}")); }
    });
}

pub fn refresher(st: Shared) {
    std::thread::spawn(move || loop {
        let c = st.lock().unwrap().cfg.clone();
        let mut wait = 3 * 3600;
        if !c.refresh.is_empty() {
            let r = ureq::post(&format!("{OAUTH}token")).timeout(Duration::from_secs(10))
                .send_form(&[("client_id", &c.client_id), ("refresh_token", &c.refresh), ("grant_type", "refresh_token")]);
            match r.map_err(Into::into).and_then(json) {
                Ok(v) => store(&st, &v),
                Err(e) => { st.lock().unwrap().log(format!("Jeton : {e}")); wait = 60; }
            }
        }
        std::thread::sleep(Duration::from_secs(wait));
    });
}
