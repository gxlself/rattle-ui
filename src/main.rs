use serde::{Deserialize, Serialize};
use std::{io::{self, BufRead, Write}, process::{Command, Stdio}, collections::HashSet};
use tao::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, window::WindowBuilder};
use wry::WebViewBuilder;
#[derive(Debug, Deserialize, Serialize)]
struct Node { id: u32, component: Component, #[serde(default)] children: Vec<Node> }
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag="type", rename_all="snake_case")]
enum Component { Column { spacing: u32 }, Text { value: String }, Button { label: String } }
#[derive(Deserialize)]
#[serde(tag="type", rename_all="snake_case")]
enum Frame { Render { revision: u32, root: Node } }
#[derive(Deserialize)]
struct Click { target: u32, revision: u32 }
enum Message { Frame(Frame), Click(Click), End }
fn validate(n: &Node, ids: &mut HashSet<u32>, buttons: &mut HashSet<u32>, depth: usize) -> bool {
    if depth > 32 || ids.len() >= 4096 || !ids.insert(n.id) { return false; }
    match &n.component {
        Component::Column { .. } => n.children.iter().all(|c| validate(c, ids, buttons, depth+1)),
        Component::Button { .. } => n.children.is_empty() && buttons.insert(n.id),
        Component::Text { .. } => n.children.is_empty(),
    }
}
fn send(out: &mut impl Write, value: serde_json::Value) -> io::Result<()> {
    writeln!(out, "{}", value)?; out.flush()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let program = args.next().ok_or("usage: rattle-ui PROGRAM [ARGS...]")?;
    let events = EventLoopBuilder::<Message>::with_user_event().build();
    let window = WindowBuilder::new().with_title("RattleUI").build(&events)?;
    let proxy = events.create_proxy();
    let webview = WebViewBuilder::new().with_html(include_str!("ui.html"))
        .with_ipc_handler(move |req| { if let Ok(click) = serde_json::from_str::<Click>(req.body()) { let _ = proxy.send_event(Message::Click(click)); } })
        .build(&window)?;
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let proxy = events.create_proxy();
    std::thread::spawn(move || {
        for line in io::BufReader::new(output).lines() {
            match line { Ok(s) => match serde_json::from_str(&s) { Ok(f) => { if proxy.send_event(Message::Frame(f)).is_err() { return; } }, Err(e) => eprintln!("invalid frame: {e}") }, Err(_) => break }
        }
        let _ = proxy.send_event(Message::End);
    });
    send(&mut input, serde_json::json!({"type":"ready"}))?;
    let mut revision = None;
    let mut buttons = HashSet::new();
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Message::Frame(Frame::Render { revision: r, root })) => {
                let mut next = HashSet::new();
                if revision.map_or(true, |old| r > old) && validate(&root, &mut HashSet::new(), &mut next, 0) {
                    let payload = serde_json::to_string(&root).unwrap();
                    if webview.evaluate_script(&format!("window.renderTree({r}, {payload})")).is_ok() { revision = Some(r); buttons = next; }
                }
            }
            Event::UserEvent(Message::Click(c)) if revision == Some(c.revision) && buttons.contains(&c.target) => {
                if send(&mut input, serde_json::json!({"type":"click","target":c.target,"revision":c.revision})).is_err() { *flow = ControlFlow::Exit; }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(Message::End) => { *flow = ControlFlow::Exit; }
            Event::LoopDestroyed => { let _ = child.kill(); let _ = child.wait(); }
            _ => {}
        }
    });
}
