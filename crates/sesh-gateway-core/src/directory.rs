//! Who the people and agents are (specs/037 contract §4 steps 1 and 2): the
//! kernel's one lookup of the agents and users files.
//!
//! The kernel asks it on every action, so an agent removed from the file,
//! or one whose owner is gone, is refused at its next call. Nothing an
//! agent sends is looked up here except its token, by its hash.

use sesh_core::{Agent, AgentsFile, User, UsersFile};
use std::sync::RwLock;

/// The agents and the people, as they are now.
pub trait Directory: Send + Sync {
    /// The agent whose token this is.
    fn agent_by_token(&self, token: &str) -> Option<Agent>;
    /// The agent with this id.
    fn agent(&self, id: &str) -> Option<Agent>;
    /// The person with this name.
    fn user(&self, name: &str) -> Option<User>;
    /// Every person's name: whom the core's work for each owner is for.
    fn owners(&self) -> Vec<String>;
    /// The agents of the person named `owner`, in the file's order.
    fn agents_of(&self, owner: &str) -> Vec<Agent>;
}

/// A directory held in memory, which a test may change between calls.
#[derive(Default)]
pub struct Fixed {
    files: RwLock<(AgentsFile, UsersFile)>,
}

impl Fixed {
    pub fn new(agents: AgentsFile, users: UsersFile) -> Fixed {
        Fixed {
            files: RwLock::new((agents, users)),
        }
    }

    /// Changes the files, as `sesh agent` or `sesh user` would.
    pub fn change(&self, f: impl FnOnce(&mut AgentsFile, &mut UsersFile)) {
        let mut g = self.files.write().unwrap_or_else(|p| p.into_inner());
        let (a, u) = &mut *g;
        f(a, u);
    }

    fn read<T>(&self, f: impl FnOnce(&AgentsFile, &UsersFile) -> T) -> T {
        let g = self.files.read().unwrap_or_else(|p| p.into_inner());
        f(&g.0, &g.1)
    }
}

/// The agents and users files as the gateway reads them (`sesh agent` and
/// `sesh user` write them): each read again when its modification time
/// changes, so a change takes effect at the next call without a restart.
/// A file that can't be read or parsed is empty: no agent, no person.
pub struct Files {
    agents: std::path::PathBuf,
    users: std::path::PathBuf,
    seen: std::sync::Mutex<(Option<std::time::SystemTime>, Option<std::time::SystemTime>)>,
    held: Fixed,
}

impl Files {
    pub fn new(
        agents: impl Into<std::path::PathBuf>,
        users: impl Into<std::path::PathBuf>,
    ) -> Files {
        let f = Files {
            agents: agents.into(),
            users: users.into(),
            seen: std::sync::Mutex::new((None, None)),
            held: Fixed::default(),
        };
        f.fresh();
        f
    }

    fn mtime(p: &std::path::Path) -> Option<std::time::SystemTime> {
        std::fs::metadata(p).and_then(|m| m.modified()).ok()
    }

    /// Reads again what changed on disk.
    fn fresh(&self) -> &Fixed {
        let (a, u) = (Self::mtime(&self.agents), Self::mtime(&self.users));
        let mut seen = self.seen.lock().unwrap_or_else(|p| p.into_inner());
        if seen.0 != a || a.is_none() {
            let file = std::fs::read_to_string(&self.agents)
                .ok()
                .and_then(|t| AgentsFile::parse(&t).ok())
                .unwrap_or_default();
            self.held.change(|agents, _| *agents = file);
            seen.0 = a;
        }
        if seen.1 != u || u.is_none() {
            let file = std::fs::read_to_string(&self.users)
                .ok()
                .and_then(|t| UsersFile::parse(&t).ok())
                .unwrap_or_default();
            self.held.change(|_, users| *users = file);
            seen.1 = u;
        }
        &self.held
    }
}

impl Directory for Files {
    fn agent_by_token(&self, token: &str) -> Option<Agent> {
        self.fresh().agent_by_token(token)
    }

    fn agent(&self, id: &str) -> Option<Agent> {
        self.fresh().agent(id)
    }

    fn user(&self, name: &str) -> Option<User> {
        self.fresh().user(name)
    }

    fn owners(&self) -> Vec<String> {
        self.fresh().owners()
    }

    fn agents_of(&self, owner: &str) -> Vec<Agent> {
        self.fresh().agents_of(owner)
    }
}

impl Directory for Fixed {
    fn agent_by_token(&self, token: &str) -> Option<Agent> {
        self.read(|a, _| a.by_token(token).cloned())
    }

    fn agent(&self, id: &str) -> Option<Agent> {
        self.read(|a, _| a.get(id).cloned())
    }

    fn user(&self, name: &str) -> Option<User> {
        // An empty name is nobody.
        if name.is_empty() {
            return None;
        }
        self.read(|_, u| u.get(name).cloned())
    }

    fn owners(&self) -> Vec<String> {
        self.read(|_, u| u.users.iter().map(|u| u.name.clone()).collect())
    }

    fn agents_of(&self, owner: &str) -> Vec<Agent> {
        if owner.is_empty() {
            return vec![];
        }
        self.read(|a, _| {
            a.agents
                .iter()
                .filter(|x| x.owner == owner)
                .cloned()
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_are_read_again_when_they_change_and_a_bad_one_is_nobody() {
        let dir = std::env::temp_dir().join(format!("sesh-dir-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (agents, users) = (dir.join("agents.toml"), dir.join("users.toml"));
        let user = |name: &str| User {
            name: name.into(),
            topic: format!("t-{name}"),
            language: None,
            units: None,
            dates: None,
        };
        let write = |names: &[&str]| {
            let f = UsersFile {
                users: names.iter().map(|n| user(n)).collect(),
            };
            std::fs::write(&users, toml::to_string(&f).unwrap()).unwrap();
        };
        write(&["ana"]);
        let d = Files::new(&agents, &users);
        assert!(d.user("ana").is_some());
        assert_eq!(d.owners(), vec!["ana".to_string()]);
        assert!(d.agent("a1").is_none(), "no agents file: no agents");
        // A later write is seen at the next call (the time is set, so a
        // write within the same second still counts).
        write(&["ana", "ben"]);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&users)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(d.user("ben").is_some());
        std::fs::write(&users, "not = [toml").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&users)
            .unwrap()
            .set_modified(later + std::time::Duration::from_secs(5))
            .unwrap();
        assert!(
            d.user("ana").is_none(),
            "a file that doesn't parse is nobody"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
