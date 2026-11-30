//! What each table page shows: its columns and the rows built from the data.
//! Cell text is produced only for rows that are on screen.

use crate::model::format;
use crate::model::processes::{Category, Process};
use crate::model::services::Service;
use crate::model::startup::Entry;
use crate::model::users::Session;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Processes,
    Performance,
    Startup,
    Users,
    Details,
    Services,
}

impl Page {
    pub const ALL: [Page; 6] =
        [Page::Processes, Page::Performance, Page::Startup, Page::Users, Page::Details, Page::Services];

    pub fn title(self) -> &'static str {
        match self {
            Page::Processes => "Processes",
            Page::Performance => "Performance",
            Page::Startup => "Startup apps",
            Page::Users => "Users",
            Page::Details => "Details",
            Page::Services => "Services",
        }
    }

    /// Segoe Fluent Icons code points.
    pub fn glyph(self) -> u16 {
        match self {
            Page::Processes => 0xE71D,
            Page::Performance => 0xE9D9,
            Page::Startup => 0xE768,
            Page::Users => 0xE716,
            Page::Details => 0xE8FD,
            Page::Services => 0xE713,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Name,
    Pid,
    Status,
    User,
    Cpu,
    Gpu,
    Memory,
    Io,
    Network,
    Threads,
    Handles,
    Scope,
    Command,
    Title,
}

pub struct Column {
    pub field: Field,
    pub title: &'static str,
    /// Width at 96 DPI; 0 takes the remaining space.
    pub width: i32,
    pub numeric: bool,
    /// Higher numbers are dropped first when the window is narrow.
    pub priority: u8,
}

const fn col(field: Field, title: &'static str, width: i32, numeric: bool, priority: u8) -> Column {
    Column { field, title, width, numeric, priority }
}

pub fn columns(page: Page) -> &'static [Column] {
    use Field::*;
    match page {
        Page::Processes => &const {
            [
                col(Name, "Name", 0, false, 0),
                col(Status, "Status", 96, false, 3),
                col(Cpu, "CPU", 80, true, 0),
                col(Gpu, "GPU", 72, true, 1),
                col(Memory, "Memory", 96, true, 1),
                col(Io, "I/O", 96, true, 2),
                col(Network, "Network", 96, true, 2),
                col(Pid, "PID", 72, true, 4),
            ]
        },
        Page::Details => &const {
            [
                col(Name, "Name", 0, false, 0),
                col(Pid, "PID", 72, true, 1),
                col(Status, "Status", 96, false, 4),
                col(User, "User name", 124, false, 3),
                col(Cpu, "CPU", 72, true, 0),
                col(Gpu, "GPU", 72, true, 2),
                col(Memory, "Memory", 96, true, 2),
                col(Network, "Network", 96, true, 3),
                col(Threads, "Threads", 76, true, 5),
                col(Handles, "Handles", 80, true, 6),
            ]
        },
        Page::Users => &const {
            [
                col(Name, "User", 0, false, 0),
                col(Status, "Status", 110, false, 2),
                col(Cpu, "CPU", 80, true, 0),
                col(Gpu, "GPU", 72, true, 1),
                col(Memory, "Memory", 100, true, 1),
                col(Io, "I/O", 96, true, 3),
                col(Network, "Network", 96, true, 2),
                col(Pid, "PID", 72, true, 4),
            ]
        },
        Page::Startup => &const {
            [
                col(Name, "Name", 0, false, 0),
                col(Status, "Status", 96, false, 0),
                col(Scope, "Runs for", 110, false, 2),
                col(Command, "Command", 300, false, 3),
            ]
        },
        Page::Services => &const {
            [
                col(Name, "Name", 200, false, 0),
                col(Title, "Description", 0, false, 1),
                col(Status, "Status", 90, false, 0),
                col(Pid, "PID", 72, true, 2),
            ]
        },
        Page::Performance => &[],
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    /// Section heading with its member count.
    Header(Category, usize),
    /// Several processes of one program, folded into a row. Index into `groups`.
    Group(usize),
    Process(usize),
    Session(usize),
    Startup(usize),
    Service(usize),
}

#[derive(Clone, Copy)]
pub struct Row {
    pub item: Item,
    pub key: u64,
    pub depth: u8,
    pub expandable: bool,
    pub expanded: bool,
}

pub struct Group {
    pub members: Vec<usize>,
    pub cpu: f32,
    pub gpu: f32,
    pub memory: u64,
    pub io: u64,
    pub network: u64,
}

#[derive(Default)]
pub struct Data {
    pub processes: Vec<Process>,
    pub services: Vec<Service>,
    pub startup: Vec<Entry>,
    pub sessions: Vec<Session>,
    pub groups: Vec<Group>,
}

#[derive(Default)]
pub struct View {
    pub rows: Vec<Row>,
    pub expanded: HashSet<u64>,
}

fn hash(value: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

fn contains(haystack: &str, needle_lower: &str) -> bool {
    needle_lower.is_empty() || haystack.to_lowercase().contains(needle_lower)
}

fn matches_process(p: &Process, filter: &str) -> bool {
    filter.is_empty()
        || contains(&p.name, filter)
        || contains(&p.title, filter)
        || contains(&p.user, filter)
        || p.pid.to_string().starts_with(filter)
}

fn group_of(data: &Data, members: Vec<usize>) -> Group {
    let mut group = Group { cpu: 0.0, gpu: 0.0, memory: 0, io: 0, network: 0, members };
    for &i in &group.members {
        let p = &data.processes[i];
        group.cpu += p.cpu;
        group.gpu += p.gpu;
        group.memory += p.memory;
        group.io += p.io;
        group.network += p.network;
    }
    group.cpu = group.cpu.min(100.0);
    group.gpu = group.gpu.min(100.0);
    group
}

/// A value to order rows by: numbers compare as numbers, text ignores case.
#[derive(PartialEq, PartialOrd)]
enum SortKey {
    Number(f64),
    Text(String),
}

fn process_key(p: &Process, field: Field) -> SortKey {
    use SortKey::*;
    match field {
        Field::Pid => Number(p.pid as f64),
        Field::Cpu => Number(p.cpu as f64),
        Field::Gpu => Number(p.gpu as f64),
        Field::Memory => Number(p.memory as f64),
        Field::Io => Number(p.io as f64),
        Field::Network => Number(p.network as f64),
        Field::Threads => Number(p.threads as f64),
        Field::Handles => Number(p.handles as f64),
        Field::Status => Number(p.suspended as u8 as f64),
        Field::User => Text(p.user.to_lowercase()),
        _ => Text(p.title.to_lowercase()),
    }
}

fn sort_by_key<T: Copy>(items: &mut [T], descending: bool, key: impl Fn(T) -> SortKey) {
    // Keys are built once per item, not once per comparison.
    let mut keyed: Vec<(SortKey, T)> = items.iter().map(|&i| (key(i), i)).collect();
    keyed.sort_by(|a, b| {
        let order = a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal);
        if descending {
            order.reverse()
        } else {
            order
        }
    });
    for (slot, (_, item)) in items.iter_mut().zip(keyed) {
        *slot = item;
    }
}

impl View {
    pub fn build(&mut self, page: Page, data: &mut Data, filter: &str, sort: Field, descending: bool) {
        self.rows.clear();
        data.groups.clear();
        let filter = filter.to_lowercase();
        match page {
            Page::Processes => self.build_processes(data, &filter, sort, descending),
            Page::Details => {
                let mut list: Vec<usize> =
                    (0..data.processes.len()).filter(|&i| matches_process(&data.processes[i], &filter)).collect();
                sort_by_key(&mut list, descending, |i| {
                    let p = &data.processes[i];
                    if sort == Field::Name {
                        SortKey::Text(p.name.to_lowercase())
                    } else {
                        process_key(p, sort)
                    }
                });
                for i in list {
                    self.push(Item::Process(i), data.processes[i].key(), 0);
                }
            }
            Page::Users => self.build_users(data, &filter, sort, descending),
            Page::Startup => {
                let mut list: Vec<usize> = (0..data.startup.len())
                    .filter(|&i| contains(&data.startup[i].name, &filter) || contains(&data.startup[i].command, &filter))
                    .collect();
                sort_by_key(&mut list, descending, |i| {
                    let e = &data.startup[i];
                    SortKey::Text(match sort {
                        Field::Status => e.enabled.to_string(),
                        Field::Scope => e.scope.to_string(),
                        Field::Command => e.command.to_lowercase(),
                        _ => e.name.to_lowercase(),
                    })
                });
                for i in list {
                    let e = &data.startup[i];
                    self.push(Item::Startup(i), hash((&e.name, e.scope, &e.command)), 0);
                }
            }
            Page::Services => {
                let mut list: Vec<usize> = (0..data.services.len())
                    .filter(|&i| {
                        let s = &data.services[i];
                        contains(&s.name, &filter) || contains(&s.title, &filter)
                    })
                    .collect();
                sort_by_key(&mut list, descending, |i| {
                    let s = &data.services[i];
                    match sort {
                        Field::Pid => SortKey::Number(s.pid as f64),
                        Field::Status => SortKey::Text(s.state_name().to_string()),
                        Field::Title => SortKey::Text(s.title.to_lowercase()),
                        _ => SortKey::Text(s.name.to_lowercase()),
                    }
                });
                for i in list {
                    self.push(Item::Service(i), hash(&data.services[i].name), 0);
                }
            }
            Page::Performance => {}
        }
    }

    fn push(&mut self, item: Item, key: u64, depth: u8) {
        self.rows.push(Row { item, key, depth, expandable: false, expanded: false });
    }

    /// A parent row followed by its members when it is open.
    fn push_group(&mut self, data: &mut Data, item: Item, key: u64, mut members: Vec<usize>, sort: Field, desc: bool) {
        let expanded = self.expanded.contains(&key);
        self.rows.push(Row { item, key, depth: 0, expandable: true, expanded });
        if expanded {
            sort_by_key(&mut members, desc, |i| process_key(&data.processes[i], sort));
            for i in members {
                self.push(Item::Process(i), data.processes[i].key(), 1);
            }
        }
    }

    fn build_processes(&mut self, data: &mut Data, filter: &str, sort: Field, descending: bool) {
        // One entry per program; it counts as an app if any of its processes has a window.
        let mut programs: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, p) in data.processes.iter().enumerate() {
            let id = if p.path.is_empty() { &p.name } else { &p.path };
            programs.entry(id).or_default().push(i);
        }
        let mut groups: Vec<(Category, u64, Vec<usize>)> = programs
            .into_iter()
            .filter(|(_, m)| m.iter().any(|&i| matches_process(&data.processes[i], filter)))
            .map(|(id, members)| {
                let category = members.iter().map(|&i| data.processes[i].category()).min().unwrap();
                (category, hash(id), members)
            })
            .collect();
        // Stable base order so equal values do not shuffle between refreshes.
        groups.sort_by_key(|g| (g.0, data.processes[g.2[0]].title.to_lowercase(), g.1));

        for category in [Category::App, Category::Background, Category::Windows] {
            let mut ids = Vec::new();
            for (_, key, members) in groups.iter_mut().filter(|g| g.0 == category) {
                let group = group_of(data, std::mem::take(members));
                ids.push((data.groups.len(), *key));
                data.groups.push(group);
            }
            if ids.is_empty() {
                continue;
            }
            let mut order: Vec<usize> = (0..ids.len()).collect();
            sort_by_key(&mut order, descending, |i| {
                let group = &data.groups[ids[i].0];
                let first = &data.processes[group.members[0]];
                match sort {
                    Field::Cpu => SortKey::Number(group.cpu as f64),
                    Field::Gpu => SortKey::Number(group.gpu as f64),
                    Field::Memory => SortKey::Number(group.memory as f64),
                    Field::Io => SortKey::Number(group.io as f64),
                    Field::Network => SortKey::Number(group.network as f64),
                    _ => process_key(first, sort),
                }
            });
            self.push(Item::Header(category, ids.len()), hash(("header", category as u8)), 0);
            for i in order {
                let (g, key) = ids[i];
                let members = data.groups[g].members.clone();
                if members.len() == 1 {
                    self.push(Item::Process(members[0]), data.processes[members[0]].key(), 0);
                } else {
                    self.push_group(data, Item::Group(g), key, members, sort, descending);
                }
            }
        }
    }

    fn build_users(&mut self, data: &mut Data, filter: &str, sort: Field, descending: bool) {
        for s in 0..data.sessions.len() {
            let id = data.sessions[s].id;
            let members: Vec<usize> = (0..data.processes.len())
                .filter(|&i| data.processes[i].session == id && matches_process(&data.processes[i], filter))
                .collect();
            let all = (0..data.processes.len()).filter(|&i| data.processes[i].session == id).collect();
            let totals = group_of(data, all);
            data.groups.push(totals);
            self.push_group(data, Item::Session(s), hash(("session", id)), members, sort, descending);
        }
    }

    /// Text for one cell. `out` arrives empty.
    pub fn cell(&self, data: &Data, row: &Row, field: Field, page: Page, out: &mut String) {
        use Field::*;
        match row.item {
            Item::Header(category, count) => {
                if field == Name {
                    let label = match category {
                        Category::App => "Apps",
                        Category::Background => "Background processes",
                        Category::Windows => "Windows processes",
                    };
                    out.push_str(label);
                    out.push_str(&format!("  {count}"));
                }
            }
            Item::Group(g) => {
                let group = &data.groups[g];
                let first = &data.processes[group.members[0]];
                match field {
                    Name => out.push_str(&format!("{}  ({})", first.title, group.members.len())),
                    Cpu => format::percent(out, group.cpu),
                    Gpu => format::percent(out, group.gpu),
                    Memory => format::size(out, group.memory),
                    Io => format::rate(out, group.io),
                    Network => format::rate(out, group.network),
                    Status if group.members.iter().all(|&i| data.processes[i].suspended) => out.push_str("Suspended"),
                    _ => {}
                }
            }
            Item::Process(i) => {
                let p = &data.processes[i];
                match field {
                    // Details lists image names; the other pages friendly names.
                    Name => out.push_str(if page == Page::Details { &p.name } else { &p.title }),
                    Pid => out.push_str(&p.pid.to_string()),
                    // Running is the normal state, so only the exception is called out.
                    Status if p.suspended => out.push_str("Suspended"),
                    Status if page == Page::Details => out.push_str("Running"),
                    User => out.push_str(&p.user),
                    Cpu => format::percent(out, p.cpu),
                    Gpu => format::percent(out, p.gpu),
                    Memory => format::size(out, p.memory),
                    Io => format::rate(out, p.io),
                    Network => format::rate(out, p.network),
                    Threads => out.push_str(&p.threads.to_string()),
                    Handles => out.push_str(&p.handles.to_string()),
                    _ => {}
                }
            }
            Item::Session(s) => {
                let session = &data.sessions[s];
                let group = data.groups.get(s);
                match (field, group) {
                    (Name, Some(g)) => out.push_str(&format!("{}  ({})", session.user, g.members.len())),
                    (Status, _) => out.push_str(if session.active { "Signed in" } else { "Disconnected" }),
                    (Cpu, Some(g)) => format::percent(out, g.cpu),
                    (Gpu, Some(g)) => format::percent(out, g.gpu),
                    (Memory, Some(g)) => format::size(out, g.memory),
                    (Io, Some(g)) => format::rate(out, g.io),
                    (Network, Some(g)) => format::rate(out, g.network),
                    _ => {}
                }
            }
            Item::Startup(i) => {
                let e = &data.startup[i];
                match field {
                    // Shortcuts in the Startup folder read better without the extension.
                    Name => out.push_str(e.name.strip_suffix(".lnk").unwrap_or(&e.name)),
                    Status => out.push_str(if e.enabled { "Enabled" } else { "Disabled" }),
                    Scope => out.push_str(e.scope),
                    Command => out.push_str(&e.command),
                    _ => {}
                }
            }
            Item::Service(i) => {
                let s = &data.services[i];
                match field {
                    Name => out.push_str(&s.name),
                    Title => out.push_str(&s.title),
                    Status => out.push_str(s.state_name()),
                    Pid if s.pid != 0 => out.push_str(&s.pid.to_string()),
                    _ => {}
                }
            }
        }
    }

    /// How strongly to shade a usage cell, 0 to 1.
    pub fn heat(&self, data: &Data, row: &Row, field: Field, total_memory: u64) -> f32 {
        let (cpu, memory, io) = match row.item {
            Item::Group(g) => (data.groups[g].cpu, data.groups[g].memory, data.groups[g].io),
            Item::Session(s) => data.groups.get(s).map_or((0.0, 0, 0), |g| (g.cpu, g.memory, g.io)),
            Item::Process(i) => {
                let p = &data.processes[i];
                (p.cpu, p.memory, p.io)
            }
            _ => return 0.0,
        };
        let gpu = match row.item {
            Item::Group(g) => data.groups[g].gpu,
            Item::Session(s) => data.groups.get(s).map_or(0.0, |g| g.gpu),
            Item::Process(i) => data.processes[i].gpu,
            _ => 0.0,
        };
        let network = match row.item {
            Item::Group(g) => data.groups[g].network,
            Item::Session(s) => data.groups.get(s).map_or(0, |g| g.network),
            Item::Process(i) => data.processes[i].network,
            _ => 0,
        };
        // Square roots keep small but real use visible.
        match field {
            Field::Network => (network as f32 / 5_000_000.0).sqrt(),
            Field::Gpu => (gpu / 50.0).sqrt(),
            Field::Cpu => (cpu / 50.0).sqrt(),
            Field::Memory => (memory as f32 / (total_memory.max(1) as f32 * 0.15)).sqrt(),
            Field::Io => (io as f32 / 20_000_000.0).sqrt(),
            _ => 0.0,
        }
        .min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, memory: u64, has_window: bool) -> Process {
        Process {
            pid,
            parent: 0,
            created: pid as i64,
            name: name.into(),
            path: format!(r"C:\{name}").into(),
            title: name.into(),
            user: "me".into(),
            cpu: 1.0,
            gpu: 0.0,
            network: 0,
            memory,
            io: 0,
            threads: 1,
            handles: 1,
            session: 1,
            suspended: false,
            has_window,
        }
    }

    fn data() -> Data {
        Data {
            processes: vec![
                process(10, "browser.exe", 100, true),
                process(11, "browser.exe", 200, false),
                process(12, "editor.exe", 900, true),
                process(13, "helper.exe", 50, false),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn one_program_folds_into_one_app_row_and_expands() {
        let (mut view, mut data) = (View::default(), data());
        view.build(Page::Processes, &mut data, "", Field::Memory, true);
        let items: Vec<Item> = view.rows.iter().map(|r| r.item).collect();
        assert!(matches!(items[0], Item::Header(Category::App, 2)));
        assert_eq!(items[1], Item::Process(2), "largest first");
        assert!(matches!(items[2], Item::Group(_)));
        assert!(matches!(items[3], Item::Header(Category::Background, 1)));
        assert_eq!(data.groups[0].memory + data.groups[1].memory + data.groups[2].memory, 1250);

        view.expanded.insert(view.rows[2].key);
        view.build(Page::Processes, &mut data, "", Field::Memory, true);
        assert_eq!(view.rows[3].item, Item::Process(1));
        assert_eq!(view.rows[4].item, Item::Process(0));
        assert_eq!(view.rows[3].depth, 1);
    }

    #[test]
    fn search_matches_name_or_pid() {
        let (mut view, mut data) = (View::default(), data());
        view.build(Page::Details, &mut data, "EDIT", Field::Name, false);
        assert_eq!(view.rows.len(), 1);
        view.build(Page::Details, &mut data, "13", Field::Name, false);
        assert_eq!(view.rows[0].item, Item::Process(3));
        view.build(Page::Processes, &mut data, "nothing", Field::Name, false);
        assert!(view.rows.is_empty());
    }
}
