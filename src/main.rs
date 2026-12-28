mod bot;
use crate::bot::*;
use gpui::{prelude::*, *};
use gpui_component::{button::*, input::{Input, InputState}, *};
use std::time::{Duration, Instant};

const LABELS: [&str; 14] = ["Déclencheur (!discord, follow, sub, resub, gift, raid, bits)", "Réponse chat", "Texte de l'alerte", "Couleur du texte", "Couleur du fond", "Taille (px)", "Durée (s)", "Fichier son", "Requête web (URL)", "Code Node.js", "Image ou GIF (URL https)", "Animation (fondu, pop, glisse)", "Position (haut, centre, bas)", "Police"];

struct Ui { st: Shared, tab: usize, edit: Option<usize>, rule: Vec<Entity<InputState>>, conn: Vec<Entity<InputState>>, minutes: Entity<InputState>, goal: Entity<InputState>, chrono: Option<Instant>, elapsed: Duration, timer: Option<Instant> }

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
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() { break; }
        }).detach();
        let c = st.lock().unwrap().cfg.clone();
        let mut conn = vec![input("Pseudo du bot", &c.bot, window, cx), input("Chaîne", &c.channel, window, cx)];
        let token = c.token.clone();
        conn.push(cx.new(|cx| { let mut i = InputState::new(window, cx).placeholder("Jeton OAuth").masked(true); i.set_value(token, window, cx); i }));
        let rule = LABELS.iter().map(|l| input(l, "", window, cx)).collect();
        Ui { st, tab: 0, edit: None, rule, conn, minutes: input("Minutes", "5", window, cx), goal: input("Objectif de subs", "10", window, cx), chrono: None, elapsed: Duration::ZERO, timer: None }
    }
    fn open(&mut self, i: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = i;
        let r = i.and_then(|i| self.st.lock().unwrap().cfg.rules.get(i).cloned()).unwrap_or_default();
        let v = [r.trigger, r.reply, r.alert, r.color, r.bg, r.size, r.secs, r.sound, r.url, r.js, r.image, r.anim, r.pos, r.font];
        for (e, v) in self.rule.iter().zip(v) { e.update(cx, |s, cx| s.set_value(v, window, cx)); }
        cx.notify();
    }
    fn form(&self, cx: &App) -> Rule {
        let v = |i: usize| self.rule[i].read(cx).value().trim().to_string();
        Rule { trigger: v(0), reply: v(1), alert: v(2), color: v(3), bg: v(4), size: v(5), secs: v(6), sound: v(7), url: v(8), js: v(9), image: v(10), anim: v(11), pos: v(12), font: v(13) }
    }
}

impl Render for Ui {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = h_flex().gap_2().children(["En direct", "Règles", "Connexion"].into_iter().enumerate().map(|(i, n)| {
            let b = Button::new(("tab", i)).label(n).on_click(cx.listener(move |t, _, _, cx| { t.tab = i; cx.notify() }));
            if i == self.tab { b.primary() } else { b }
        }));
        let body = match self.tab {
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
                        .children(rules.into_iter().enumerate().map(|(i, r)| Button::new(("r", i)).label(r.trigger).on_click(cx.listener(move |t, _, w, cx| t.open(Some(i), w, cx))))))
                    .child(v_flex().flex_1().gap_2()
                        .children(self.rule.iter().zip(LABELS).map(|(e, l)| v_flex().child(l).child(Input::new(e))))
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
                                fire(&t.st, t.form(cx), "TestUser".into(), "test".into(), tx);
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
                    s.cfg.bot = v[0].clone(); s.cfg.channel = v[1].clone(); s.cfg.token = v[2].clone();
                    s.cfg.save();
                })))
                .child("Overlay OBS : http://127.0.0.1:4747"),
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
