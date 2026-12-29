//! What a task is linked to, and how typed text becomes a link. No widgets here.

use std::borrow::Cow;

use gtk::glib;
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError, ItemLink, LinkKind, TaskStatus};
use crate::search::Item;
use crate::state::display_task_id;

/// A link as it looks from one of its two ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    BlockedBy,
    Blocks,
    RelatesTo,
    Evidence,
}

impl Relation {
    pub const ALL: [Relation; 4] = [
        Relation::BlockedBy,
        Relation::Blocks,
        Relation::RelatesTo,
        Relation::Evidence,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Relation::BlockedBy => "Blocked by",
            Relation::Blocks => "Blocks",
            Relation::RelatesTo => "Relates to",
            Relation::Evidence => "Evidence",
        }
    }
}

/// What is at the other end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Item(Box<Item>),
    /// A URL or a file path as another program or a person wrote it. It may hold anything.
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub relation: Relation,
    pub end: End,
}

impl Entry {
    /// `WEB-12`, or the text of the evidence.
    pub fn name(&self) -> Cow<'_, str> {
        match &self.end {
            End::Item(item) => item.id().into(),
            End::Text(text) => shown(text, 60).into(),
        }
    }

    /// The task that has to be finished first, if there is one and it isn't.
    pub fn open_blocker(&self) -> Option<&Item> {
        match &self.end {
            End::Item(item) if self.relation == Relation::BlockedBy => {
                let open = item.task.status != TaskStatus::Done && item.task.archived_at.is_none();
                open.then_some(item)
            }
            _ => None,
        }
    }
}

/// What is archived: the task itself or its whole project.
pub fn is_archived(item: &Item) -> bool {
    item.task.archived_at.is_some() || item.project.archived
}

/// The links of a task, oldest first.
pub fn read(bridge: &Bridge, task_id: &str) -> Result<Vec<Entry>, BridgeError> {
    let links = bridge.item_links(task_id)?;
    let far_end = |link: &ItemLink| match &link.target_item {
        Some(target) if link.source_item == task_id => Some(target.clone()),
        Some(_) => Some(link.source_item.clone()),
        None => None,
    };
    let mut missing: Vec<String> = links.iter().filter_map(far_end).collect();
    let mut items: Vec<Item> = Vec::new();
    if !missing.is_empty() {
        let projects = bridge.projects(true)?;
        let mut tasks = Vec::new();
        // Every call reads the whole file, so many tasks come from their boards all at once.
        if missing.len() > projects.len() {
            for project in &projects {
                tasks.extend(bridge.tasks(&project.id)?);
            }
            tasks.retain(|task| missing.contains(&task.id));
            missing.retain(|id| !tasks.iter().any(|task| task.id == *id));
        }
        for id in &missing {
            tasks.extend(bridge.task(id)?);
        }
        let mut lanes = Vec::new();
        for project in projects {
            let mut here = tasks
                .extract_if(.., |task| task.project_id == project.id)
                .peekable();
            if here.peek().is_none() {
                continue;
            }
            lanes.extend(bridge.lanes(&project.id)?);
            for mut task in here {
                // Not shown here, and other programs change them often.
                task.notes = String::new();
                task.sort_order = 0;
                items.push(Item {
                    lane: lanes.iter().find(|lane| lane.id == task.lane_id).cloned(),
                    project: project.clone(),
                    task: Box::new(task),
                });
            }
        }
    }
    let entries = links.into_iter().filter_map(|link| {
        let relation = match link.kind {
            LinkKind::Blocks if link.source_item == task_id => Relation::Blocks,
            LinkKind::Blocks => Relation::BlockedBy,
            LinkKind::Relates => Relation::RelatesTo,
            LinkKind::Evidence => Relation::Evidence,
        };
        let end = match far_end(&link) {
            // One that has just been deleted. The next refresh doesn't have the link any more.
            Some(id) => End::Item(Box::new(items.iter().find(|i| i.task.id == id)?.clone())),
            None => End::Text(link.target_ref?),
        };
        Some(Entry {
            id: link.id,
            relation,
            end,
        })
    });
    Ok(entries.collect())
}

/// The other end of a new link.
#[derive(Debug, Clone)]
pub enum Wanted {
    /// What was typed: a work item's id, or a URL or file path.
    Typed(String),
    /// The task with this id, chosen from the suggestions.
    Task(String),
}

fn refused(why: impl Into<String>) -> BridgeError {
    BridgeError::local("invalid_input", why)
}

/// Links a task and returns what the link says, such as `Blocked by WEB-12`.
pub fn add(
    bridge: &Bridge,
    task_id: &str,
    relation: Relation,
    wanted: &Wanted,
) -> Result<String, BridgeError> {
    match bridge.task(task_id)? {
        None => return Err(refused("The work item was deleted.")),
        Some(task) if task.archived_at.is_some() => {
            return Err(refused("The work item was archived."));
        }
        Some(_) => (),
    }
    if relation == Relation::Evidence {
        let (Wanted::Typed(text) | Wanted::Task(text)) = wanted;
        bridge.create_item_link(task_id, LinkKind::Evidence, text)?;
        return Ok("Evidence".to_string());
    }
    let (other, name) = match wanted {
        Wanted::Typed(text) => find_task(bridge, text)?,
        Wanted::Task(id) => chosen_task(bridge, id)?,
    };
    match relation {
        Relation::BlockedBy => bridge.create_item_link(&other, LinkKind::Blocks, task_id)?,
        Relation::Blocks => bridge.create_item_link(task_id, LinkKind::Blocks, &other)?,
        _ => bridge.create_item_link(task_id, LinkKind::Relates, &other)?,
    };
    Ok(format!("{} {name}", relation.label()))
}

/// A task's project key and number from text such as ` web-12 `.
pub fn parse_id(text: &str) -> Option<(&str, i64)> {
    let (key, number) = text.trim().rsplit_once('-')?;
    let digits = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    let key_fits = !key.is_empty() && !key.contains(char::is_whitespace);
    (digits && key_fits).then_some((key, number.parse().ok()?))
}

/// The task with a typed id such as `WEB-12`, and that id as it is written.
fn find_task(bridge: &Bridge, text: &str) -> Result<(String, String), BridgeError> {
    let Some((key, number)) = parse_id(text) else {
        let why = "Enter a task ID such as WEB-12, or choose a work item from the suggestions.";
        return Err(refused(why));
    };
    // An archived project may have the key of an active one.
    let mut projects = bridge.projects(true)?;
    projects.retain(|project| project.key.eq_ignore_ascii_case(key));
    projects.sort_by_key(|project| project.archived);
    let Some(project) = projects.first() else {
        let key = key.to_uppercase();
        return Err(refused(format!("There is no project with the key {key}.")));
    };
    let id = display_task_id(&project.key, number);
    if project.archived {
        let name = &project.name;
        return Err(refused(format!(
            "{id} can't be linked: the project “{name}” is archived."
        )));
    }
    let tasks = bridge.tasks(&project.id)?;
    if let Some(task) = tasks.iter().find(|task| task.number == number) {
        return Ok((task.id.clone(), id));
    }
    let archived = bridge.archived_tasks(&project.id)?;
    Err(refused(
        match archived.iter().find(|task| task.number == number) {
            Some(task) => format!("{id} can't be linked: “{}” is archived.", task.title),
            None => format!("There is no work item {id}."),
        },
    ))
}

fn chosen_task(bridge: &Bridge, id: &str) -> Result<(String, String), BridgeError> {
    let Some(task) = bridge.task(id)? else {
        return Err(refused("That work item was deleted."));
    };
    let projects = bridge.projects(true)?;
    let project = projects.iter().find(|each| each.id == task.project_id);
    if task.archived_at.is_some() || project.is_none_or(|project| project.archived) {
        return Err(refused(format!("“{}” is archived.", task.title)));
    }
    let key = project.map_or("", |project| project.key.as_str());
    Ok((task.id, display_task_id(key, task.number)))
}

/// Removes a link. It is no failure if another program was faster.
pub fn remove(bridge: &Bridge, link_id: &str) -> Result<(), BridgeError> {
    match bridge.delete_item_link(link_id) {
        Err(err) if err.kind == "not_found" => Ok(()),
        answer => answer,
    }
}

/// Whether a character has no look of its own or changes the order of others, so that a text could
/// look like another one.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Text from elsewhere on one line of at most `most` characters, with everything hidden in it made
/// visible.
pub fn shown(text: &str, most: usize) -> String {
    let mut line = String::new();
    for (at, c) in text.chars().enumerate() {
        if at == most {
            line.push('…');
            break;
        }
        if is_hidden(c) {
            line.extend(c.escape_unicode());
        } else {
            line.push(c);
        }
    }
    line
}

/// The host of a web address that is safe to hand to the browser. Everything else, whatever it is,
/// can only be copied.
pub fn web_host(text: &str) -> Option<String> {
    let odd = |c: char| c.is_whitespace() || is_hidden(c) || matches!(c, '\\' | '"' | '<' | '>');
    if text.len() > 8000 || text.contains(odd) {
        return None;
    }
    let uri = glib::Uri::parse(text, glib::UriFlags::NONE).ok()?;
    let web = matches!(uri.scheme().as_str(), "http" | "https");
    // `https://bank.example@other.example` leads to the second one.
    let host = uri.host().filter(|host| !host.is_empty())?;
    (web && uri.userinfo().is_none()).then(|| shown(&host, 100))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::Task;

    struct Board {
        bridge: Bridge,
        web: String,
        tasks: Vec<Task>,
        other: Task,
    }

    /// WEB-1 to WEB-3, and APP-1 in another project.
    fn board() -> Board {
        let bridge = Bridge::open("").unwrap();
        let web = bridge.create_project("Website", None).unwrap();
        let app = bridge.create_project("App", None).unwrap();
        let lanes = bridge.lanes(&web.id).unwrap();
        let tasks = ["One", "Two", "Three"]
            .map(|title| bridge.create_task(&lanes[1].id, title, false).unwrap())
            .to_vec();
        let lane = &bridge.lanes(&app.id).unwrap()[2];
        let other = bridge.create_task(&lane.id, "Other", false).unwrap();
        Board {
            bridge,
            web: web.id,
            tasks,
            other,
        }
    }

    fn typed(text: &str) -> Wanted {
        Wanted::Typed(text.to_string())
    }

    fn why(answer: Result<String, BridgeError>) -> String {
        let err = answer.unwrap_err();
        assert_eq!(err.kind, "invalid_input", "{err}");
        err.message
    }

    #[test]
    fn a_link_reads_from_both_ends() {
        let Board {
            bridge,
            tasks,
            other,
            ..
        } = board();
        let (one, two) = (&tasks[0].id, &tasks[1].id);
        let done = add(&bridge, one, Relation::BlockedBy, &typed("  app-1 ")).unwrap();
        assert_eq!(done, "Blocked by APP-1");
        let done = add(&bridge, one, Relation::Blocks, &Wanted::Task(two.clone())).unwrap();
        assert_eq!(done, "Blocks WEB-2");
        add(&bridge, one, Relation::RelatesTo, &typed("WEB-3")).unwrap();
        add(&bridge, one, Relation::Evidence, &typed(" /tmp/a b.log ")).unwrap();

        let names = |entries: &[Entry]| -> Vec<(Relation, String)> {
            let name = |entry: &Entry| (entry.relation, entry.name().into_owned());
            entries.iter().map(name).collect()
        };
        let links_of_one = || {
            let mut entries = read(&bridge, one).unwrap();
            // Links of the same millisecond have no order.
            entries.sort_by_key(|entry| entry.relation as u8);
            entries
        };
        let entries = links_of_one();
        assert_eq!(
            names(&entries),
            [
                (Relation::BlockedBy, "APP-1".to_string()),
                (Relation::Blocks, "WEB-2".to_string()),
                (Relation::RelatesTo, "WEB-3".to_string()),
                (Relation::Evidence, "/tmp/a b.log".to_string()),
            ]
        );
        let blocker = entries[0].open_blocker().unwrap();
        assert_eq!(
            blocker.name(),
            "APP-1, Task: Other. Project App. In Progress"
        );
        assert!(
            entries[1..]
                .iter()
                .all(|entry| entry.open_blocker().is_none())
        );
        let back = read(&bridge, two).unwrap();
        assert_eq!(names(&back), [(Relation::BlockedBy, "WEB-1".to_string())]);

        // An archived blocker is still in the list, but it holds nothing up.
        bridge.archive_task(&other.id).unwrap();
        let entries = links_of_one();
        assert!(entries[0].open_blocker().is_none());
        assert!(matches!(&entries[0].end, End::Item(item) if is_archived(item)));

        remove(&bridge, &entries[0].id).unwrap();
        remove(&bridge, &entries[0].id).unwrap();
        assert_eq!(read(&bridge, one).unwrap().len(), 3);
        assert!(read(&bridge, "nowhere").unwrap().is_empty());
    }

    #[test]
    fn refusals_say_what_is_wrong() {
        let Board {
            bridge,
            web,
            tasks,
            other,
        } = board();
        let one = &tasks[0].id;
        let link = |text: &str| add(&bridge, one, Relation::BlockedBy, &typed(text));
        for text in ["", "WEB", "WEB-", "WEB12", "WEB-1.5", "-3", "the header"] {
            assert!(why(link(text)).starts_with("Enter a task ID"), "{text}");
        }
        assert_eq!(why(link("nix-1")), "There is no project with the key NIX.");
        assert_eq!(why(link("web-99")), "There is no work item WEB-99.");
        assert_eq!(why(link("web-1")), "A work item cannot link to itself.");
        bridge.archive_task(&tasks[2].id).unwrap();
        assert_eq!(
            why(link("web-3")),
            "WEB-3 can't be linked: “Three” is archived."
        );
        link("web-2").unwrap();
        assert_eq!(why(link("WEB-2")), "That link already exists.");
        let loops = add(&bridge, one, Relation::Blocks, &typed("WEB-2"));
        assert_eq!(why(loops), "That link would create a blocking cycle.");
        let args = serde_json::json!({"id": other.project_id, "archived": true}).to_string();
        bridge
            .call_raw("set_project_archived", Some(&args))
            .unwrap();
        assert_eq!(
            why(link("app-1")),
            "APP-1 can't be linked: the project “App” is archived."
        );
        let chosen = add(&bridge, one, Relation::Blocks, &Wanted::Task(other.id));
        assert_eq!(why(chosen), "“Other” is archived.");
        let gone = add(&bridge, &tasks[2].id, Relation::Blocks, &typed("WEB-1"));
        assert_eq!(why(gone), "The work item was archived.");
        assert_eq!(bridge.blocked_task_ids(&web).unwrap().join(" "), *one);
    }

    #[test]
    fn many_links_are_read_like_few() {
        let Board {
            bridge,
            web,
            tasks,
            other,
        } = board();
        let lane = &bridge.lanes(&web).unwrap()[0].id;
        for at in 0..8 {
            let task = bridge
                .create_task(lane, &format!("More {at}"), false)
                .unwrap();
            bridge
                .create_item_link(&tasks[0].id, LinkKind::Blocks, &task.id)
                .unwrap();
            if at == 3 {
                bridge.archive_task(&task.id).unwrap();
            }
        }
        bridge
            .create_item_link(&other.id, LinkKind::Relates, &tasks[0].id)
            .unwrap();
        let entries = read(&bridge, &tasks[0].id).unwrap();
        let mut ids: Vec<_> = entries.iter().map(Entry::name).collect();
        ids.sort();
        let all = "APP-1 WEB-10 WEB-11 WEB-4 WEB-5 WEB-6 WEB-7 WEB-8 WEB-9";
        assert_eq!(ids.join(" "), all);
    }

    #[test]
    fn only_plain_web_addresses_can_be_opened() {
        for (text, host) in [
            ("https://example.org/crash/1182", "example.org"),
            ("HTTP://Example.org:8080/?q=a%20b#c", "Example.org"),
            ("http://[::1]/x", "::1"),
        ] {
            assert_eq!(web_host(text).as_deref(), Some(host), "{text}");
        }
        for text in [
            "",
            "example.org",
            "/etc/passwd",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>",
            "ssh://example.org",
            "steam://run/1",
            "httpss://example.org",
            "https:example.org",
            "https:///path",
            "https://",
            " https://example.org",
            "https://example.org/a b",
            "https://example.org/\nfile:///etc/passwd",
            "https://example.org\\@other.example",
            "https://bank.example@other.example/",
            "https://example.org/\u{202e}gpj.exe",
            "https://exa\u{200b}mple.org",
            "https://example.org/\"--new-window",
            "-https://example.org",
        ] {
            assert_eq!(web_host(text), None, "{text:?}");
        }
    }

    #[test]
    fn hidden_characters_are_shown() {
        assert_eq!(shown("a\nb\u{202e}c", 9), "a\\u{a}b\\u{202e}c");
        assert_eq!(shown("<b>ä &amp;</b>", 99), "<b>ä &amp;</b>");
        assert_eq!(shown("abcdef", 3), "abc…");
        assert_eq!(shown("abc", 3), "abc");
    }
}
