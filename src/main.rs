mod bot;
mod graph;
use crate::bot::*;
use gpui::{prelude::*, *};
use gpui_component::{button::*, input::{Input, InputState}, *};
use std::time::{Duration, Instant};

const LABELS: [&str; 21] = ["Nom", "Déclencheur (ou tape !commande)", "Titre ({username} {tier} {months} {bits} {viewers})", "Sous-titre", "Image ou GIF (fichier ou URL)", "Son (fichier)", "Volume (0-100)", "Durée (s)", "X (0-800)", "Y (0-600)", "Largeur (px)", "Police (nom ou fichier)", "Taille du texte", "Couleur du texte", "Couleur du fond", "Opacité du fond (0-100)", "Alignement (gauche, centre, droite)", "Animation (fondu, pop, glisse)", "Réponse dans le chat", "Requête web (URL)", "Code Node.js"];
const TRIGGERS: [&str; 8] = ["follow", "sub", "resub", "gift", "bits", "raid", "sub-prime", "resub-prime"];
struct Drag;
struct Empty;
impl Render for Empty { fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { div() } }
struct Ui { st: Shared, tab: usize, edit: Option<usize>, off: bool, more: bool, selected: Option<usize>, linking: Option<usize>, node: Entity<InputState>, rule: Vec<Entity<InputState>>, conn: Vec<Entity<InputState>>, minutes: Entity<InputState>, goal: Entity<InputState>, chrono: Option<Instant>, elapsed: Duration, timer: Option<Instant> }

fn input(label: &'static str, v: &str, window: &mut Window, cx: &mut Context<Ui>) -> Entity<InputState> {
    let v = v.to_string();
    cx.new(|cx| { let mut i = InputState::new(window, cx).placeholder(label); i.set_value(v, window, cx); i })
}
fn hms(d: Duration) -> String { let s = d.as_secs(); format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
fn card(title: &str, value: String) -> Div {
    v_flex().gap_2().p_4().w(px(240.)).rounded_lg().border_1().border_color(rgb(0x888888)).child(title.to_string()).child(div().text_3xl().child(value))
}

impl Ui {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let st = Shared::default();
        st.lock().unwrap().cfg = Config::load();
        overlay(st.clone());
        twitch(st.clone());
        follows(st.clone());
        refresher(st.clone());
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() { break; }
        }).detach();
        let c = st.lock().unwrap().cfg.clone();
        let mut conn = vec![input("Pseudo du bot", &c.bot, window, cx), input("Chaîne", &c.channel, window, cx)];
        let token = c.token.clone();
        conn.push(cx.new(|cx| { let mut i = InputState::new(window, cx).placeholder("Jeton OAuth").masked(true); i.set_value(token, window, cx); i }));
        conn.push(input("Client ID de ton application Twitch", &c.client_id, window, cx));
        let rule = LABELS.iter().map(|l| input(l, "", window, cx)).collect();
        Ui { st, tab: 0, edit: None, off: false, more: false, selected: None, linking: None, node: input("Contenu du bloc", "", window, cx), rule, conn, minutes: input("Minutes", "5", window, cx), goal: input("Objectif de subs", "10", window, cx), chrono: None, elapsed: Duration::ZERO, timer: None }
    }
    fn open(&mut self, i: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = i;
        let r = i.and_then(|i| self.st.lock().unwrap().cfg.rules.get(i).cloned()).unwrap_or_default();
        self.off = r.off;
        let v = [r.name, r.trigger, r.alert, r.sub, r.image, r.sound, r.volume, r.secs, r.x, r.y, r.w, r.font, r.size, r.color, r.bg, r.opacity, r.align, r.anim, r.reply, r.url, r.js];
        for (e, v) in self.rule.iter().zip(v) { e.update(cx, |s, cx| s.set_value(v, window, cx)); }
        cx.notify();
    }
    fn form(&self, cx: &App) -> Rule {
        let v = |i: usize| self.rule[i].read(cx).value().trim().to_string();
        Rule { off: self.off, name: v(0), trigger: v(1), alert: v(2), sub: v(3), image: v(4), sound: v(5), volume: v(6), secs: v(7), x: v(8), y: v(9), w: v(10), font: v(11), size: v(12), color: v(13), bg: v(14), opacity: v(15), align: v(16), anim: v(17), reply: v(18), url: v(19), js: v(20) }
    }
    fn set(&self, i: usize, v: String, window: &mut Window, cx: &mut Context<Self>) { self.rule[i].update(cx, |s, cx| s.set_value(v, window, cx)); }
    fn pick(&self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(p))) = rx.await { if let Some(p) = p.first() { let p = p.display().to_string(); let _ = this.update_in(cx, |t, w, cx| t.set(i, p, w, cx)); } }
        }).detach();
    }
    fn field(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let row = h_flex().gap_2().child(div().flex_1().child(Input::new(&self.rule[i])));
        let row = if [4, 5, 11].contains(&i) { row.child(Button::new(("pick", i)).label("Parcourir").on_click(cx.listener(move |t, _, w, cx| t.pick(i, w, cx)))) } else { row };
        v_flex().child(LABELS[i]).child(row)
    }
    fn preview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let r = self.form(cx);
        let (x, y, w) = (r.x.parse::<f32>().unwrap_or(200.), r.y.parse::<f32>().unwrap_or(30.), r.w.parse::<f32>().unwrap_or(400.));
        div().id("prev").relative().w(px(400.)).h(px(300.)).bg(rgb(0x111111))
            .on_drag_move::<Drag>(cx.listener(|t, e: &DragMoveEvent<Drag>, win, cx| {
                let p = e.event.position - e.bounds.origin;
                t.set(8, format!("{}", (f32::from(p.x) * 2.).clamp(0., 800.) as u32), win, cx);
                t.set(9, format!("{}", (f32::from(p.y) * 2.).clamp(0., 600.) as u32), win, cx);
                cx.notify()
            }))
            .child(div().id("box").absolute().left(px(x / 2.)).top(px(y / 2.)).w(px(w / 2.)).p_2().bg(rgb(0x6441a5)).text_color(rgb(0xffffff)).cursor_move()
                .child(r.alert.replace("{username}", "TestUser")).child(r.sub)
                .on_drag(Drag, |_, _, _, cx| cx.new(|_| Empty)))
    }
}

impl Render for Ui {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let url = self.st.lock().unwrap().open.take();
        if let Some(u) = url { cx.open_url(&u); }
        let tabs = h_flex().gap_2().children(["En direct", "Notifs et commandes", "Connexion", "Blueprint"].into_iter().enumerate().map(|(i, n)| {
            let b = Button::new(("tab", i)).label(n).on_click(cx.listener(move |t, _, _, cx| { t.tab = i; cx.notify() }));
            if i == self.tab { b.primary() } else { b }
        }));
        let body = match self.tab {
            3 => self.blueprint(cx),
            0 => {
                let (subs, follows, log) = { let s = self.st.lock().unwrap(); (s.subs, s.follows, s.log.clone()) };
                let run = self.elapsed + self.chrono.map_or(Duration::ZERO, |t| t.elapsed());
                let left = self.timer.map_or(Duration::ZERO, |t| t.saturating_duration_since(Instant::now()));
                let goal = self.goal.read(cx).value().to_string();
                v_flex().gap_3()
                    .child(h_flex().flex_wrap().items_start().gap_3()
                        .child(card("Heure", chrono::Local::now().format("%H:%M:%S").to_string()))
                        .child(card("Chrono", hms(run))
                            .child(Button::new("go").label("Start / pause").on_click(cx.listener(|t, _, _, cx| { match t.chrono.take() { Some(s) => t.elapsed += s.elapsed(), None => t.chrono = Some(Instant::now()) } cx.notify() })))
                            .child(Button::new("rz").label("Remise à zéro").on_click(cx.listener(|t, _, _, cx| { t.chrono = None; t.elapsed = Duration::ZERO; cx.notify() }))))
                        .child(card("Minuteur", hms(left)).child(Input::new(&self.minutes))
                            .child(Button::new("mt").label("Lancer").on_click(cx.listener(|t, _, _, cx| { let m = t.minutes.read(cx).value().parse::<u64>().unwrap_or(0).min(1440); t.timer = Some(Instant::now() + Duration::from_secs(m * 60)); cx.notify() }))))
                        .child(card("Follows (cette session)", follows.to_string()))
                        .child(card("Subs (cette session)", format!("{subs} / {goal}")).child(Input::new(&self.goal))))
                    .children(log.into_iter().map(|l| div().child(l)))
            }
            1 => {
                let rules = self.st.lock().unwrap().cfg.rules.clone();
                h_flex().items_start().gap_4()
                    .child(v_flex().w(px(200.)).gap_1()
                        .child(Button::new("new").primary().label("+ Nouvelle").on_click(cx.listener(|t, _, w, cx| t.open(None, w, cx))))
                        .children(rules.into_iter().enumerate().map(|(i, r)| Button::new(("r", i)).label(format!("{}{}", if r.off { "⏸ " } else { "" }, if r.name.is_empty() { r.trigger } else { r.name })).on_click(cx.listener(move |t, _, w, cx| t.open(Some(i), w, cx))))))
                    .child(v_flex().flex_1().gap_2()
                        .child(Button::new("on").label(if self.off { "Désactivée" } else { "Activée" }).on_click(cx.listener(|t, _, _, cx| { t.off = !t.off; cx.notify() })))
                        .child(div().text_xl().child("1. Quand"))
                        .child(self.field(0, cx)).child(self.field(1, cx))
                        .child(h_flex().flex_wrap().gap_1().children(TRIGGERS.iter().enumerate().map(|(i, n)| Button::new(("tr", i)).label(*n).on_click(cx.listener(move |t, _, w, cx| t.set(1, TRIGGERS[i].into(), w, cx))))))
                        .child(div().text_xl().child("2. À l'écran (glisse la boîte pour la placer)"))
                        .child(self.preview(cx))
                        .children([2, 3, 4, 5].map(|i| self.field(i, cx)))
                        .child(self.field(18, cx))
                        .child(Button::new("more").label(if self.more { "▾ Masquer les options" } else { "▸ Plus d'options" }).on_click(cx.listener(|t, _, _, cx| { t.more = !t.more; cx.notify() })))
                        .children((self.more).then(|| v_flex().gap_2().children([6, 7].map(|i| self.field(i, cx)))
                        .child(div().text_xl().child("Style"))
                        .children((8..18).map(|i| self.field(i, cx)).collect::<Vec<_>>())
                        .child(div().text_xl().child("Actions avancées"))
                        .children([19, 20].map(|i| self.field(i, cx)))))
                        .child(h_flex().gap_2()
                            .child(Button::new("save").primary().label("Enregistrer").on_click(cx.listener(|t, _, _, cx| {
                                let r = t.form(cx);
                                if r.trigger.is_empty() { return; }
                                let mut s = t.st.lock().unwrap();
                                match t.edit.filter(|&i| i < s.cfg.rules.len()) { Some(i) => s.cfg.rules[i] = r, None => { s.cfg.rules.push(r); t.edit = Some(s.cfg.rules.len() - 1) } }
                                s.cfg.save();
                                cx.notify()
                            })))
                            .child(Button::new("test").label("Tester").on_click(cx.listener(|t, _, _, cx| {
                                let (tx, rx) = std::sync::mpsc::channel();
                                fire(&t.st, t.form(cx), "TestUser".into(), "3".into(), "1".into(), tx);
                                let st = t.st.clone();
                                std::thread::spawn(move || for m in rx { st.lock().unwrap().log(format!("(test) {m}")) });
                            })))
                            .child(Button::new("del").danger().label("Supprimer").on_click(cx.listener(|t, _, w, cx| {
                                if let Some(i) = t.edit { let mut s = t.st.lock().unwrap(); if i < s.cfg.rules.len() { s.cfg.rules.remove(i); s.cfg.save(); } }
                                t.open(None, w, cx)
                            })))))
            }
            _ => v_flex().gap_2().max_w(px(420.)).children(self.conn.iter().map(Input::new))
                .child(Button::new("co").primary().label("Enregistrer et connecter").on_click(cx.listener(|t, _, _, cx| {
                    let v: Vec<String> = t.conn.iter().map(|e| e.read(cx).value().trim().to_string()).collect();
                    let mut s = t.st.lock().unwrap();
                    if !v[0].is_empty() { s.cfg.bot = v[0].clone(); }
                    if !v[1].is_empty() { s.cfg.channel = v[1].clone(); }
                    if !v[2].is_empty() && v[2] != s.cfg.token { s.cfg.token = v[2].clone(); s.cfg.refresh.clear(); }
                    s.cfg.client_id = v[3].clone();
                    s.cfg.save();
                })))
                .child(Button::new("tw").primary().label("Connecter Twitch").on_click(cx.listener(|t, _, w, cx| {
                    let id = t.conn[3].read(cx).value().trim().to_string();
                    { let mut s = t.st.lock().unwrap(); s.cfg.client_id = id; s.cfg.save(); }
                    t.conn[2].update(cx, |i, cx| i.set_value(String::new(), w, cx));
                    t.tab = 0;
                    connect(t.st.clone());
                    cx.notify()
                })))
                .child("Overlay OBS (source navigateur 800×600) : http://127.0.0.1:4747")
                .child(Button::new("cp").label("Copier l'URL").on_click(|_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string("http://127.0.0.1:4747".into())))),
        };
        v_flex().size_full().p_4().gap_4().child(tabs).child(div().id("body").flex_1().overflow_y_scroll().child(body))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        gpui_component::init(cx);
        cx.open_window(WindowOptions::default(), |window, cx| {
            let view = cx.new(|cx| Ui::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        }).expect("fenêtre");
    });
}
