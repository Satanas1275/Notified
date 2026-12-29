//! Blueprint : des blocs reliés, exécutés depuis les blocs « Quand ».
use crate::{bot::*, Empty, Ui};
use gpui::{prelude::*, *};
use gpui_component::{button::*, input::Input, *};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::Sender;

pub const KINDS: [&str; 6] = ["Quand", "Message", "Alerte", "Attendre", "Web", "JS"];
const HELP: [&str; 6] = ["!commande, follow, sub, raid…", "Message à envoyer ({user})", "Nom d'une notification", "Secondes", "URL à appeler", "Code Node.js"];

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Node { pub kind: usize, pub text: String, pub x: f32, pub y: f32, pub next: Vec<usize> }

pub fn run(st: &Shared, trigger: &str, user: String, args: String, tier: String, tx: Sender<String>) -> bool {
    let nodes = st.lock().unwrap().cfg.nodes.clone();
    let mut todo: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].kind == 0 && nodes[i].text.trim().eq_ignore_ascii_case(trigger)).collect();
    if todo.is_empty() { return false; }
    let st = st.clone();
    std::thread::spawn(move || {
        let mut seen = vec![false; nodes.len()];
        let mut i = 0;
        while i < todo.len() {
            let n = &nodes[todo[i]];
            if !std::mem::replace(&mut seen[todo[i]], true) {
                let t = n.text.clone();
                let rule = match n.kind {
                    1 => Some(Rule { reply: t, ..Default::default() }),
                    2 => st.lock().unwrap().cfg.rules.iter().find(|r| r.name == t).cloned(),
                    3 => { std::thread::sleep(std::time::Duration::from_secs(t.parse::<u64>().unwrap_or(1).min(600))); None }
                    4 => Some(Rule { url: t, ..Default::default() }),
                    5 => Some(Rule { js: t, ..Default::default() }),
                    _ => None,
                };
                if let Some(r) = rule { fire(&st, r, user.clone(), args.clone(), tier.clone(), tx.clone()); }
                todo.extend(n.next.iter().filter(|&&j| j < nodes.len()));
            }
            i += 1;
        }
    });
    true
}

struct Move(usize);

impl Ui {
    fn graph_edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Vec<Node>)) {
        let mut s = self.st.lock().unwrap();
        f(&mut s.cfg.nodes);
        s.cfg.save();
        cx.notify();
    }

    pub fn blueprint(&mut self, cx: &mut Context<Self>) -> Div {
        let nodes = self.st.lock().unwrap().cfg.nodes.clone();
        let wires: Vec<(f32, f32, f32, f32)> = nodes.iter().flat_map(|a| a.next.iter().filter_map(|&j| nodes.get(j)).map(|b| (a.x + 200., a.y + 30., b.x, b.y + 30.))).collect();
        let add = h_flex().gap_1().children(KINDS.iter().enumerate().map(|(k, name)| Button::new(("add", k)).label(format!("+ {name}")).on_click(cx.listener(move |t, _, _, cx| {
            t.graph_edit(cx, |n| { let c = n.len() as f32; n.push(Node { kind: k, x: 20. + c * 30. % 500., y: 20. + c * 50. % 300., ..Default::default() }) })
        }))));
        let editor = self.selected.filter(|&i| i < nodes.len()).map(|i| h_flex().gap_2()
            .child(HELP[nodes[i].kind.min(5)])
            .child(div().flex_1().child(Input::new(&self.node)))
            .child(Button::new("ok").primary().label("Valider").on_click(cx.listener(move |t, _, _, cx| {
                let v = t.node.read(cx).value().to_string();
                t.graph_edit(cx, |n| if let Some(n) = n.get_mut(i) { n.text = v })
            })))
            .child(Button::new("cut").label("Couper les liens").on_click(cx.listener(move |t, _, _, cx| t.graph_edit(cx, |n| if let Some(n) = n.get_mut(i) { n.next.clear() }))))
            .child(Button::new("rm").danger().label("Supprimer").on_click(cx.listener(move |t, _, _, cx| {
                t.selected = None;
                t.linking = None;
                t.graph_edit(cx, |n| if i < n.len() {
                    n.remove(i);
                    for x in n.iter_mut() { x.next.retain(|&j| j != i); for j in &mut x.next { if *j > i { *j -= 1; } } }
                })
            }))));
        let board = div().id("board").relative().w_full().h(px(480.)).overflow_hidden().bg(rgb(0x15151b))
            .on_drag_move::<Move>(cx.listener(|t, e: &DragMoveEvent<Move>, _, cx| {
                let i = e.drag(cx).0;
                let p = e.event.position - e.bounds.origin;
                if let Some(n) = t.st.lock().unwrap().cfg.nodes.get_mut(i) { n.x = (f32::from(p.x) - 60.).max(0.); n.y = (f32::from(p.y) - 15.).max(0.); }
                cx.notify()
            }))
            .on_drop::<Move>(cx.listener(|t, _, _, cx| t.graph_edit(cx, |_| {})))
            .child(canvas(|_, _, _| {}, move |b, _, window, _| {
                for (x1, y1, x2, y2) in wires {
                    let at = |x, y| b.origin + point(px(x), px(y));
                    let mut p = PathBuilder::stroke(px(2.));
                    p.move_to(at(x1, y1));
                    p.cubic_bezier_to(at(x2, y2), at(x1 + 60., y1), at(x2 - 60., y2));
                    if let Ok(p) = p.build() { window.paint_path(p, rgb(0xa970ff)); }
                }
            }).absolute().size_full())
            .children(nodes.into_iter().enumerate().map(|(i, n)| {
                v_flex().id(("node", i)).absolute().left(px(n.x)).top(px(n.y)).w(px(200.)).p_2().gap_1().rounded_lg().cursor_move()
                    .bg(rgb(if n.kind == 0 { 0x6441a5 } else { 0x2b2b36 })).text_color(rgb(0xffffff))
                    .border_2().border_color(rgb(if self.selected == Some(i) { 0xffffff } else { 0x44444f }))
                    .child(KINDS[n.kind.min(5)])
                    .child(div().text_sm().child(n.text.chars().take(24).collect::<String>()))
                    .child(h_flex().gap_1()
                        .child(Button::new(("sel", i)).label("Modifier").on_click(cx.listener(move |t, _, w, cx| {
                            t.selected = Some(i);
                            let v = t.st.lock().unwrap().cfg.nodes.get(i).map(|n| n.text.clone()).unwrap_or_default();
                            t.node.update(cx, |s, cx| s.set_value(v, w, cx));
                            cx.notify()
                        })))
                        .child(Button::new(("link", i)).label(match self.linking { Some(a) if a != i => "← Ici", Some(_) => "Annuler", None => "Relier →" }).on_click(cx.listener(move |t, _, _, cx| {
                            match t.linking.take() {
                                None => t.linking = Some(i),
                                Some(a) if a != i => t.graph_edit(cx, |n| if a < n.len() && !n[a].next.contains(&i) { n[a].next.push(i) }),
                                _ => {}
                            }
                            cx.notify()
                        }))))
                    .on_drag(Move(i), |_, _, _, cx| cx.new(|_| Empty))
            }));
        v_flex().gap_2().child("Ajoute un « Quand », des actions, puis relie-les.").child(add).children(editor).child(board)
    }
}
