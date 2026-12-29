use poise::serenity_prelude as serenity;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

const MAX_CHANNELS: usize = 1_000;
const MESSAGES_PER_CHANNEL: usize = 5;
const MAX_CONTENT_CHARS: usize = 1_000;

#[derive(Clone, Debug)]
pub struct SnipedMessage {
    pub id: serenity::MessageId,
    pub author_id: serenity::UserId,
    pub author_name: String,
    pub content: String,
    pub timestamp: i64,
}

#[derive(Default)]
struct ChannelSnipes {
    recent: VecDeque<SnipedMessage>,
    deleted: Option<SnipedMessage>,
    edited: Option<(SnipedMessage, String)>,
}

static SNIPES: OnceLock<Mutex<HashMap<serenity::ChannelId, ChannelSnipes>>> = OnceLock::new();

fn store() -> &'static Mutex<HashMap<serenity::ChannelId, ChannelSnipes>> {
    SNIPES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn clamp_content(content: &str) -> String {
    content.chars().take(MAX_CONTENT_CHARS).collect()
}

pub fn remember(message: &serenity::Message) {
    let Ok(mut channels) = store().lock() else {
        return;
    };
    if !channels.contains_key(&message.channel_id) && channels.len() >= MAX_CHANNELS {
        if let Some(channel_id) = channels.keys().next().copied() {
            channels.remove(&channel_id);
        }
    }
    let channel = channels.entry(message.channel_id).or_default();
    if channel.recent.iter().any(|entry| entry.id == message.id) {
        return;
    }
    channel.recent.push_back(SnipedMessage {
        id: message.id,
        author_id: message.author.id,
        author_name: message.author.name.clone(),
        content: clamp_content(&message.content),
        timestamp: message.timestamp.unix_timestamp(),
    });
    while channel.recent.len() > MESSAGES_PER_CHANNEL {
        channel.recent.pop_front();
    }
}

pub fn record_delete(channel_id: serenity::ChannelId, message_id: serenity::MessageId) {
    let Ok(mut channels) = store().lock() else {
        return;
    };
    let Some(channel) = channels.get_mut(&channel_id) else {
        return;
    };
    if let Some(index) = channel
        .recent
        .iter()
        .position(|entry| entry.id == message_id)
    {
        channel.deleted = channel.recent.remove(index);
    }
}

pub fn record_edit(
    channel_id: serenity::ChannelId,
    message_id: serenity::MessageId,
    old_content: Option<&str>,
    new_content: &str,
    author_id: serenity::UserId,
    author_name: &str,
    timestamp: i64,
) {
    let Ok(mut channels) = store().lock() else {
        return;
    };
    if !channels.contains_key(&channel_id) && channels.len() >= MAX_CHANNELS {
        if let Some(previous_id) = channels.keys().next().copied() {
            channels.remove(&previous_id);
        }
    }
    let channel = channels.entry(channel_id).or_default();
    let previous = old_content.map(clamp_content).or_else(|| {
        channel
            .recent
            .iter()
            .find(|entry| entry.id == message_id)
            .map(|entry| entry.content.clone())
    });
    if let Some(previous) = previous {
        let snapshot = SnipedMessage {
            id: message_id,
            author_id,
            author_name: author_name.to_owned(),
            content: previous,
            timestamp,
        };
        channel.edited = Some((snapshot, clamp_content(new_content)));
    }
    if let Some(entry) = channel
        .recent
        .iter_mut()
        .find(|entry| entry.id == message_id)
    {
        entry.content = clamp_content(new_content);
    }
}

pub fn latest_deleted(channel_id: serenity::ChannelId) -> Option<SnipedMessage> {
    store().lock().ok()?.get(&channel_id)?.deleted.clone()
}

pub fn latest_edited(channel_id: serenity::ChannelId) -> Option<(SnipedMessage, String)> {
    store().lock().ok()?.get(&channel_id)?.edited.clone()
}
