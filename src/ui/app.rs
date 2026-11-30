//! Application state, layout, drawing and input. Nothing here opens a menu or a
//! dialog; input returns an `Effect` for the window to run.

use super::live_icon::{Gauge, IconMode};
use super::canvas::{start_gdiplus, Align, Canvas, Face, Fonts, R};
use super::pages::{columns, Column, Data, Field, Item, Page, Row, View};
use super::perf_view::{self, PerfState};
use super::theme::{mix, system_prefers_dark, Theme};
use crate::model::actions::Target;
use crate::model::netuse::NetMonitor;
use crate::model::perf::Perf;
use crate::model::processes::{Category, Sampler};
use crate::model::{services, startup, users};
use crate::sys::{wide, Key};
use std::collections::HashMap;
use std::rc::Rc;
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ExtractIconExW;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

const SETTINGS: &str = r"Software\Mote";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Primary,
    Secondary,
    RunTask,
    AddStartup,
    Options,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Nav(Page),
    Button(Button),
    Search,
    ClearSearch,
    Column(Field),
    Row(usize),
    Chevron(usize),
    ScrollTrack,
    ScrollThumb,
    Resource(usize),
    PerCore,
}

pub type Hits = Vec<(R, Hit)>;

/// Work that has to happen outside the state borrow.
pub enum Effect {
    None,
    Primary,
    Secondary,
    RunTask,
    AddStartup,
    OptionsMenu(i32, i32),
    ContextMenu(i32, i32),
    Refresh,
    Paste,
}

pub struct Settings {
    /// 0 follows Windows, 1 light, 2 dark.
    pub theme: u32,
    pub speed_ms: u32,
    pub on_top: bool,
    pub icon: IconMode,
    pub gpu_column: bool,
    pub net_column: bool,
}

pub struct App {
    pub data: Data,
    pub view: View,
    pub page: Page,
    pub filter: String,
    /// The search box has the keyboard: it shows a caret and Delete is ignored.
    pub searching: bool,
    sort: [(Field, bool); 6],
    selected: Option<u64>,
    scroll: i32,
    pub theme: Theme,
    pub settings: Settings,
    pub fonts: Fonts,
    pub perf: Perf,
    perf_state: PerfState,
    sampler: Sampler,
    hits: Hits,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    drag: Option<(i32, i32)>,
    icons: HashMap<Rc<str>, HICON>,
    pub width: i32,
    pub height: i32,
    pub windows11: bool,
    pub elevated: bool,
    pub ephemeral: bool,
    visible_rows: i32,
    row_height: i32,
    net: Option<NetMonitor>,
    net_tick: u64,
    wheel: i32,
    /// What the window icon currently depicts.
    pub icon_shown: Option<Gauge>,
}

fn default_sort(page: Page) -> (Field, bool) {
    match page {
        Page::Processes | Page::Users => (Field::Memory, true),
        _ => (Field::Name, false),
    }
}

impl App {
    pub fn new(dpi: u32, windows11: bool, page: Option<Page>, dark: Option<bool>) -> App {
        start_gdiplus();
        let key = Key::open(HKEY_CURRENT_USER, SETTINGS, false);
        let read = |name: &str, fallback: u32| key.as_ref().and_then(|k| k.dword(name)).unwrap_or(fallback);
        let settings = Settings {
            theme: match dark {
                Some(true) => 2,
                Some(false) => 1,
                None => read("Theme", 0),
            },
            speed_ms: read("SpeedMs", 1000),
            on_top: read("OnTop", 0) != 0,
            icon: IconMode::from(read("Icon", 0)),
            gpu_column: read("GpuColumn", 0) != 0,
            net_column: read("NetColumn", 0) != 0,
        };
        let stored = Page::ALL[read("Page", 0) as usize % Page::ALL.len()];
        let ephemeral = page.is_some() || dark.is_some();
        let mut app = App {
            data: Data::default(),
            view: View::default(),
            page: page.unwrap_or(stored),
            filter: String::new(),
            searching: false,
            sort: Page::ALL.map(default_sort),
            selected: None,
            scroll: 0,
            theme: Theme::new(false),
            settings,
            fonts: Fonts::new(dpi, windows11),
            perf: Perf::new(),
            perf_state: PerfState { selected: 0, per_core: false },
            sampler: Sampler::default(),
            hits: Vec::new(),
            hover: None,
            pressed: None,
            drag: None,
            icons: HashMap::new(),
            width: 0,
            height: 0,
            windows11,
            elevated: crate::model::actions::is_elevated(),
            ephemeral,
            visible_rows: 1,
            row_height: 1,
            net: None,
            net_tick: 0,
            wheel: 0,
            icon_shown: None,
        };
        app.apply_theme();
        app.reload_page_data();
        app.refresh();
        app
    }

    pub fn save(&self) {
        if self.ephemeral {
            return;
        }
        if let Some(key) = Key::create(HKEY_CURRENT_USER, SETTINGS) {
            key.set_dword("Theme", self.settings.theme);
            key.set_dword("SpeedMs", self.settings.speed_ms);
            key.set_dword("OnTop", self.settings.on_top as u32);
            key.set_dword("Icon", self.settings.icon as u32);
            key.set_dword("GpuColumn", self.settings.gpu_column as u32);
            key.set_dword("NetColumn", self.settings.net_column as u32);
            key.set_dword("Page", Page::ALL.iter().position(|&p| p == self.page).unwrap_or(0) as u32);
        }
    }

    pub fn dark(&self) -> bool {
        match self.settings.theme {
            1 => false,
            2 => true,
            _ => system_prefers_dark(),
        }
    }

    pub fn apply_theme(&mut self) {
        self.theme = Theme::new(self.dark());
    }

    /// Lists that change rarely are read when their page opens, not every tick.
    pub fn reload_page_data(&mut self) {
        self.data.services = if self.page == Page::Services { services::list() } else { Vec::new() };
        self.data.startup = if self.page == Page::Startup { startup::list() } else { Vec::new() };
        self.data.sessions = if self.page == Page::Users { users::list() } else { Vec::new() };
    }

    /// One timer tick.
    pub fn refresh(&mut self) {
        // Performance counters always run so graphs have history when opened.
        self.perf.refresh();
        let lists_processes = matches!(self.page, Page::Processes | Page::Details | Page::Users);
        let column = self.settings.gpu_column && lists_processes;
        self.perf.watch_gpu(column || self.page == Page::Performance);
        // Tracing runs only while its column can be seen, and needs administrator rights.
        let network = self.settings.net_column && self.elevated && lists_processes;
        if !network {
            self.net = None;
        } else if self.net.is_none() {
            self.net = NetMonitor::start();
            self.net_tick = 0;
        }
        match self.page {
            Page::Processes | Page::Details | Page::Users => {
                self.sampler.refresh(&mut self.data.processes);
                if column {
                    for p in &mut self.data.processes {
                        p.gpu = self.perf.gpu_of(p.pid);
                    }
                }
                if let Some(net) = &self.net {
                    let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
                    let elapsed = now.saturating_sub(self.net_tick).max(1);
                    let bytes = net.take();
                    // The first reading has no interval to divide by.
                    if self.net_tick != 0 {
                        for p in &mut self.data.processes {
                            p.network = bytes.get(&p.pid).map_or(0, |&b| b * 1000 / elapsed);
                        }
                    }
                    self.net_tick = now;
                }
            }
            Page::Services => self.data.services = services::list(),
            _ => {}
        }
        self.rebuild();
    }

    fn sort_slot(&self) -> usize {
        Page::ALL.iter().position(|&p| p == self.page).unwrap_or(0)
    }

    pub fn rebuild(&mut self) {
        let (field, descending) = self.sort[self.sort_slot()];
        self.view.build(self.page, &mut self.data, &self.filter, field, descending);
        self.clamp_scroll();
    }

    pub fn set_page(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        self.page = page;
        self.filter.clear();
        self.searching = false;
        self.scroll = 0;
        self.reload_page_data();
        self.refresh();
    }

    /// While minimised only the two figures on the icon are read.
    pub fn refresh_for_icon(&mut self) {
        self.perf.watch_gpu(false);
        self.perf.refresh_for_icon();
    }

    /// The picture the icon should show, only when it differs from the current one.
    pub fn icon_change(&mut self) -> Option<Option<Gauge>> {
        let wanted = Gauge::new(self.settings.icon, self.perf.cpu, self.perf.memory_percent());
        (wanted != self.icon_shown).then(|| {
            self.icon_shown = wanted;
            wanted
        })
    }

    pub fn toggle_gpu_column(&mut self) {
        self.settings.gpu_column = !self.settings.gpu_column;
        if !self.settings.gpu_column {
            self.forget_sort(Field::Gpu);
        }
        self.refresh();
    }

    pub fn toggle_net_column(&mut self) {
        self.settings.net_column = !self.settings.net_column;
        if !self.settings.net_column {
            self.forget_sort(Field::Network);
        }
        self.refresh();
    }

    /// Whether a column is switched on; most always are.
    fn shows(&self, field: Field) -> bool {
        match field {
            Field::Gpu => self.settings.gpu_column,
            Field::Network => self.settings.net_column && self.elevated,
            _ => true,
        }
    }

    /// Nothing may stay sorted by a column that is no longer there.
    fn forget_sort(&mut self, field: Field) {
        for (slot, page) in self.sort.iter_mut().zip(Page::ALL) {
            if slot.0 == field {
                *slot = default_sort(page);
            }
        }
    }

    /// Ends the network trace; Windows keeps it running otherwise.
    pub fn shutdown(&mut self) {
        self.net = None;
        self.save();
    }

    /// Shows the startup list with the named entry chosen.
    pub fn show_startup(&mut self, name: &str) {
        self.set_page(Page::Startup);
        self.filter.clear();
        self.reload_page_data();
        self.rebuild();
        let data = &self.data;
        self.selected = self
            .view
            .rows
            .iter()
            .find(|r| matches!(r.item, Item::Startup(i) if data.startup[i].name == name))
            .map(|r| r.key);
        self.reveal_selection();
    }

    pub fn selected_index(&self) -> Option<usize> {
        let key = self.selected?;
        self.view.rows.iter().position(|r| r.key == key)
    }

    pub fn selected_row(&self) -> Option<Row> {
        let row = self.view.rows[self.selected_index()?];
        (!matches!(row.item, Item::Header(..))).then_some(row)
    }

    /// The processes an action on this row applies to.
    pub fn targets(&self, row: &Row) -> Vec<Target> {
        match row.item {
            Item::Process(i) => vec![Target::from(&self.data.processes[i])],
            Item::Group(g) => self.data.groups[g].members.iter().map(|&i| Target::from(&self.data.processes[i])).collect(),
            _ => Vec::new(),
        }
    }

    pub fn is_system(&self, target: Target) -> bool {
        self.data
            .processes
            .iter()
            .any(|p| Target::from(p) == target && p.category() == Category::Windows)
    }

    pub fn go_to_details(&mut self, pid: u32) {
        self.set_page(Page::Details);
        self.selected = self.data.processes.iter().find(|p| p.pid == pid).map(|p| p.key());
        self.reveal_selection();
    }

    pub fn toggle_expanded(&mut self, key: u64) {
        if !self.view.expanded.remove(&key) {
            self.view.expanded.insert(key);
        }
        self.rebuild();
    }

    fn clamp_scroll(&mut self) {
        let max = (self.view.rows.len() as i32 - self.visible_rows).max(0) * self.row_height;
        self.scroll = self.scroll.clamp(0, max);
    }

    fn reveal_selection(&mut self) {
        if let Some(i) = self.selected_index() {
            let top = i as i32 * self.row_height;
            let page = self.visible_rows.max(1) * self.row_height;
            if top < self.scroll {
                self.scroll = top;
            } else if top + self.row_height > self.scroll + page {
                self.scroll = top + self.row_height - page;
            }
            self.clamp_scroll();
        }
    }

    // ---- actions offered by the header buttons ---------------------------

    /// Labels of the two page buttons, `None` when they do not apply.
    pub fn page_buttons(&self) -> (Option<&'static str>, Option<&'static str>) {
        let row = self.selected_row();
        match self.page {
            Page::Processes | Page::Details => (Some("End task"), None),
            Page::Users => match row.map(|r| r.item) {
                Some(Item::Process(_)) => (Some("End task"), None),
                _ => (Some("Sign off"), Some("Disconnect")),
            },
            Page::Startup => {
                let enabled = matches!(row.map(|r| r.item), Some(Item::Startup(i)) if self.data.startup[i].enabled);
                (Some(if enabled { "Disable" } else { "Enable" }), None)
            }
            Page::Services => (Some("Restart"), {
                let running = matches!(row.map(|r| r.item), Some(Item::Service(i)) if self.data.services[i].state == 4);
                Some(if running { "Stop" } else { "Start" })
            }),
            Page::Performance => (None, None),
        }
    }

    // ---- drawing ----------------------------------------------------------

    fn icon_for(&mut self, path: &Rc<str>) -> HICON {
        if path.is_empty() {
            return std::ptr::null_mut();
        }
        // Extracted only for rows that reach the screen, once per program.
        *self.icons.entry(path.clone()).or_insert_with(|| {
            let mut icon: HICON = std::ptr::null_mut();
            unsafe { ExtractIconExW(wide(path).as_ptr(), 0, std::ptr::null_mut(), &mut icon, 1) };
            icon
        })
    }

    pub fn paint(&mut self, dc: windows_sys::Win32::Graphics::Gdi::HDC) {
        // Fonts are borrowed by the canvas, so lend them out for the duration.
        let fonts = std::mem::replace(&mut self.fonts, Fonts::new(96, self.windows11));
        let mut hits = std::mem::take(&mut self.hits);
        hits.clear();
        {
            let mut c = Canvas::new(dc, &fonts);
            self.draw(&mut c, &mut hits);
        }
        self.hits = hits;
        self.fonts = fonts;
    }

    fn draw(&mut self, c: &mut Canvas, hits: &mut Hits) {
        let t = self.theme;
        let narrow = self.width < c.px(760);
        let nav = if narrow { c.px(56) } else { c.px(196) };
        c.fill(R::new(0, 0, nav, self.height), t.nav);
        c.fill(R::new(nav, 0, self.width - nav, self.height), t.surface);
        self.draw_nav(c, nav, narrow, hits);

        let area = R::new(nav, 0, self.width - nav, self.height);
        let header = self.draw_header(c, area, hits);
        let body = R::new(area.x, header, area.w, self.height - header);
        if self.page == Page::Performance {
            let inner = R::new(body.x, body.y + c.px(4), body.w, body.h - c.px(4));
            perf_view::draw(c, inner, &self.perf, &t, &self.perf_state, self.hover, hits);
        } else {
            self.draw_table(c, body, hits);
        }
    }

    fn draw_nav(&mut self, c: &mut Canvas, width: i32, narrow: bool, hits: &mut Hits) {
        let t = self.theme;
        let mut y = c.px(12);
        for page in Page::ALL {
            let r = R::new(c.px(8), y, width - c.px(16), c.px(38));
            let hit = Hit::Nav(page);
            let active = page == self.page;
            if active {
                c.round(r, c.px(6), mix(t.nav, t.text, 0.08));
                c.round(R::new(r.x, r.y + c.px(10), c.px(3), r.h - c.px(20)), c.px(2), t.accent);
            } else if self.hover == Some(hit) {
                c.round(r, c.px(6), mix(t.nav, t.text, 0.05));
            }
            let icon = R::new(r.x + c.px(6), r.y, c.px(28), r.h);
            c.glyph(icon, page.glyph(), if active { t.accent } else { t.muted });
            if !narrow {
                let label = R::new(r.x + c.px(42), r.y, r.w - c.px(46), r.h);
                let face = if active { Face::Strong } else { Face::Body };
                c.text(label, page.title(), face, t.text, Align::Left);
            }
            hits.push((r, hit));
            y += c.px(42);
        }
        if !narrow && self.height > y + c.px(90) {
            let x = c.px(20);
            let row = |c: &mut Canvas, line: i32, label: &str, value: f32| {
                let y = self.height - c.px(70) + line * c.px(30);
                let w = width - x * 2;
                c.text(R::new(x, y, w, c.px(18)), label, Face::Small, t.muted, Align::Left);
                c.text(R::new(x, y, w, c.px(18)), &format!("{value:.0}%"), Face::Small, t.text, Align::Right);
                let track = R::new(x, y + c.px(20), w, c.px(4));
                c.round(track, c.px(2), mix(t.nav, t.text, 0.12));
                let fill = (w as f32 * value / 100.0) as i32;
                c.round(R::new(track.x, track.y, fill.max(c.px(4)), track.h), c.px(2), t.accent);
            };
            row(c, 0, "CPU", self.perf.cpu);
            row(c, 1, "Memory", self.perf.memory_percent());
        }
    }

    fn button(&self, c: &mut Canvas, right: i32, y: i32, label: &str, glyph: u16, id: Button, enabled: bool, hits: &mut Hits) -> i32 {
        let t = self.theme;
        let hit = Hit::Button(id);
        let text_width = if label.is_empty() { 0 } else { c.text_width(label, Face::Body) };
        let w = if label.is_empty() { c.px(36) } else { text_width + c.px(42) };
        let r = R::new(right - w, y, w, c.px(32));
        let primary = id == Button::Primary && enabled;
        let mut bg = if primary { t.accent } else { t.raised };
        if enabled && self.pressed == Some(hit) {
            bg = mix(bg, t.surface, 0.30);
        } else if enabled && self.hover == Some(hit) {
            bg = mix(bg, if primary { t.surface } else { t.text }, if primary { 0.12 } else { 0.07 });
        }
        c.round(r, c.px(6), bg);
        let fg = if primary { t.on_accent } else if enabled { t.text } else { mix(t.raised, t.muted, 0.55) };
        if label.is_empty() {
            c.glyph(r, glyph, fg);
        } else {
            c.glyph(R::new(r.x + c.px(8), r.y, c.px(22), r.h), glyph, fg);
            c.text(R::new(r.x + c.px(32), r.y, text_width + c.px(2), r.h), label, Face::Body, fg, Align::Left);
        }
        if enabled {
            hits.push((r, hit));
        }
        r.x - c.px(8)
    }

    /// Title, search box and buttons. Returns the y where the page body starts.
    fn draw_header(&mut self, c: &mut Canvas, area: R, hits: &mut Hits) -> i32 {
        let t = self.theme;
        let y = c.px(14);
        let mut right = area.right() - c.px(16);
        right = self.button(c, right, y, "", 0xE712, Button::Options, true, hits);
        let compact = area.w < c.px(760);
        if matches!(self.page, Page::Processes | Page::Details | Page::Performance) {
            let label = if compact { "" } else { "Run new task" };
            right = self.button(c, right, y, label, 0xE710, Button::RunTask, true, hits);
        }
        if self.page == Page::Startup {
            let label = if compact { "" } else { "Add app or script" };
            right = self.button(c, right, y, label, 0xE710, Button::AddStartup, true, hits);
        }
        let (primary, secondary) = self.page_buttons();
        let ready = self.selected_row().is_some();
        if let Some(label) = secondary {
            let glyph = match label {
                "Start" => 0xE768,
                "Stop" => 0xE71A,
                _ => 0xE8CD,
            };
            right = self.button(c, right, y, label, glyph, Button::Secondary, ready, hits);
        }
        if let Some(label) = primary {
            let glyph = match label {
                "Restart" => 0xE72C,
                "Enable" => 0xE768,
                _ => 0xE711,
            };
            right = self.button(c, right, y, label, glyph, Button::Primary, ready, hits);
        }

        let title_width = c.text_width(self.page.title(), Face::Title).max(c.px(40));
        let title_x = area.x + c.px(20);
        // On narrow windows the search box takes the title's place; the sidebar still shows the page.
        let room = right - title_x;
        let show_title = room > title_width + c.px(190) || self.page == Page::Performance;
        if show_title {
            c.text(R::new(title_x, y, title_width, c.px(32)), self.page.title(), Face::Title, t.text, Align::Left);
        }
        if self.page != Page::Performance {
            let x = if show_title { title_x + title_width + c.px(20) } else { title_x };
            let w = (right - x - c.px(8)).min(c.px(320));
            if w > c.px(80) {
                let r = R::new(x, y, w, c.px(32));
                let active = self.searching || !self.filter.is_empty();
                let border = if active {
                    t.accent
                } else if self.hover == Some(Hit::Search) {
                    t.muted
                } else {
                    t.line
                };
                c.round(r, c.px(6), border);
                c.round(r.inset(1, 1), c.px(5), t.surface);
                c.glyph(R::new(r.x + c.px(6), r.y, c.px(22), r.h), 0xE721, t.muted);
                let text = R::new(r.x + c.px(32), r.y, r.w - c.px(62), r.h);
                hits.push((r, Hit::Search));
                if self.filter.is_empty() {
                    let hint = if self.searching { "Name, user or PID" } else { "Search" };
                    c.text(R::new(text.x + c.px(3), text.y, text.w, text.h), hint, Face::Body, t.muted, Align::Left);
                } else {
                    c.text(text, &self.filter, Face::Body, t.text, Align::Left);
                    let clear = R::new(r.right() - c.px(30), r.y, c.px(30), r.h);
                    c.glyph(clear, 0xE894, t.muted);
                    hits.push((clear, Hit::ClearSearch));
                }
                if self.searching {
                    let typed = c.text_width(&self.filter, Face::Body).min(text.w);
                    c.fill(R::new(text.x + typed, r.y + c.px(8), c.px(1).max(1), r.h - c.px(16)), t.text);
                }
            }
        }
        c.px(58)
    }

    fn visible_columns(&self, c: &Canvas, width: i32) -> Vec<(&'static Column, i32)> {
        let all: Vec<&'static Column> = columns(self.page).iter().filter(|k| self.shows(k.field)).collect();
        let min_flex = c.px(200);
        let mut limit = 9u8;
        loop {
            let fixed: i32 = all.iter().filter(|k| k.priority <= limit).map(|k| c.px(k.width)).sum();
            if fixed + min_flex <= width || limit == 0 {
                let flex = (width - fixed).max(c.px(80));
                return all
                    .iter()
                    .copied()
                    .filter(|k| k.priority <= limit)
                    .map(|k| (k, if k.width == 0 { flex } else { c.px(k.width) }))
                    .collect();
            }
            limit -= 1;
        }
    }

    fn draw_table(&mut self, c: &mut Canvas, body: R, hits: &mut Hits) {
        let t = self.theme;
        let margin = c.px(8);
        let inner = R::new(body.x + margin, body.y, body.w - margin * 2 - c.px(8), body.h);
        let cols = self.visible_columns(c, inner.w);
        let (sort, descending) = self.sort[self.sort_slot()];
        let usage_page = matches!(self.page, Page::Processes | Page::Users);

        // Column headings, with system totals above the usage columns.
        let head_height = if usage_page { c.px(46) } else { c.px(30) };
        let mut x = inner.x;
        for &(column, w) in &cols {
            let r = R::new(x, inner.y, w, head_height);
            let hit = Hit::Column(column.field);
            if self.hover == Some(hit) {
                c.round(r.inset(1, 1), c.px(4), t.hover);
            }
            let align = if column.numeric { Align::Right } else { Align::Left };
            let pad = c.px(10);
            if usage_page {
                let total = match column.field {
                    Field::Cpu => Some(self.perf.cpu),
                    Field::Gpu => Some(self.perf.gpu_percent()),
                    Field::Memory => Some(self.perf.memory_percent()),
                    _ => None,
                };
                if let Some(v) = total {
                    let top = R::new(r.x + pad, r.y + c.px(2), r.w - pad * 2, c.px(22));
                    c.text(top, &format!("{v:.0}%"), Face::Title, t.text, align);
                }
            }
            let label = R::new(r.x + pad, r.bottom() - c.px(24), r.w - pad * 2, c.px(20));
            let color = if column.field == sort { t.text } else { t.muted };
            c.text(label, column.title, Face::Small, color, align);
            if column.field == sort {
                let tw = c.text_width(column.title, Face::Small);
                let ax = if column.numeric { label.right() - tw - c.px(18) } else { label.x + tw + c.px(2) };
                c.glyph(R::new(ax, label.y, c.px(16), label.h), if descending { 0xE70D } else { 0xE70E }, t.accent);
            }
            hits.push((r, hit));
            x += w;
        }
        let top = inner.y + head_height + c.px(2);
        c.fill(R::new(body.x, top - 1, body.w, 1), t.line);

        let row_height = c.px(30);
        let list = R::new(inner.x, top, inner.w, body.bottom() - top);
        self.row_height = row_height;
        self.visible_rows = (list.h / row_height).max(1);
        self.clamp_scroll();

        if self.view.rows.is_empty() {
            let message = if !self.filter.is_empty() {
                "No matches. Press Esc to clear the search."
            } else {
                match self.page {
                    Page::Startup => "Nothing starts with Windows yet. Add an app or script, or drop a file here.",
                    _ => "Nothing to show yet. Press F5 to refresh.",
                }
            };
            c.text(R::new(list.x, list.y + c.px(24), list.w, c.px(24)), message, Face::Body, t.muted, Align::Center);
            return;
        }

        // Clip so a half-scrolled row never paints over the headings.
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::*;
            SaveDC(c.dc);
            IntersectClipRect(c.dc, body.x, top, body.right(), body.bottom());
        }
        let first = (self.scroll / row_height) as usize;
        let mut y = top - self.scroll % row_height;
        let mut text = String::new();
        let mut index = first;
        while index < self.view.rows.len() && y < body.bottom() {
            let row = self.view.rows[index];
            let r = R::new(inner.x, y, inner.w, row_height);
            let selected = self.selected == Some(row.key) && !matches!(row.item, Item::Header(..));
            let hovered = matches!(self.hover, Some(Hit::Row(i) | Hit::Chevron(i)) if i == index);
            if let Item::Header(..) = row.item {
                text.clear();
                self.view.cell(&self.data, &row, Field::Name, self.page, &mut text);
                let label = R::new(r.x + c.px(10), r.y + c.px(6), r.w - c.px(20), r.h - c.px(6));
                c.text(label, &text, Face::Strong, t.accent, Align::Left);
            } else {
                let background = if selected {
                    t.selected
                } else if hovered {
                    t.hover
                } else {
                    t.surface
                };
                if selected || hovered {
                    c.round(R::new(r.x, r.y + 1, r.w, r.h - 2), c.px(5), background);
                }
                // Resolve hit order: the row first so the chevron wins on top of it.
                hits.push((R::new(r.x, r.y.max(top), r.w, r.bottom() - r.y.max(top)), Hit::Row(index)));
                let mut x = r.x;
                for &(column, w) in &cols {
                    let cell = R::new(x, r.y, w, r.h);
                    x += w;
                    let heat = if usage_page {
                        self.view.heat(&self.data, &row, column.field, self.perf.memory_total)
                    } else {
                        0.0
                    };
                    if heat > 0.04 {
                        c.round(cell.inset(c.px(3), c.px(4)), c.px(4), mix(background, t.accent, heat * 0.28));
                    }
                    let mut content = cell.inset(c.px(10), 0);
                    if column.field == Field::Name && self.page != Page::Services {
                        let indent = row.depth as i32 * c.px(22);
                        let gutter = if usage_page { c.px(22) } else { c.px(4) };
                        let chevron = R::new(cell.x + c.px(2) + indent, cell.y, gutter, cell.h);
                        if row.expandable {
                            c.glyph(chevron, if row.expanded { 0xE70D } else { 0xE76C }, t.muted);
                            hits.push((chevron, Hit::Chevron(index)));
                        }
                        let size = c.px(16);
                        let icon_x = chevron.right() + c.px(2);
                        let icon_y = cell.y + (cell.h - size) / 2;
                        let path = match row.item {
                            Item::Process(i) => Some(self.data.processes[i].path.clone()),
                            Item::Group(g) => Some(self.data.processes[self.data.groups[g].members[0]].path.clone()),
                            Item::Startup(i) => Some(self.data.startup[i].path.as_str().into()),
                            _ => None,
                        };
                        let icon = path.map_or(std::ptr::null_mut(), |p| self.icon_for(&p));
                        if !icon.is_null() {
                            c.icon(icon_x, icon_y, size, icon);
                        } else {
                            let glyph = if matches!(row.item, Item::Session(_)) { 0xE77B } else { 0xE737 };
                            c.glyph(R::new(icon_x - c.px(2), cell.y, size + c.px(4), cell.h), glyph, t.muted);
                        }
                        let left = icon_x + size + c.px(10);
                        content = R::new(left, cell.y, cell.right() - left - c.px(6), cell.h);
                    }
                    text.clear();
                    self.view.cell(&self.data, &row, column.field, self.page, &mut text);
                    let idle = matches!(text.as_str(), "0.0%" | "0 KB/s");
                    let color = match text.as_str() {
                        "Suspended" | "Disabled" | "Stopped" | "Disconnected" => t.muted,
                        _ if idle || matches!(column.field, Field::Pid | Field::Command | Field::Title) => t.muted,
                        _ => t.text,
                    };
                    let align = if column.numeric { Align::Right } else { Align::Left };
                    c.text(content, &text, Face::Body, color, align);
                }
            }
            y += row_height;
            index += 1;
        }
        unsafe { windows_sys::Win32::Graphics::Gdi::RestoreDC(c.dc, -1) };

        // Scrollbar: thin until the pointer is on it.
        let content = self.view.rows.len() as i32 * row_height;
        if content > list.h {
            let track = R::new(body.right() - c.px(12), top, c.px(12), list.h);
            let thumb_height = (list.h as i64 * list.h as i64 / content as i64).max(c.px(32) as i64) as i32;
            let travel = list.h - thumb_height;
            let max = (content - self.visible_rows * row_height).max(1);
            let thumb_y = top + (travel as i64 * self.scroll as i64 / max as i64) as i32;
            let active = matches!(self.hover, Some(Hit::ScrollThumb | Hit::ScrollTrack)) || self.drag.is_some();
            let width = if active { c.px(8) } else { c.px(4) };
            let thumb = R::new(track.right() - width - c.px(2), thumb_y.min(top + travel), width, thumb_height);
            c.round(thumb, width / 2, mix(t.surface, t.text, if active { 0.45 } else { 0.28 }));
            hits.push((track, Hit::ScrollTrack));
            hits.push((R::new(track.x, thumb.y, track.w, thumb.h), Hit::ScrollThumb));
        }
    }

    // ---- input ------------------------------------------------------------

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|&(_, h)| h)
    }

    /// Returns true when the window needs repainting.
    pub fn mouse_move(&mut self, x: i32, y: i32) -> bool {
        if let Some((start_y, start_scroll)) = self.drag {
            let track = self.hits.iter().find(|(_, h)| *h == Hit::ScrollTrack).map(|(r, _)| *r);
            let thumb = self.hits.iter().find(|(_, h)| *h == Hit::ScrollThumb).map(|(r, _)| *r);
            if let (Some(track), Some(thumb)) = (track, thumb) {
                let travel = (track.h - thumb.h).max(1);
                let max = (self.view.rows.len() as i32 - self.visible_rows).max(0) * self.row_height;
                self.scroll = start_scroll + ((y - start_y) as i64 * max as i64 / travel as i64) as i32;
                self.clamp_scroll();
            }
            return true;
        }
        let hover = self.hit(x, y);
        std::mem::replace(&mut self.hover, hover) != hover
    }

    pub fn over_search(&self, x: i32, y: i32) -> bool {
        self.hit(x, y) == Some(Hit::Search)
    }

    pub fn mouse_leave(&mut self) {
        self.hover = None;
        self.pressed = None;
    }

    pub fn mouse_down(&mut self, x: i32, y: i32, right: bool) -> Effect {
        let Some(hit) = self.hit(x, y) else {
            self.searching = false;
            return Effect::None;
        };
        if right {
            if let Hit::Row(i) | Hit::Chevron(i) = hit {
                self.selected = self.view.rows.get(i).map(|r| r.key);
            }
            return Effect::None;
        }
        self.pressed = Some(hit);
        // Clicking the box gives it the keyboard; clicking anything else takes it back.
        self.searching = matches!(hit, Hit::Search | Hit::ClearSearch);
        match hit {
            Hit::Row(i) => self.selected = self.view.rows.get(i).map(|r| r.key),
            Hit::Chevron(i) => {
                if let Some(row) = self.view.rows.get(i).copied() {
                    self.toggle_expanded(row.key);
                }
            }
            Hit::ScrollThumb => self.drag = Some((y, self.scroll)),
            Hit::ScrollTrack => {
                let thumb_y = self.hits.iter().find(|(_, h)| *h == Hit::ScrollThumb).map_or(y, |(r, _)| r.y);
                let page = self.visible_rows * self.row_height;
                self.scroll += if y < thumb_y { -page } else { page };
                self.clamp_scroll();
            }
            _ => {}
        }
        Effect::None
    }

    /// The context menu opens only over a row.
    pub fn right_up(&self, x: i32, y: i32) -> Effect {
        match self.hit(x, y) {
            Some(Hit::Row(_) | Hit::Chevron(_)) => Effect::ContextMenu(x, y),
            _ => Effect::None,
        }
    }

    pub fn mouse_up(&mut self, x: i32, y: i32) -> Effect {
        self.drag = None;
        let pressed = self.pressed.take();
        let hit = self.hit(x, y);
        // A click counts only when it ends where it began.
        if pressed != hit {
            return Effect::None;
        }
        match hit {
            Some(Hit::Nav(page)) => self.set_page(page),
            Some(Hit::Column(field)) => self.sort_by(field),
            Some(Hit::ClearSearch) => {
                self.filter.clear();
                self.rebuild();
            }
            Some(Hit::Resource(i)) => self.perf_state.selected = i,
            Some(Hit::PerCore) => self.perf_state.per_core = !self.perf_state.per_core,
            Some(Hit::Button(Button::Primary)) => return Effect::Primary,
            Some(Hit::Button(Button::Secondary)) => return Effect::Secondary,
            Some(Hit::Button(Button::RunTask)) => return Effect::RunTask,
            Some(Hit::Button(Button::AddStartup)) => return Effect::AddStartup,
            Some(Hit::Button(Button::Options)) => {
                if let Some((r, _)) = self.hits.iter().find(|(_, h)| *h == Hit::Button(Button::Options)) {
                    return Effect::OptionsMenu(r.right(), r.bottom() + 2);
                }
            }
            _ => {}
        }
        Effect::None
    }

    pub fn double_click(&mut self, x: i32, y: i32) {
        if let Some(Hit::Row(i)) = self.hit(x, y) {
            if let Some(row) = self.view.rows.get(i).copied().filter(|r| r.expandable) {
                self.toggle_expanded(row.key);
            }
        }
    }

    fn sort_by(&mut self, field: Field) {
        let slot = self.sort_slot();
        let numeric = columns(self.page).iter().any(|c| c.field == field && c.numeric);
        self.sort[slot] = if self.sort[slot].0 == field {
            (field, !self.sort[slot].1)
        } else {
            (field, numeric) // numbers start biggest first, text A to Z
        };
        self.rebuild();
        self.reveal_selection();
    }

    pub fn wheel(&mut self, delta: i32) {
        // Three rows per notch; keeps remainders from touchpads.
        self.wheel += delta * 3 * self.row_height;
        let pixels = self.wheel / 120;
        self.wheel -= pixels * 120;
        self.scroll -= pixels;
        self.clamp_scroll();
    }

    fn move_selection(&mut self, delta: i32) {
        let count = self.view.rows.len() as i32;
        if count == 0 {
            return;
        }
        let current = self.selected_index().map_or(if delta > 0 { -1 } else { count }, |i| i as i32);
        let mut next = current.saturating_add(delta).clamp(0, count - 1);
        let step = if delta > 0 { 1 } else { -1 };
        // Skip section headings.
        while matches!(self.view.rows[next as usize].item, Item::Header(..)) {
            let candidate = next + step;
            if candidate < 0 || candidate >= count {
                next -= step;
                break;
            }
            next = candidate;
        }
        self.selected = self.view.rows.get(next.clamp(0, count - 1) as usize).map(|r| r.key);
        self.reveal_selection();
    }

    pub fn key(&mut self, vk: u16, ctrl: bool, shift: bool) -> Effect {
        let page = self.visible_rows.max(1);
        let end = self.view.rows.len() as i32;
        if ctrl {
            if (b'1' as u16..=b'6' as u16).contains(&vk) {
                self.set_page(Page::ALL[(vk - b'1' as u16) as usize]);
            } else if vk == VK_TAB {
                let i = self.sort_slot();
                let n = Page::ALL.len();
                self.set_page(Page::ALL[(i + if shift { n - 1 } else { 1 }) % n]);
            } else if vk == b'N' as u16 {
                return if self.page == Page::Startup { Effect::AddStartup } else { Effect::RunTask };
            } else if vk == b'F' as u16 && self.page != Page::Performance {
                self.searching = true;
            } else if vk == b'V' as u16 && self.searching {
                return Effect::Paste;
            }
            return Effect::None;
        }
        // Moving through the results hands the keyboard back to the list.
        if matches!(vk, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_RETURN) {
            self.searching = false;
        }
        match vk {
            VK_UP => self.move_selection(-1),
            VK_DOWN => self.move_selection(1),
            VK_PRIOR => self.move_selection(-page),
            VK_NEXT => self.move_selection(page),
            VK_HOME => self.move_selection(-end),
            VK_END => self.move_selection(end),
            VK_LEFT | VK_RIGHT => {
                if let Some(row) = self.selected_row().filter(|r| r.expandable) {
                    if row.expanded != (vk == VK_RIGHT) {
                        self.toggle_expanded(row.key);
                    }
                }
            }
            // Delete ends tasks and nothing else: never a service, a session or a startup entry.
            VK_DELETE if !self.searching && self.selected_row().is_some() && self.page_buttons().0 == Some("End task") => {
                return Effect::Primary;
            }
            VK_F5 => return Effect::Refresh,
            VK_APPS => return self.context_at_selection(),
            VK_F10 if shift => return self.context_at_selection(),
            VK_ESCAPE => {
                self.searching = false;
                self.filter.clear();
                self.rebuild();
            }
            _ => {}
        }
        Effect::None
    }

    fn context_at_selection(&mut self) -> Effect {
        let found = self.selected_index().and_then(|i| self.hits.iter().find(|(_, h)| *h == Hit::Row(i)));
        match found {
            Some((r, _)) => Effect::ContextMenu(r.x + r.h * 2, r.bottom()),
            None => Effect::None,
        }
    }

    /// Typing anywhere searches the current table.
    pub fn character(&mut self, ch: char) {
        if self.page == Page::Performance {
            return;
        }
        if ch == '\u{8}' {
            self.filter.pop();
        } else if ch == '\u{7f}' {
            self.filter.clear(); // Ctrl+Backspace
        } else if !ch.is_control() && self.filter.len() < 64 && !(ch == ' ' && self.filter.is_empty()) {
            self.filter.push(ch);
        } else {
            return;
        }
        self.scroll = 0;
        self.searching = true;
        // Typing never selects: Delete must only act on a row chosen on purpose.
        self.selected = None;
        self.rebuild();
    }

    /// Drops icons so they are re-read after a DPI change.
    pub fn clear_icons(&mut self) {
        for (_, icon) in self.icons.drain() {
            if !icon.is_null() {
                unsafe { DestroyIcon(icon) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_only_ever_ends_tasks() {
        for page in [Page::Startup, Page::Services, Page::Users] {
            let mut app = App::new(96, true, Some(page), Some(true));
            (app.visible_rows, app.row_height) = (10, 30);
            app.key(VK_DOWN, false, false);
            assert!(app.selected_row().is_some(), "{page:?} has nothing to select");
            assert!(matches!(app.key(VK_DELETE, false, false), Effect::None), "{page:?}");
        }
    }

    /// No window needed: input goes straight to the state.
    #[test]
    fn delete_never_fires_while_the_search_box_has_the_keyboard() {
        let mut app = App::new(96, true, Some(Page::Details), Some(true));
        app.visible_rows = 10;
        app.row_height = 30;
        "mote".chars().for_each(|c| app.character(c));
        assert!(app.searching && app.selected_row().is_none() && !app.view.rows.is_empty());
        assert!(matches!(app.key(VK_DELETE, false, false), Effect::None));

        // Arrowing into the results hands the keyboard to the list.
        app.key(VK_DOWN, false, false);
        assert!(!app.searching && app.selected_row().is_some());
        assert!(matches!(app.key(VK_DELETE, false, false), Effect::Primary));

        // Back in the box, a selected row is safe again.
        app.key(b'F' as u16, true, false);
        assert!(matches!(app.key(VK_DELETE, false, false), Effect::None));
        assert!(matches!(app.key(b'V' as u16, true, false), Effect::Paste));
        app.character('\u{7f}');
        assert!(app.filter.is_empty());
        app.key(VK_ESCAPE, false, false);
        assert!(!app.searching);
    }
}
