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
}
