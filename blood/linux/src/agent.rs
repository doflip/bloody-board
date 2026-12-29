//! The agent that holds a task: the Agent row in Details, and handing the task back. Agents claim
//! tasks; the app never does.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{accessible, glib};
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError, Task, TaskStatus};
use crate::icons::Icon;
use crate::links::shown;
use crate::panel::{Content, Parts, What, property};
use crate::state::format_bridge_error;
use crate::ui::App;
use crate::waiting::SignAt;
use crate::widgets::{self, hbox, vbox};

/// The core takes no longer name and only small letters, digits, `.`, `-` and `_`. The data file can
/// still hold any other text that another program has put there.
const LONGEST_NAME: usize = 32;

fn is_valid_name(name: &str) -> bool {
    let fits =
        |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_');
    (1..=LONGEST_NAME).contains(&name.len()) && name.chars().all(fits)
}

/// An agent's name as it is shown.
pub fn agent_name(task: &Task) -> String {
    if task.agent.trim().is_empty() {
        return "Unknown agent".to_string();
    }
    shown(&task.agent, LONGEST_NAME)
}

/// `codex · Working`, or the name alone when its claim ended with the task. `None` if no agent ever
/// had the task.
fn agent_state(task: &Task) -> Option<String> {
    let session = task.agent_session;
    if task.agent.is_empty() && !session.holds() {
        return None;
    }
    let name = agent_name(task);
    Some(match session.label() {
        "" => name,
        state => format!("{name} · {state}"),
    })
}

/// Hands the task back, but only from `agent`: another one may have taken it over meanwhile. It is no
/// failure if nobody holds it any more.
fn release(bridge: &Bridge, task_id: &str, agent: &str) -> Result<Task, BridgeError> {
    let taken_over = |now: &Task| {
        let message = format!(
            "{} has taken this task over from {}. Nothing was released.",
            agent_name(now),
            shown(agent, LONGEST_NAME)
        );
        BridgeError::local("invalid_input", message)
    };
    let other_holder = || -> Result<Option<Task>, BridgeError> {
        let now = bridge.task(task_id)?;
        Ok(now.filter(|now| now.agent_session.holds() && now.agent != agent))
    };
    let valid = is_valid_name(agent);
    if !valid && let Some(now) = other_holder()? {
        // The core can't compare such a name.
        return Err(taken_over(&now));
    }
    match bridge.release_task(task_id, valid.then_some(agent)) {
        Err(err) if err.kind == "invalid_input" => {
            let now = other_holder()?;
            Err(now.map_or(err, |now| taken_over(&now)))
        }
        answer => answer,
    }
}

/// The row in Details. It is not there for a task that no agent ever had.
pub struct AgentRow {
    pub root: gtk::Box,
    state: gtk::Label,
    /// Says that saving the chosen status ends the claim.
    end: gtk::Label,
    release: gtk::Button,
}

impl AgentRow {
    pub fn new() -> Self {
        let text = vbox(1);
        text.set_valign(gtk::Align::Center);
        let line = |class| {
            let line = widgets::paragraph("", class);
            line.set_xalign(1.0);
            line.set_justify(gtk::Justification::Right);
            line.set_max_width_chars(24);
            text.append(&line);
            line
        };
        let (state, end) = (line("bb-agent"), line("bb-agent-end"));
        end.set_visible(false);
        let release = widgets::text_button("Release", "bb-secondary");
        let value = hbox(8);
        value.append(&text);
        value.append(&release);
        let root = property(Icon::Spark, "Agent", &value);
        root.set_visible(false);
        Self {
            root,
            state,
            end,
            release,
        }
    }
}

impl Parts {
    pub fn show_agent(&self, task: &Task) {
        let row = &self.agent;
        let (state, holds) = (agent_state(task), task.agent_session.holds());
        if !holds && row.release.is_focus() {
            self.focus_tab();
        }
        row.root.set_visible(state.is_some());
        row.state.set_text(&state.unwrap_or_default());
        row.release.set_visible(holds);
        let name = agent_name(task);
        let tip = format!("Hand it back from {name} so another agent can claim it");
        row.release.set_tooltip_text(Some(&tip));
        let label = format!("Release from {name}");
        row.release
            .update_property(&[accessible::Property::Label(&label)]);
    }

    /// Says beside the claim that saving the chosen status ends it. Returns the words if they are new.
    pub fn show_claim_end(&self) -> Option<String> {
        let (content, edit) = (self.content.borrow(), self.edit());
        let chosen = content.lane(&edit.draft.lane_id);
        let ends = chosen.filter(|lane| {
            content.task.agent_session.holds()
                && lane.status == TaskStatus::Done
                && lane.id != content.task.lane_id
        });
        let words = ends.map(|lane| format!("Ends when saved as {}", lane.name));
        let end = &self.agent.end;
        let news = words.clone().filter(|words| end.text() != *words);
        end.set_visible(words.is_some());
        end.set_text(&words.unwrap_or_default());
        news.map(|words| format!("Agent {}: {words}", agent_name(&content.task)))
    }
}

impl App {
    pub fn connect_agent(self: &Rc<Self>, parts: &Rc<Parts>) {
        let (app, weak) = (Rc::clone(self), Rc::downgrade(parts));
        parts.agent.release.connect_clicked(move |_| {
            if let Some(parts) = weak.upgrade()
                && !app.is_double_click()
            {
                app.release_task(&parts.content.borrow());
            }
        });
    }

    /// Hands the task back from the agent that the panel shows, at once and without the edits.
    fn release_task(self: &Rc<Self>, content: &Content) {
        let agent = content.task.agent.clone();
        let Some(request) = self.request(content, What::Release(agent.clone())) else {
            return;
        };
        let name = agent_name(&content.task);
        let item = (request.name.clone(), format!("Release from {name}"));
        let underway = self.underway(Some(item), SignAt::Task(request.task_id.clone()));
        let app = Rc::clone(self);
        glib::spawn_future_local(async move {
            let id = request.task_id.clone();
            let job = move |bridge: &Bridge| release(bridge, &id, &agent);
            let answer = underway.write("Releasing", job).await;
            app.request_over(&request);
            match answer {
                Ok(_) => {
                    app.refreshed().await;
                    app.announce(&format!("Released from {name}"));
                }
                Err(err) => {
                    // It shows who holds the task now.
                    app.refresh();
                    app.not_done(&request, "released", &format_bridge_error(&err));
                }
            }
        });
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bridge::AgentSession;
    use crate::draft::{self, Draft, Edit};
    use crate::state::BoardState;

    /// As an agent does it from its own program.
    pub fn claim(bridge: &Bridge, task: &Task, agent: &str) {
        let args = serde_json::json!({"id": task.id, "agent": agent, "force": true});
        bridge
            .call_raw("claim_task", Some(&args.to_string()))
            .unwrap();
    }

    fn block(bridge: &Bridge, task: &Task) {
        let args = serde_json::json!({"id": task.id, "session": "blocked"});
        bridge
            .call_raw("set_agent_session", Some(&args.to_string()))
            .unwrap();
    }

    fn board() -> (Bridge, Vec<crate::bridge::Lane>, Task) {
        let bridge = Bridge::open("").unwrap();
        let project = bridge.create_project("Agents", None).unwrap();
        let lanes = bridge.lanes(&project.id).unwrap();
        let task = bridge.create_task(&lanes[1].id, "Ship", false).unwrap();
        (bridge, lanes, task)
    }

    #[test]
    fn a_task_is_released_only_from_the_agent_that_was_shown() {
        let (bridge, lanes, task) = board();
        let now = || bridge.task(&task.id).unwrap().unwrap();
        assert_eq!(agent_state(&now()), None);
        // Nobody holds it, and that is what was wanted.
        assert_eq!(release(&bridge, &task.id, "codex").unwrap(), task);

        claim(&bridge, &task, "codex");
        assert_eq!(agent_state(&now()).unwrap(), "codex · Working");
        block(&bridge, &task);
        assert_eq!(agent_state(&now()).unwrap(), "codex · Blocked");
        let released = release(&bridge, &task.id, "codex").unwrap();
        assert_eq!(agent_state(&released).unwrap(), "codex · Idle");
        assert_eq!(released.lane_id, lanes[2].id);

        claim(&bridge, &task, "claude");
        for shown in ["codex", "Claude", "a b", ""] {
            let err = release(&bridge, &task.id, shown).unwrap_err();
            let why =
                format!("claude has taken this task over from {shown}. Nothing was released.");
            assert_eq!(format_bridge_error(&err), why);
            assert_eq!(now().agent_session, AgentSession::Working);
        }
        bridge.move_task(&task.id, &lanes[3].id, 0).unwrap();
        assert_eq!(agent_state(&now()).unwrap(), "claude");
        assert_eq!(
            release(&bridge, "gone", "codex").unwrap_err().kind,
            "not_found"
        );
    }

    #[test]
    fn any_text_can_be_the_name_of_an_agent() {
        let (_, _, task) = board();
        let named = |agent: &str| Task {
            agent: agent.to_string(),
            agent_session: AgentSession::Working,
            ..task.clone()
        };
        let long = named(&"a".repeat(5000));
        assert_eq!(
            agent_state(&long).unwrap(),
            format!("{}… · Working", "a".repeat(32))
        );
        let odd = named("x\n\u{202e}y");
        assert_eq!(agent_name(&odd), "x\\u{a}\\u{202e}y");
        assert_eq!(agent_state(&named("")).unwrap(), "Unknown agent · Working");
        for name in ["codex", "gpt-5.1_a", &"a".repeat(32)] {
            assert!(is_valid_name(name), "{name}");
        }
        for name in ["", "Codex", "a b", "ä", &"a".repeat(33)] {
            assert!(!is_valid_name(name), "{name}");
        }
    }

    #[test]
    fn a_claim_does_not_touch_the_edits() {
        let (bridge, lanes, task) = board();
        let mut edit = Edit::of(&task);
        edit.draft.title = "Ship it".to_string();
        edit.draft.notes = "Mine".to_string();
        claim(&bridge, &task, "codex");
        block(&bridge, &task);
        let held = bridge.task(&task.id).unwrap().unwrap();
        assert!(edit.conflicts(&held).is_empty());
        let saved = draft::save(&bridge, &task.id, &edit).unwrap();
        assert_eq!(
            (saved.title.as_str(), &saved.lane_id),
            ("Ship it", &lanes[2].id)
        );
        assert_eq!(agent_state(&saved).unwrap(), "codex · Blocked");

        // The person finishes it.
        let mut edit = Edit::of(&saved);
        edit.draft.lane_id = lanes[3].id.clone();
        let done = draft::save(&bridge, &task.id, &edit).unwrap();
        assert_eq!(Draft::of(&done).lane_id, lanes[3].id);
        assert_eq!(agent_state(&done).unwrap(), "codex");

        let mut state = BoardState::default();
        state.refresh_from(&bridge).unwrap();
        assert_eq!(agent_state(&state.tasks[0]).unwrap(), "codex");
    }
}
