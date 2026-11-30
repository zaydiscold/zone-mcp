//! `zone mcp`: the library as Model Context Protocol tools over stdin and stdout.
//!
//! The server opens the SQLite file itself, so it works whether or not the daemon is running.
//! Standard output carries only protocol messages. Anything for a person goes to stderr.
//!
//! Every request reads the agents switch (`zone agents`, see agents.rs) from the library. While
//! it is off the server offers one tool that says so, and answers everything else with the
//! same sentence. A watcher tells the client within a few seconds when the switch changes, so
//! a client that keeps its lists sees the new ones without a restart.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow};
use rmcp::{
    ErrorData, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams, GetPromptResponse,
        GetPromptResult, GetSkillRequestParams, GetSkillResult, Implementation, JsonObject, ListPromptsResult,
        ListResourceTemplatesResult, ListResourcesResult, ListSkillsResult, ListToolsResult, PaginatedRequestParams, Prompt,
        PromptArgument, PromptMessage, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
        ResourceContents, ResourceTemplate, Role, ServerCapabilities, ServerConfig, Skill, SkillFrontmatter, SkillResource,
        SkillResources, Tool, ToolAnnotations,
    },
    service::{NotificationContext, RequestContext, RoleServer},
    transport::stdio,
};
use serde_json::json;

use crate::agents;
use crate::db::Db;
use crate::prompts;
use crate::resources;
use crate::tools::{self, Access};

/// How often a running server looks at the agents switch, to tell its client when it changed.
const WATCH_EVERY: Duration = Duration::from_secs(2);

/// The one tool a server offers while agent access is off. It has the name of the tool agents
/// call first anyway, so one that tries finds out why at once.
const OFF_TOOL: &str = "sync_status";

/// The built-in skill served over SEP-2640 (`io.modelcontextprotocol/skills`).
const SKILL_URI: &str = "skill://zone/SKILL.md";
const SKILL_NAME: &str = "zone";
const SKILL_DESCRIPTION: &str =
    "Read and triage the person's spoken library from the Zone iPhone app: voice notes, dictations, meeting transcripts and clips.";

/// Renders the built-in `SKILL.md` for this server's access level, ending with a newline.
fn skill_markdown(access: &Access) -> String {
    let mut out = format!(
        "---\nname: {SKILL_NAME}\ndescription: {SKILL_DESCRIPTION}\n---\n\n\
         # Zone\n\n{}\n\n\
         ## Workflows\n\n\
         - **Triage voice notes:** Call `list_items` with `kinds: [\"note\"]`, `unprocessed_only: true`, and `order: \"oldest\"` (follow `next_cursor` until empty). Use `get_items` for any note marked cut. Group actions into a concise checklist with each note's date. {}\n\
         - **Read the latest clip (\"the thing I just sent you\"):** Call `list_items` with `kinds: [\"clip\"]` and `limit: 1`, or read resource `zone://clip/latest`. Clips are exact text, not speech.\n\
         - **Summarize a meeting:** Call `list_items` with `kinds: [\"meeting\"]` (and `when` if a time was given), then `get_items` for the full transcript (`Speaker: words`). Pull out decisions, open questions, and action items.\n\
         - **Search speech:** Call `search_items`. It handles plurals, word forms, and misheard words from speech recognition. Fix obvious recognition mistakes from context and quote only as much as the task needs.\n",
        tools::instructions(&access.scope),
        if access.read_only {
            "This connection is read-only, so list the covered note ids instead of calling `mark_processed`."
        } else {
            "Once the person agrees, call `mark_processed` on the covered note ids so they do not come back."
        },
    );
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn built_in_skill(access: &Access) -> Skill {
    let body = skill_markdown(access);
    let frontmatter = SkillFrontmatter::new(SKILL_NAME, SKILL_DESCRIPTION);
    let resource = SkillResource::from_bytes(SKILL_URI, body.as_bytes());
    Skill::new(SKILL_URI, frontmatter, SkillResources::Files(vec![resource]))
}

pub struct ZoneServer {
    db: Arc<Mutex<Db>>,
    /// Whether this server may flag items, and which items it shows (see scope.rs).
    access: Access,
    /// The switch as the client was last told it.
    told_on: Arc<AtomicBool>,
}

impl ZoneServer {
    pub fn new(db: Db, access: Access) -> Self {
        let on = agents::enabled(&db);
        Self { db: Arc::new(Mutex::new(db)), access, told_on: Arc::new(AtomicBool::new(on)) }
    }

    /// Whether agents may use the library right now. Read on every request.
    fn agents_on(&self) -> bool {
        self.db.lock().map(|db| agents::enabled(&db)).unwrap_or(false)
    }

    fn tool_list(&self) -> Vec<Tool> {
        if !self.agents_on() {
            return vec![off_tool()];
        }
        tools::definitions(&self.access)
            .into_iter()
            .map(|def| {
                let schema: JsonObject = def.input_schema.as_object().cloned().unwrap_or_default();
                // Every tool works on the local library only, and repeating a call is harmless.
                let annotations = ToolAnnotations::with_title(def.title)
                    .read_only(def.read_only)
                    .destructive(false)
                    .idempotent(true)
                    .open_world(false);
                Tool::new(def.name, def.description, Arc::new(schema)).with_title(def.title).with_annotations(annotations)
            })
            .collect()
    }
}

/// The prompts this server offers, as MCP has them. None while agent access is off.
fn prompt_list(access: &Access) -> Vec<Prompt> {
    prompts::offered(&access.scope)
        .into_iter()
        .map(|def| {
            let arguments: Vec<PromptArgument> = def
                .args
                .iter()
                .map(|arg| {
                    let description = match arg.default {
                        Some(default) => format!("{} Default: {default}", arg.description),
                        None => arg.description.to_string(),
                    };
                    PromptArgument::new(arg.name).with_description(description).with_required(arg.required)
                })
                .collect();
            Prompt::new(def.id, Some(def.description), (!arguments.is_empty()).then_some(arguments)).with_title(def.title)
        })
        .collect()
}

/// The tool on offer while agent access is off.
fn off_tool() -> Tool {
    let schema: JsonObject = json!({ "type": "object", "properties": {}, "additionalProperties": false }).as_object().cloned().unwrap_or_default();
    let annotations = ToolAnnotations::with_title("Zone: agent access is off").read_only(true).destructive(false).idempotent(true).open_world(false);
    Tool::new(
        OFF_TOOL,
        "Agent access to Zone is turned off on this computer. Call this to get the exact words to tell the person, including how they turn it back on. No other Zone tool works until they do.",
        Arc::new(schema),
    )
    .with_title("Zone: agent access is off")
    .with_annotations(annotations)
}

impl ServerHandler for ZoneServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_tool_list_changed()
            .enable_prompts()
            .enable_prompts_list_changed()
            .enable_resources()
            .enable_resources_list_changed()
            .enable_skills()
            .build();
        let instructions = if self.agents_on() { tools::instructions(&self.access.scope) } else { agents::off_message() };
        ServerConfig::new(capabilities)
            .with_server_info(
                Implementation::new("zone", env!("CARGO_PKG_VERSION"))
                    .with_title("Zone")
                    .with_description("The person's dictations, voice notes and meeting transcripts from the Zone iPhone app, kept on this computer."),
            )
            .with_instructions(instructions)
    }

    /// Starts the watcher that tells the client when the agents switch changes.
    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        let (db, told_on, peer) = (self.db.clone(), self.told_on.clone(), context.peer);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(WATCH_EVERY).await;
                let Ok(on) = db.lock().map(|db| agents::enabled(&db)) else { return };
                if told_on.load(Ordering::SeqCst) == on {
                    continue;
                }
                // Tell the client first. Remembering the new position before it has heard
                // it means a failed notification is never retried, and the client keeps
                // the old tool list until it is restarted.
                let mut reached = false;
                for attempt in 0..3 {
                    if attempt > 0 {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                    if peer.notify_tool_list_changed().await.is_ok()
                        && peer.notify_prompt_list_changed().await.is_ok()
                        && peer.notify_resource_list_changed().await.is_ok()
                    {
                        reached = true;
                        break;
                    }
                }
                if !remember_switch(&told_on, on, reached) {
                    return;
                }
            }
        });
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tool_list()))
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        let list = if self.agents_on() { prompt_list(&self.access) } else { Vec::new() };
        Ok(ListPromptsResult::with_all_items(list))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        if !self.agents_on() {
            return Err(ErrorData::invalid_request(agents::off_message(), None));
        }
        let Some(def) = prompts::find(&request.name).filter(|def| def.offered(&self.access.scope)) else {
            let names: Vec<&str> = prompts::offered(&self.access.scope).iter().map(|def| def.id).collect();
            return Err(ErrorData::invalid_params(format!("no prompt is called \"{}\". This server offers: {}", request.name, names.join(", ")), None));
        };
        let mut given = std::collections::BTreeMap::new();
        for (name, value) in request.arguments.unwrap_or_default() {
            let text = match value {
                serde_json::Value::String(text) => text,
                serde_json::Value::Null => continue,
                other => other.to_string(),
            };
            given.insert(name, text);
        }
        let text = prompts::render(def, &given, &self.access, false).map_err(|error| ErrorData::invalid_params(format!("{error:#}"), None))?;
        Ok(GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)]).with_description(def.description).into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        if !self.agents_on() {
            return Ok(ListResourcesResult::default());
        }
        let list = resources::listed(&self.access.scope)
            .into_iter()
            .map(|r| Resource::new(r.uri, r.name).with_title(r.title).with_description(r.description).with_mime_type("text/markdown"))
            .collect();
        Ok(ListResourcesResult::with_all_items(list))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        if !self.agents_on() {
            return Ok(ListResourceTemplatesResult::default());
        }
        let list = resources::TEMPLATES
            .iter()
            .map(|t| ResourceTemplate::new(t.uri_template, t.name).with_title(t.title).with_description(t.description).with_mime_type("text/markdown"))
            .collect();
        Ok(ListResourceTemplatesResult::with_all_items(list))
    }

    async fn list_skills(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListSkillsResult, ErrorData> {
        if !self.agents_on() {
            return Ok(ListSkillsResult::default());
        }
        Ok(ListSkillsResult::with_all_items(vec![built_in_skill(&self.access)]))
    }

    async fn get_skill(
        &self,
        request: GetSkillRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetSkillResult, ErrorData> {
        if !self.agents_on() {
            return Err(ErrorData::invalid_request(agents::off_message(), None));
        }
        if request.uri != SKILL_URI {
            return Err(ErrorData::invalid_params(format!("no skill is served at \"{}\". This server offers: {SKILL_URI}", request.uri), None));
        }
        Ok(GetSkillResult::new(built_in_skill(&self.access)))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if !self.agents_on() {
            return Err(ErrorData::invalid_request(agents::off_message(), None));
        }
        if request.uri == SKILL_URI {
            let text = skill_markdown(&self.access);
            return Ok(ReadResourceResult::new(vec![ResourceContents::text(text, request.uri).with_mime_type("text/markdown")]).into());
        }
        let text = {
            let db = self.db.lock().map_err(|_| ErrorData::internal_error("the library is unavailable", None))?;
            resources::read(&db, &request.uri, &self.access.scope)
        }
        .map_err(|error| ErrorData::resource_not_found(format!("{error:#}"), None))?;
        Ok(ReadResourceResult::new(vec![ResourceContents::text(text, request.uri).with_mime_type("text/markdown")]).into())
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tool_list().into_iter().find(|tool| tool.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.as_ref();
        if !self.agents_on() {
            // Whatever was asked for, including a tool the client remembered from before.
            let result = if name == OFF_TOOL {
                let answer = json!({ "agent_access": "off", "message": agents::off_message() });
                CallToolResult::success(vec![ContentBlock::text(answer.to_string())])
            } else {
                CallToolResult::error(vec![ContentBlock::text(agents::off_message())])
            };
            return Ok(result.into());
        }
        let arguments = request.arguments.unwrap_or_default();
        let outcome = {
            let mut db = self.db.lock().map_err(|_| ErrorData::internal_error("the library is unavailable", None))?;
            tools::call(&mut db, name, &arguments, &self.access)
        };
        let result = match outcome {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            // A tool that could not do what was asked says why, so the agent can try again.
            Err(error) => CallToolResult::error(vec![ContentBlock::text(format!("{error:#}"))]),
        };
        Ok(result.into())
    }
}

/// Remembers `now` only after the client was told. Returns false when it was not told,
/// which is the client having gone: the watcher stops.
fn remember_switch(told: &AtomicBool, now: bool, reached: bool) -> bool {
    if told.load(Ordering::SeqCst) == now {
        return true;
    }
    if !reached {
        return false;
    }
    told.store(now, Ordering::SeqCst);
    true
}

/// Serves until the client closes stdin.
pub async fn serve(access: Access) -> Result<()> {
    let db = Db::open_default()?;
    let server = ZoneServer::new(db, access);
    let running = server.serve(stdio()).await.map_err(|e| anyhow!("the MCP client did not complete the handshake: {e}"))?;
    running.waiting().await.map_err(|e| anyhow!("the MCP server stopped unexpectedly: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missed_notification_is_tried_again() {
        let told = AtomicBool::new(true);
        assert!(!remember_switch(&told, false, false));
        assert!(told.load(Ordering::SeqCst), "the switch stays where the client last heard it");
        assert!(remember_switch(&told, false, true));
        assert!(!told.load(Ordering::SeqCst));
        assert!(remember_switch(&told, false, false), "nothing to say when the client already has this position");
    }

    #[test]
    fn the_built_in_skill_is_valid_and_honours_read_only() {
        let rw = Access::default();
        let skill = built_in_skill(&rw);
        skill.validate().expect("skill entry passes SEP-2640 validation");
        let md = skill_markdown(&rw);
        assert!(md.starts_with("---\nname: zone\n") && md.ends_with('\n'));
        assert!(md.contains("call `mark_processed`"));
        let SkillResources::Files(files) = &skill.resources else { panic!("expected file manifest") };
        assert_eq!(files.len(), 1);
        files[0].verify(md.as_bytes()).expect("digest and size match SKILL.md");

        let ro = Access { read_only: true, ..Access::default() };
        let ro_md = skill_markdown(&ro);
        assert!(ro_md.contains("read-only"));
    }
}
