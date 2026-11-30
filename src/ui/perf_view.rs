//! The Performance page: a resource list on the left, one large graph on the right.

use super::app::{Hit, Hits};
use super::canvas::{Align, Canvas, Face, R};
use super::theme::{mix, Theme};
use crate::model::format;
use crate::model::perf::{Perf, HISTORY};

const FIXED: [&str; 4] = ["CPU", "Memory", "Disk", "Network"];

/// Graphics adapters follow the four fixed resources.
fn name(which: usize) -> String {
    match FIXED.get(which) {
        Some(n) => n.to_string(),
        None => format!("GPU {}", which - FIXED.len()),
    }
}

fn summary(perf: &Perf, which: usize) -> String {
    match which {
        0 => format!("{:.0}%", perf.cpu),
        1 => format!("{:.0}%  of {}", perf.memory_percent(), format::size_string(perf.memory_total)),
        2 if !perf.disk_available => "Not available".into(),
        2 => format!("{:.0}% active", perf.disk_active),
        3 => format::rate_string(perf.net_send + perf.net_receive),
        _ => perf.gpus().get(which - 4).map_or_else(String::new, |g| format!("{:.0}%", g.percent)),
    }
}

/// Network has no fixed ceiling, so its graph scales to the recent peak.
fn scale(perf: &Perf, which: usize) -> f32 {
    if which == 3 {
        perf.net_history.0.iter().fold(128.0 * 1024.0, |a, &b| f32::max(a, b))
    } else {
        100.0
    }
}

fn graph(c: &Canvas, r: R, perf: &Perf, which: usize, color: u32) {
    let history = match which {
        0 => &perf.cpu_history,
        1 => &perf.memory_history,
        2 => &perf.disk_history,
        3 => &perf.net_history,
        _ => match perf.gpus().get(which - 4) {
            Some(g) => &g.history,
            None => return,
        },
    };
    let top = scale(perf, which);
    c.graph(r, history.0.iter().map(move |v| v / top), HISTORY, color);
}

fn frame(c: &Canvas, r: R, theme: &Theme) {
    c.fill(r, theme.line);
    c.fill(r.inset(1, 1), theme.surface);
    for i in 1..4 {
        c.fill(R::new(r.x + 1, r.y + r.h * i / 4, r.w - 2, 1), mix(theme.surface, theme.line, 0.6));
    }
}

pub struct PerfState {
    pub selected: usize,
    pub per_core: bool,
}

pub fn draw(c: &mut Canvas, area: R, perf: &Perf, theme: &Theme, state: &PerfState, hover: Option<Hit>, hits: &mut Hits) {
    let pad = c.px(16);
    let list_width = if area.w < c.px(620) { c.px(130) } else { c.px(220) };
    let count = FIXED.len() + perf.gpus().len();
    // Rows tighten when a short window has to fit them all.
    let step = c.px(68).min((area.h - pad) / count as i32).max(c.px(46));
    for i in 0..count {
        let r = R::new(area.x + pad, area.y + i as i32 * step, list_width, step - c.px(6));
        let hit = Hit::Resource(i);
        if state.selected == i {
            c.round(r, c.px(8), theme.selected);
        } else if hover == Some(hit) {
            c.round(r, c.px(8), theme.hover);
        }
        let mini = if area.w < c.px(620) { 0 } else { c.px(72) };
        if mini > 0 {
            let g = R::new(r.x + c.px(10), r.y + c.px(12), mini - c.px(10), r.h - c.px(24));
            c.fill(g, theme.line);
            c.fill(g.inset(1, 1), theme.surface);
            graph(c, g.inset(1, 1), perf, i, theme.accent);
        }
        let x = r.x + mini + c.px(12);
        let w = r.right() - x - c.px(8);
        let top = r.y + (r.h - c.px(42)).max(0) / 2;
        c.text(R::new(x, top, w, c.px(22)), &name(i), Face::Strong, theme.text, Align::Left);
        c.text(R::new(x, top + c.px(22), w, c.px(20)), &summary(perf, i), Face::Small, theme.muted, Align::Left);
        hits.push((r, hit));
    }

    let x = area.x + pad * 2 + list_width;
    let w = area.right() - x - pad;
    if w < c.px(120) {
        return;
    }
    let which = if state.selected < count { state.selected } else { 0 };
    c.text(R::new(x, area.y, w / 2, c.px(36)), &name(which), Face::Large, theme.text, Align::Left);
    let device = match which {
        0 => perf.cpu_name.clone(),
        1 => format!("{} installed and usable", format::size_string(perf.memory_total)),
        2 => "Physical disk 0".into(),
        3 if perf.net_name.is_empty() => "No connected adapter".into(),
        3 => perf.net_name.clone(),
        _ => perf.gpus()[which - 4].name.clone(),
    };
    c.text(R::new(x + w / 3, area.y + c.px(8), w - w / 3, c.px(24)), &device, Face::Body, theme.muted, Align::Right);

    let stats = stats(perf, which);
    let columns = (w / c.px(150)).max(1);
    let stats_height = (stats.len() as i32 + columns - 1) / columns * c.px(60);
    let label_y = area.y + c.px(44);
    let caption = match which {
        0 if state.per_core => "% utilisation per logical processor, last 60 samples",
        0 => "% utilisation, last 60 samples",
        1 => "% in use, last 60 samples",
        2 => "% active time, last 60 samples",
        3 => "Send and receive, last 60 samples",
        _ => "% busiest engine, last 60 samples",
    };
    c.text(R::new(x, label_y, w, c.px(20)), caption, Face::Small, theme.muted, Align::Left);
    let peak = if which == 3 { format::rate_string(scale(perf, 3) as u64) } else { "100%".into() };
    let top = label_y + c.px(26);
    let height = (area.bottom() - top - stats_height - c.px(24)).max(c.px(90));
    let plot = R::new(x, top, w, height);

    if which == 0 {
        // Toggle between the overall graph and one per logical processor.
        let text = if state.per_core { "Show overall" } else { "Show each processor" };
        let tw = c.text_width(text, Face::Small) + c.px(20);
        let button = R::new(x + w - tw, label_y - c.px(4), tw, c.px(26));
        let bg = if hover == Some(Hit::PerCore) { theme.hover } else { theme.raised };
        c.round(button, c.px(6), bg);
        c.text(button, text, Face::Small, theme.text, Align::Center);
        hits.push((button, Hit::PerCore));
    } else {
        c.text(R::new(x, label_y, w, c.px(20)), &peak, Face::Small, theme.muted, Align::Right);
    }

    if which == 0 && state.per_core && !perf.cores.is_empty() {
        let n = perf.cores.len() as i32;
        let mut across = 1;
        while across * across < n {
            across += 1;
        }
        let down = (n + across - 1) / across;
        let gap = c.px(6);
        let (cw, ch) = ((plot.w - gap * (across - 1)) / across, (plot.h - gap * (down - 1)) / down);
        for (i, core) in perf.cores.iter().enumerate() {
            let i = i as i32;
            let r = R::new(plot.x + (i % across) * (cw + gap), plot.y + (i / across) * (ch + gap), cw, ch);
            c.fill(r, theme.line);
            c.fill(r.inset(1, 1), theme.surface);
            c.graph(r.inset(1, 1), core.0.iter().map(|v| v / 100.0), HISTORY, theme.accent);
        }
    } else {
        frame(c, plot, theme);
        graph(c, plot.inset(1, 1), perf, which, theme.accent);
    }

    for (i, (label, value)) in stats.iter().enumerate() {
        let i = i as i32;
        let cell = w / columns;
        let sx = x + (i % columns) * cell;
        let sy = plot.bottom() + c.px(16) + (i / columns) * c.px(60);
        c.text(R::new(sx, sy, cell - c.px(8), c.px(18)), label, Face::Small, theme.muted, Align::Left);
        c.text(R::new(sx, sy + c.px(18), cell - c.px(8), c.px(26)), value, Face::Title, theme.text, Align::Left);
    }
}

fn stats(perf: &Perf, which: usize) -> Vec<(&'static str, String)> {
    let size = format::size_string;
    match which {
        0 => vec![
            ("Utilisation", format!("{:.0}%", perf.cpu)),
            ("Base speed", format!("{:.2} GHz", perf.base_mhz as f32 / 1000.0)),
            ("Processes", perf.processes.to_string()),
            ("Threads", perf.threads.to_string()),
            ("Handles", perf.handles.to_string()),
            ("Cores", perf.physical_cores.to_string()),
            ("Logical processors", perf.cores.len().to_string()),
            ("Up time", format::duration(perf.uptime)),
        ],
        1 => vec![
            ("In use", size(perf.memory_used)),
            ("Available", size(perf.memory_total - perf.memory_used)),
            ("Committed", size(perf.committed)),
            ("Commit limit", size(perf.commit_limit)),
            ("Cached", size(perf.cached)),
            ("Paged pool", size(perf.paged_pool)),
            ("Non-paged pool", size(perf.nonpaged_pool)),
        ],
        2 => vec![
            ("Active time", format!("{:.0}%", perf.disk_active)),
            ("Read speed", format::rate_string(perf.disk_read)),
            ("Write speed", format::rate_string(perf.disk_write)),
        ],
        3 => vec![("Send", format::rate_string(perf.net_send)), ("Receive", format::rate_string(perf.net_receive))],
        _ => perf.gpus().get(which - 4).map_or_else(Vec::new, |g| {
            vec![
                ("Utilisation", format!("{:.0}%", g.percent)),
                ("3D", format!("{:.0}%", g.three_d)),
                ("Copy", format!("{:.0}%", g.copy)),
                ("Video decode", format!("{:.0}%", g.video_decode)),
                ("Dedicated memory", size(g.dedicated_used)),
                ("Dedicated total", size(g.dedicated_total)),
                ("Shared memory", size(g.shared_used)),
                ("Shared limit", size(g.shared_total)),
            ]
        }),
    }
}
