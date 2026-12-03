//! Foreign provider adapters. OpenRouter speaks Anthropic Messages directly;
//! OpenAI-compatible providers use the Chat Completions translation here.

pub mod antigravity;

use serde_json::{Map, Value};

pub mod openai;
pub mod openai_responses;

/// Claude Code can change the reasoning effort mid-conversation. On the
/// Anthropic Messages wire format that is a content-less `system` message
/// carrying `output_config` (OpenRouter calls it `configuration_update`).
///
/// Only a handful of flagship models accept that form; aggregators forward
/// it verbatim and every other upstream answers 400 with "Mid-conversation
/// reasoning effort (configuration_update) is not supported on <model>".
/// A foreign route replays the whole branch in a single request, so the
/// historical placement has no meaning: fold the last update into the
/// request-level `output_config` (which providers already understand) and
/// drop the marker message. A system message that also carries text is kept
/// for its text.
pub fn fold_midconversation_effort(body: &mut Value) {
    let Some(object) = body.as_object_mut() else {
        return;
    };
    let Some(messages) = object.get_mut("messages").and_then(Value::as_array_mut) else {
        return;
    };

    let mut update: Option<Value> = None;
    messages.retain_mut(|message| {
        let Some(map) = message.as_object_mut() else {
            return true;
        };
        if map.get("role").and_then(Value::as_str) != Some("system") {
            return true;
        }
        let Some(value) = map.remove("output_config") else {
            return true;
        };
        update = Some(value);
        !is_empty_content(map.get("content"))
    });

    let Some(update) = update.and_then(|value| value.as_object().cloned()) else {
        return;
    };
    let target = object
        .entry("output_config")
        .or_insert_with(|| Value::Object(Map::new()));
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    if let Some(target) = target.as_object_mut() {
        for (key, value) in update {
            target.insert(key, value);
        }
    }
}

/// True when the request contains at least one image block, anywhere in the
/// conversation. Claude Code replays the whole branch on every request, so an
/// image sent once keeps affecting all later turns.
pub fn has_images(body: &Value) -> bool {
    fn in_blocks(blocks: &[Value]) -> bool {
        blocks
            .iter()
            .any(|block| match block.get("type").and_then(Value::as_str) {
                Some("image") => true,
                Some("tool_result") => block
                    .get("content")
                    .and_then(Value::as_array)
                    .is_some_and(|content| in_blocks(content)),
                _ => false,
            })
    }
    body.get("messages")
        .and_then(Value::as_array)
        .is_some_and(|messages| {
            messages.iter().any(|message| {
                message
                    .get("content")
                    .and_then(Value::as_array)
                    .is_some_and(|content| in_blocks(content))
            })
        })
}

/// Replace image blocks with a text placeholder when the routed model has no
/// vision capability. Text-only upstreams reject the whole request otherwise:
/// OpenRouter answers 404 "No endpoints found that support image input", which
/// Claude Code reports as "the selected model may not exist". Returns how many
/// images were replaced.
pub fn strip_images(body: &mut Value, model_label: &str) -> usize {
    let placeholder = format!(
        "[Image omitted: the active model ({model_label}) does not support image input. \
         If the image matters, ask the user to switch to a vision-capable model in /model.]"
    );
    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return 0;
    };
    let mut removed = 0;
    for message in messages {
        if let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) {
            removed += replace_images(content, &placeholder);
        }
    }
    removed
}

fn replace_images(blocks: &mut [Value], placeholder: &str) -> usize {
    let mut removed = 0;
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("image") => {
                *block = serde_json::json!({"type": "text", "text": placeholder});
                removed += 1;
            }
            Some("tool_result") => {
                if let Some(content) = block.get_mut("content").and_then(Value::as_array_mut) {
                    removed += replace_images(content, placeholder);
                }
            }
            _ => {}
        }
    }
    removed
}

fn is_empty_content(content: Option<&Value>) -> bool {
    match content {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.trim().is_empty(),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn folds_midconversation_effort_into_the_request() {
        let mut body = json!({
            "model": "m",
            "output_config": {"effort": "medium", "format": {"type": "json"}},
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": "hello"},
                {"role": "system", "content": [], "output_config": {"effort": "high"}},
                {"role": "user", "content": "bye"}
            ]
        });
        fold_midconversation_effort(&mut body);
        assert_eq!(body["output_config"]["effort"], "high");
        // Fields the update does not mention are preserved.
        assert_eq!(body["output_config"]["format"]["type"], "json");
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3);
        assert!(messages.iter().all(|m| m.get("output_config").is_none()));
    }

    #[test]
    fn keeps_a_system_message_that_also_has_text() {
        let mut body = json!({
            "messages": [
                {"role": "system", "content": [{"type": "text", "text": "context"}]},
                {"role": "system", "content": [{"type": "text", "text": "note"}], "output_config": {"effort": "low"}},
                {"role": "user", "content": "hi"}
            ]
        });
        fold_midconversation_effort(&mut body);
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1]["content"][0]["text"], "note");
        assert!(messages[1].get("output_config").is_none());
        assert_eq!(body["output_config"]["effort"], "low");
    }

    #[test]
    fn detects_and_strips_images_everywhere() {
        let original = json!({
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "look"},
                    {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AAA"}}
                ]},
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "t1", "content": [
                        {"type": "text", "text": "screenshot"},
                        {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "BBB"}}
                    ]}
                ]}
            ]
        });
        assert!(has_images(&original));

        let mut body = original.clone();
        assert_eq!(strip_images(&mut body, "Baidu ERNIE"), 2);
        assert!(!has_images(&body));
        assert_eq!(body["messages"][0]["content"][0]["text"], "look");
        let note = body["messages"][1]["content"][0]["content"][1]["text"]
            .as_str()
            .unwrap();
        assert!(note.contains("does not support image input"));
        // The surrounding tool_result keeps its shape.
        assert_eq!(body["messages"][1]["content"][0]["type"], "tool_result");

        let mut text_only = json!({"messages": [{"role": "user", "content": "hi"}]});
        assert!(!has_images(&text_only));
        assert_eq!(strip_images(&mut text_only, "Baidu ERNIE"), 0);
    }

    #[test]
    fn leaves_ordinary_requests_alone() {
        let original = json!({
            "messages": [{"role": "user", "content": "hi"}],
            "output_config": {"effort": "max"}
        });
        let mut body = original.clone();
        fold_midconversation_effort(&mut body);
        assert_eq!(body, original);
    }
}
