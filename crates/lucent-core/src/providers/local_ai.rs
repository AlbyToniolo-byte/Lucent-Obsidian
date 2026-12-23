//! AI models that run on this PC, through a server the user already started: llama.cpp, Ollama or LM Studio. All three
//! answer the same OpenAI-style API on a port of this PC, so one path serves them, and nothing said leaves the PC.
//! Lucent installs, starts and downloads nothing (upstream does, through Ollama).
//!
//! A model big enough to be trusted with it (`can_act`) also reads Lucent's settings and may ask to change some; the app
//! checks and makes each change (`lucent-app/src/settings/ask.rs`), the model never writes one.

use std::time::Duration;

use serde_json::{Value, json};

use super::chat::Turn;

/// What a local model's id starts with in the chat: `local:<port>:<model>`.
pub const PREFIX: &str = "local:";
/// The default ports of llama.cpp, Ollama and LM Studio.
const PORTS: [u16; 3] = [8080, 11434, 1234];
/// A first reply loads the model into memory first, which takes a while on a slow disk.
const REPLY_TIMEOUT: Duration = Duration::from_secs(300);
/// The conversation sent, in chars: with the settings list it stays well inside a 16k-token context.
const TALK_BUDGET: usize = 12_000;
/// Smaller models (billions of parameters) change settings nobody asked for (upstream's measures, 2026-12-22).
const ACT_PARAMS: f64 = 14.0;

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    // This PC only: no proxy, and a server that redirects elsewhere is not followed.
    reqwest::Client::builder().timeout(timeout).no_proxy().redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())
}

/// The port and model of a chat id, None when it is not a local one of ours. Pure.
fn target(id: &str) -> Option<(u16, &str)> {
    let (port, model) = id.strip_prefix(PREFIX)?.split_once(':')?;
    let port = port.parse().ok().filter(|p| PORTS.contains(p))?;
    (!model.is_empty()).then_some((port, model))
}

/// A local model's own name, None for any other AI. Pure.
pub fn model_name(id: &str) -> Option<&str> {
    target(id).map(|t| t.1)
}

/// The ids of an OpenAI-style `/v1/models` answer, without the models that only make embeddings. Pure.
fn parse_models(v: &Value) -> Vec<String> {
    let ids = v.get("data").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.get("id")?.as_str());
    ids.filter(|m| !m.trim().is_empty() && !m.to_ascii_lowercase().contains("embed")).map(String::from).collect()
}

/// The models of the servers running now, as chat ids; empty when there is none. Loads no model.
pub async fn chat_ids() -> Vec<String> {
    let Ok(c) = client(Duration::from_secs(2)) else { return Vec::new() };
    let ask = |port: u16| {
        let c = c.clone();
        async move {
            let v: Value = c.get(format!("http://127.0.0.1:{port}/v1/models")).send().await.ok()?.json().await.ok()?;
            Some(parse_models(&v).into_iter().map(|m| format!("{PREFIX}{port}:{m}")).collect::<Vec<_>>())
        }
    };
    let (a, b, d) = tokio::join!(ask(PORTS[0]), ask(PORTS[1]), ask(PORTS[2]));
    [a, b, d].into_iter().flatten().flatten().collect()
}

/// Whether a model may change settings: its name says it is big enough (« Qwen4-35B-A3B », « gpt-oss:20b »). A name
/// without a size may not. Pure.
pub fn can_act(model: &str) -> bool {
    let name = model.to_ascii_lowercase();
    let sizes = name.split(|c: char| !c.is_ascii_alphanumeric() && c != '.').filter_map(|w| w.strip_suffix('b')?.parse::<f64>().ok());
    sizes.fold(0.0, f64::max) >= ACT_PARAMS
}

/// The conversation as chat messages after `system`, newest turns kept: the user's as `user`, every AI's as
/// `assistant`. Pure.
fn messages(system: &str, turns: &[Turn]) -> Vec<Value> {
    let mut left = TALK_BUDGET;
    let mut kept = Vec::new();
    for t in turns.iter().rev() {
        let text = t.text.trim();
        if text.len() > left && !kept.is_empty() {
            break;
        }
        left = left.saturating_sub(text.len());
        kept.push(json!({ "role": if t.who == "user" { "user" } else { "assistant" }, "content": text }));
    }
    kept.push(json!({ "role": "system", "content": system }));
    kept.reverse();
    kept
}

/// The reply without a reasoning model's `<think>…</think>` part (its opening tag may be left out). Pure.
fn without_thinking(text: &str) -> String {
    text.rsplit_once("</think>").map_or(text, |(_, reply)| reply).trim().to_string()
}

/// What a local model answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Text(String),
    /// (setting number in the catalog, value), as the model wrote them: checked by whoever applies them.
    Changes(Vec<(usize, String)>),
}

/// The settings an answer asks to change, else its text. Pure.
fn parse_answer(status: u16, v: &Value) -> Result<Answer, String> {
    let message = v.pointer("/choices/0/message").unwrap_or(&Value::Null);
    let calls = message.get("tool_calls").and_then(Value::as_array).into_iter().flatten().filter(|c| c.pointer("/function/name").is_some_and(|n| n == "change_settings"));
    let changes: Vec<(usize, String)> = calls
        .filter_map(|c| {
            // A JSON text by the API's rules; some servers send the object itself.
            let args = c.pointer("/function/arguments")?;
            let args = args.as_str().map_or_else(|| Some(args.clone()), |s| serde_json::from_str(s).ok())?;
            Some(args.get("changes")?.as_str()?.to_string())
        })
        .flat_map(|list| list.split([';', '\n']).map(String::from).collect::<Vec<_>>())
        .filter_map(|one| one.split_once('=').and_then(|(n, v)| Some((n.trim().parse().ok()?, v.trim().to_string()))))
        .collect();
    if !changes.is_empty() {
        return Ok(Answer::Changes(changes));
    }
    let text = without_thinking(message.get("content").and_then(Value::as_str).unwrap_or(""));
    if (200..300).contains(&status) && !text.is_empty() {
        return Ok(Answer::Text(text));
    }
    let why = v.pointer("/error/message").or_else(|| v.get("error")).and_then(Value::as_str).unwrap_or("empty answer");
    Err(format!("{} (HTTP {status})", why.chars().take(300).collect::<String>()))
}

/// One reply from the local model `id`. `catalog`, Lucent's settings one numbered line each, is only shown to a model that
/// may change them (`can_act`).
pub async fn reply(id: &str, turns: &[Turn], catalog: &str) -> Result<Answer, String> {
    let (port, model) = target(id).ok_or_else(|| format!("« {id} » is not a local model"))?;
    let act = can_act(model) && !catalog.is_empty();
    let system = if act {
        format!(
            "You are a helpful assistant inside Lucent, a dock and taskbar app for Windows. Answer in the user's language, in plain text; short Markdown lists are fine.\n\
            You can change Lucent's settings with the change_settings tool, and only with it: never say a setting was changed without calling it.\n\
            Call it when the user asks for a change to Lucent, in an order, a polite question, a complaint about how Lucent behaves, or a yes to a change you proposed. Change only what was asked, nothing extra; several changes go in one call.\n\
            Do not call it for general talk, questions about what a setting does, texts to write or translate, or requests about other things (a TV, a lamp, a reminder). If you are not sure which setting is meant, ask.\n\
            What is not in the list (adding widgets, pinning apps, accounts, administrator rights) you cannot do: say so.\n\n\
            Settings, as number. name [section]: values (now: current value)\n{catalog}"
        )
    } else {
        "You are a helpful assistant in a desktop app. Answer in the user's language, in plain text; short Markdown lists are fine. You cannot change the app's settings: never say that you did.".to_string()
    };
    let mut body = json!({
        "model": model, "stream": false, "messages": messages(&system, turns),
        // llama.cpp: a reasoning model answers at once. The other servers ignore it.
        "chat_template_kwargs": { "enable_thinking": false },
    });
    if act {
        body["temperature"] = 0.into();
        body["tools"] = json!([{ "type": "function", "function": {
            "name": "change_settings",
            "description": "Change one or more of Lucent's settings.",
            // One flat text: some models forget the closing brackets of a nested list.
            "parameters": { "type": "object", "required": ["changes"], "properties": { "changes": {
                "type": "string",
                "description": "number=value for each change, separated by ;  The value is one of the setting's listed values, exactly as written, or for a range: a number in it, or more / less when the user gives no amount. Example: 12=on; 40=0.5; 41=more"
            } } }
        } }]);
    }
    let resp = client(REPLY_TIMEOUT)?.post(format!("http://127.0.0.1:{port}/v1/chat/completions")).json(&body).send().await.map_err(|e| {
        if e.is_timeout() { format!("{model}: no answer in 5 minutes") } else { format!("{model}: its server is no longer running") }
    })?;
    let status = resp.status().as_u16();
    let v: Value = resp.json().await.map_err(|_| format!("{model}: HTTP {status}"))?;
    parse_answer(status, &v).map_err(|e| format!("{model}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_local_servers_own_models_are_reached() {
        assert_eq!(target("local:11434:gemma3:4b"), Some((11434, "gemma3:4b")));
        for bad in ["claude", "local:gemma3:4b", "local:22:x", "local:8080:", "local:8080@evil.com:x"] {
            assert_eq!(target(bad), None, "{bad}");
        }
        assert_eq!(model_name("local:8080:Qwen4-35B"), Some("Qwen4-35B"));
        let v = json!({ "data": [{ "id": "Qwen4-35B" }, { "id": "nomic-embed-text" }, { "id": " " }, {}] });
        assert_eq!(parse_models(&v), ["Qwen4-35B"]);
        assert!(parse_models(&json!({ "hello": 1 })).is_empty());
    }

    #[test]
    fn only_a_big_model_may_change_settings() {
        for m in ["Qwen4-35B", "Qwen4-35B-A3B-Uncensored", "gpt-oss:20b", "openai/gpt-oss-120b"] {
            assert!(can_act(m), "{m}");
        }
        for m in ["DeepSeek-R1-8B", "gemma3:4b", "llama3.2:3b", "qwen3:0.6b", "mistral", "model-Q4_K_XL"] {
            assert!(!can_act(m), "{m}");
        }
    }

    #[test]
    fn an_answer_is_changes_text_or_an_error() {
        let call = |args: Value| json!({ "choices": [{ "message": { "content": null, "tool_calls": [{ "function": { "name": "change_settings", "arguments": args } }] } }] });
        let want = Ok(Answer::Changes(vec![(12, "on".into()), (40, "0.5".into())]));
        assert_eq!(parse_answer(200, &call(json!("{\"changes\":\"12=on; 40 = 0.5; nonsense\"}"))), want);
        assert_eq!(parse_answer(200, &call(json!({ "changes": "12=on\n40=0.5" }))), want);
        assert!(parse_answer(200, &call(json!("{broken"))).is_err());
        let said = |t: &str| json!({ "choices": [{ "message": { "content": t } }] });
        assert_eq!(parse_answer(200, &said("<think>hm</think>\n Hi ")), Ok(Answer::Text("Hi".into())));
        assert_eq!(parse_answer(200, &said("hm</think>Hi")), Ok(Answer::Text("Hi".into())));
        assert_eq!(parse_answer(500, &json!({ "error": { "message": "out of memory" } })), Err("out of memory (HTTP 500)".into()));
    }

    #[test]
    fn a_long_conversation_keeps_its_newest_turns() {
        let turns: Vec<Turn> = (0..40).map(|i| Turn { who: if i % 2 == 0 { "user" } else { "claude" }.into(), text: format!("{i} {}", "x".repeat(1000)) }).collect();
        let m = messages("rules", &turns);
        assert_eq!((m[0]["role"].as_str(), m[0]["content"].as_str()), (Some("system"), Some("rules")));
        assert!(m.len() > 5 && m.len() < 15 && m.last().unwrap()["content"].as_str().unwrap().starts_with("39 "));
        // One huge message alone still goes out.
        assert_eq!(messages("rules", &[Turn { who: "user".into(), text: "y".repeat(50_000) }]).len(), 2);
    }
}
