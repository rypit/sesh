//! Fakes of the outside services the core reaches through its seams
//! (specs/037 contract §13): an agent's runtime that plays a script, and
//! Open WebUI's chats. ntfy's is `world::Recorder`.

use crate::core::cx::RunId;
use crate::core::runs::post::{Chats, Post, PostFailed, Posted};
use crate::core::runs::scheduler::{Reply, RunRequest, Runtime, RuntimeFailed};
use futures_util::future::BoxFuture;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// One run's script: what the agent does, given its request.
pub(crate) type Script =
    Box<dyn FnOnce(RunRequest) -> BoxFuture<'static, Result<Reply, RuntimeFailed>> + Send>;

/// Each agent's runtime: plays one script a run of that agent, in order;
/// with none left it replies with nothing. It keeps every request.
#[derive(Default)]
pub(crate) struct FakeRuntime {
    scripts: Mutex<HashMap<String, VecDeque<Script>>>,
    seen: Mutex<Vec<RunRequest>>,
}

impl FakeRuntime {
    /// `agent`'s next run plays `script`.
    pub fn then<F>(&self, agent: &str, script: F)
    where
        F: FnOnce(RunRequest) -> BoxFuture<'static, Result<Reply, RuntimeFailed>> + Send + 'static,
    {
        self.scripts
            .lock()
            .unwrap()
            .entry(agent.to_string())
            .or_default()
            .push_back(Box::new(script));
    }

    /// `agent`'s next run replies `text` and calls nothing.
    pub fn reply(&self, agent: &str, text: &'static str) {
        self.then(agent, move |_| {
            Box::pin(async move {
                Ok(Reply {
                    text: text.to_string(),
                })
            })
        });
    }

    /// Every request, in order.
    pub fn seen(&self) -> Vec<RunRequest> {
        self.seen.lock().unwrap().clone()
    }

    /// The runs it was asked to do.
    pub fn runs(&self) -> Vec<RunId> {
        self.seen().iter().map(|r| r.run).collect()
    }
}

impl Runtime for FakeRuntime {
    fn run<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Reply, RuntimeFailed>> {
        self.seen.lock().unwrap().push(req.clone());
        let next = self
            .scripts
            .lock()
            .unwrap()
            .get_mut(&req.agent.0)
            .and_then(VecDeque::pop_front);
        let req = req.clone();
        Box::pin(async move {
            match next {
                Some(s) => s(req).await,
                None => Ok(Reply::default()),
            }
        })
    }
}

/// Open WebUI's chats: each person's chats, by id; a main chat per agent
/// made on the first post that has none. Can be down, or refuse the key.
#[derive(Default)]
pub(crate) struct FakeChats {
    /// chat id -> owner.
    chats: Mutex<HashMap<String, String>>,
    posts: Mutex<Vec<(Post, String)>>,
    pub down: AtomicBool,
    pub key_refused: AtomicBool,
}

impl FakeChats {
    /// `owner` has a chat `chat`.
    pub fn own(&self, owner: &str, chat: &str) {
        self.chats
            .lock()
            .unwrap()
            .insert(chat.to_string(), owner.to_string());
    }

    /// The chat `chat` is deleted.
    pub fn delete(&self, chat: &str) {
        self.chats.lock().unwrap().remove(chat);
    }

    /// Every post, with the chat it went to.
    pub fn posts(&self) -> Vec<(Post, String)> {
        self.posts.lock().unwrap().clone()
    }
}

impl Chats for FakeChats {
    fn post<'a>(&'a self, post: &'a Post) -> BoxFuture<'a, Result<Posted, PostFailed>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(PostFailed::Down);
            }
            if self.key_refused.load(Ordering::SeqCst) {
                return Err(PostFailed::KeyRefused);
            }
            let mut chats = self.chats.lock().unwrap();
            let chat = match &post.chat {
                Some(c) if chats.get(c) == Some(&post.owner.0) => c.clone(),
                Some(_) => return Err(PostFailed::Gone),
                None => {
                    let main = format!("main-{}-{}", post.owner.0, post.agent.0);
                    chats.insert(main.clone(), post.owner.0.clone());
                    main
                }
            };
            self.posts
                .lock()
                .unwrap()
                .push((post.clone(), chat.clone()));
            Ok(Posted { chat })
        })
    }
}
