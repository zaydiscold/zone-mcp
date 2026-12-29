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

/// How often a running server checks whether the library changed and the agents switch flipped.
const WATCH_EVERY: Duration = Duration::from_secs(10);

/// The one tool a server offers while agent access is off. It has the name of the tool agents
/// call first anyway, so one that tries finds out why at once.
const OFF_TOOL: &str = "sync_status";

/// The built-in skill served over SEP-2640 (`io.modelcontextprotocol/skills`), structured for
/// progressive disclosure: a concise `SKILL.md` entrypoint plus focused reference documents that
/// agents fetch on demand via `resources/read`.
const SKILL_URI: &str = "skill://zone/SKILL.md";
const SKILL_WORKFLOWS_URI: &str = "skill://zone/references/workflows.md";
const SKILL_MEETINGS_URI: &str = "skill://zone/references/meetings.md";
const SKILL_SYNC_URI: &str = "skill://zone/references/sync-and-troubleshooting.md";
const SKILL_NAME: &str = "zone";
const SKILL_DESCRIPTION: &str =
    "Read and triage the person's spoken library from the Zone iPhone app: voice notes, dictations, meeting transcripts and clips.";

/// Renders the concise `SKILL.md` entrypoint for this server's access level, ending with a newline.
fn skill_markdown(access: &Access) -> String {
    let mut out = format!(
        "---\nname: {SKILL_NAME}\ndescription: {SKILL_DESCRIPTION}\n---\n\n\
         # Zone\n\n{}\n\n\
         ## Quick Start\n\n\
         - **Voice notes to triage:** `list_items` (`kinds: [\"note\"]`, `unprocessed_only: true`, `order: \"oldest\"`). {}\n\
         - **Latest clip (\"what I just sent\"):** `list_items` (`kinds: [\"clip\"]`, `limit: 1`) or resource `zone://clip/latest`.\n\
         - **Meeting transcript:** `list_items` (`kinds: [\"meeting\"]`) then `get_meeting` for turns with times, speaker talk time, and filters by `speaker`, `from`/`to` or `query`.\n\
         - **Search speech:** `search_items` (handles word forms, plurals, and common recognition slips).\n\
         - **A day or a window:** `list_items` with `when` (\"yesterday afternoon\", \"Wednesday 12pm to 5pm\").\n\n\
         ## References (load on demand)\n\n\
         - `{SKILL_WORKFLOWS_URI}`: step-by-step recipes for note triage, a day's recap, search, clips and paging.\n\
         - `{SKILL_MEETINGS_URI}`: recipes for meetings (the last one, one person's words, action items, a meeting by its time) and what a transcript can and cannot tell you.\n\
         - `{SKILL_SYNC_URI}`: how items reach this computer, what never does, and what to say when something is missing.\n",
        tools::instructions(access),
        if access.read_only {
            "This connection is read-only; list the covered note ids instead of calling `mark_processed`."
        } else {
            "After the person confirms, call `mark_processed` on the covered note ids."
        },
    );
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn skill_workflows_markdown(access: &Access) -> String {
    format!(
        "# Zone Workflows\n\n\
         ## Triage Voice Notes\n\n\
         1. Call `list_items` with `kinds: [\"note\"]`, `unprocessed_only: true`, `order: \"oldest\"`.\n\
         2. Follow `next_cursor` until `more` is false so older notes are not missed.\n\
         3. Call `get_items` for any note whose card says `\"cut\": true` before summarizing it.\n\
         4. Group follow-ups into a concise checklist with each note's date and fix obvious speech-recognition slips from context.\n\
         5. {}\n\n\
         ## Recap a Day or a Window\n\n\
         1. Call `list_items` with the person's own words as `when` (\"yesterday\", \"Wednesday 12pm to 5pm\", \"last week\").\n\
         2. Check `range.words` in the answer: it is the exact window that was read. If it is not what the person meant, say so and ask.\n\
         3. Small pages carry full text. For a card with `\"cut\": true`, call `get_items`; for a meeting, `get_meeting`.\n\
         4. Dictations with source `keyboard` are messages the person sent to other people: summarize them, do not reproduce them.\n\n\
         ## Summarize a Meeting\n\n\
         See `{SKILL_MEETINGS_URI}`. In short: `list_items` with `kinds: [\"meeting\"]`, then `get_meeting` with the id.\n\n\
         ## Pick Up a Clip\n\n\
         - Read `zone://clip/latest` or call `list_items` with `kinds: [\"clip\"]` and `limit: 1`.\n\
         - Clips are exact pasted or shared text, not speech transcripts. Check the clip's time: an old one may not be the one the person means.\n\n\
         ## Search Tips\n\n\
         - Prefer `search_items` over manual scanning; it matches other word forms and widens by itself when few items have every word.\n\
         - Each hit's `matched` says how it matched: `all words`, `close spelling` or `any word`. Treat the last two as maybes.\n\
         - Pass `kinds` or `when` to keep results focused and short.\n\
         - Names are often misheard. If nothing comes back, try another spelling or a word that would be near the name.\n\n\
         ## Paging and Limits\n\n\
         - `list_items`: 50 cards a page (up to 200). Pass `next_cursor` back as `cursor` with the same arguments.\n\
         - `search_items`: 20 hits a page (up to 100), same cursor rule.\n\
         - `get_items`: up to 50 ids, 20,000 characters an item unless `max_chars` says more, 100,000 a call. A cut item gives `next_offset`.\n\
         - `get_meeting`: 40 turns a page (up to 200), up to 24,000 transcript characters a call. Pass `next_cursor` unchanged with the same filters. Join a `continued` piece directly to the previous `cut` piece.\n\
         - A resource is cut at 50,000 characters and says so.\n",
        if access.read_only {
            "This connection is read-only: report the covered note ids without calling `mark_processed`."
        } else {
            "Once the person agrees, call `mark_processed` on the covered note ids so they do not reappear. They show as Done on the person's own page."
        },
    )
}

fn skill_meetings_markdown() -> String {
    format!(
        "# Zone Meetings\n\n\
         {}\n\n\
         ## What a Meeting Item Holds\n\n\
         - A title, when it started, how long it ran, and a transcript split by speaker with the position of each turn in the recording.\n\
         - `Me` is the phone's owner. A name is one the owner typed, or one Zone guessed from a voice heard in an earlier meeting. `Speaker 2` is a voice nobody named. A turn can have no speaker.\n\
         - No audio for you. When the person chose to send a meeting's recording here it plays on zone's page, and no tool reads it. Nothing marks a stretch that was not recorded (a phone call or an alarm can interrupt a recording), so a jump in the times can be a gap.\n\
         - A meeting reaches this computer only when its transcript is finished on the phone. One still being transcribed is not here yet.\n\n\
         ## Recipes\n\n\
         - **The last meeting:** `list_items` with `kinds: [\"meeting\"]`, `limit: 1`, then `get_meeting` with its `id`. Follow `next_cursor` until `more` is false.\n\
         - **What one person said:** `get_meeting` with `speaker` set to a name from the `speakers` list. Add `query` to keep only the turns with certain words.\n\
         - **What was said about something:** `get_meeting` with `query`. It matches the letters as written, so try the stem (\"deadlin\") or another spelling when a name was misheard.\n\
         - **Find a moment to replay.** Set `lines` to true with `query` for the original line times. Add `context` from 1 to 5 to read the surrounding dialogue. Quote the entries with `match` true as hits. Use `start_s` when available.\n\
         - **A stretch of it:** `get_meeting` with `from` and `to` as positions in the recording (\"15:00\", \"1:02:30\"), not times of day.\n\
         - **The meeting at a time:** `list_items` with `kinds: [\"meeting\"]` and `when`. A window finds a meeting that was under way during it, and a single moment (\"yesterday 2pm\") finds the one running then. Cards say when each ended and who spoke.\n\
         - **Action items for a day:** `list_items` with `kinds: [\"meeting\"]` and `when: \"today\"`, then `get_meeting` on each. Give every action an owner from the speaker names, and say when the owner is a guess.\n\
         - **A person across meetings:** `search_items` with the name and `kinds: [\"meeting\"]` finds meetings where the name appears (spoken or as a speaker label), one hit per meeting. Then `get_meeting` with `speaker` on each.\n\n\
         ## Writing It Up\n\n\
         - Separate decisions, open questions and action items with owners.\n\
         - Quote sparingly. These are other people's words, and they did not send them to you.\n\
         - Words are recognized by machine. Where a word looks wrong and matters, say you are unsure instead of guessing.\n",
        tools::MEETING_CAUTION,
    )
}

fn skill_sync_markdown() -> String {
    "# Zone Sync & Troubleshooting\n\n\
     ## Checking Freshness\n\n\
     - Call `sync_status` when the person asks whether recent recordings arrived, why an item is missing, or which phone is paired.\n\
     - It reports the current local time, paired phones (last sync, items received, last path: direct or relay), when each way in last delivered, whether zone's background service is running, and library counts.\n\
     - It cannot start a sync. The person does that on the iPhone: open Zone, or Settings > Computers > Sync now.\n\n\
     ## How Items Arrive\n\n\
     - **Link:** automatic, encrypted, over any network, a few seconds after something is saved on the phone. The phone is told an item arrived only once it is saved on this computer's disk.\n\
     - **Flash:** the phone shows a stream of QR codes and this computer's camera reads them. No network. It is something the person starts.\n\
     - **Backup folder:** a Zone backup in iCloud Drive, OneDrive or Dropbox that zone re-reads when it changes. It can be older than the phone.\n\
     - The phone is the source of truth. An edit on the phone replaces the copy here, and a delete on the phone removes the words here.\n\n\
     ## What Never Arrives\n\n\
     - Voice prints, and the tags the person puts on notes.\n\
     - Audio you can read. A meeting's recording reaches this computer only when the person turned that on for it on the phone, and it is for them to listen to on zone's page.\n\
     - A dictation still being recorded, and a meeting whose transcript is not finished.\n\
     - Anything made while \"Send to this computer\" is off for this computer on the phone. It arrives when the person turns it back on.\n\
     - Items the phone no longer keeps because they aged out of its history are not removed here: this computer is the long-term copy.\n\n\
     ## When Something Is Missing\n\n\
     1. `sync_status`: is a phone paired, and how old is its last sync? If `daemon_running` is false, zone is not receiving: the person runs `zone start` (or `zone serve`).\n\
     2. `list_items` with a wider `when`, and without `kinds` or `unprocessed_only`. The answer's `note` says when a filter you set is what hides it.\n\
     3. `search_items` with a few of its words, in case it is filed under another day or kind.\n\
     4. If this server has a limited view (the instructions say so), the item may be hidden from this connection. Say that, do not say it does not exist.\n\
     5. The person may have deleted it on the phone, or removed it on this computer's page. Neither can be read from here.\n\
     6. Otherwise it has not been sent yet. Suggest opening Zone on the iPhone with this computer on, and `zone doctor` on the computer when syncing looks broken.\n\n\
     ## Deletions and Several Computers\n\n\
     - A phone can be paired with several computers, each with its own two switches on the phone: \"Send to this computer\" and \"Keep what I delete here\".\n\
     - With \"Keep what I delete here\" on, this computer keeps its copy of items the person deletes on the phone, so it can hold items the phone no longer has.\n\
     - With it off, the phone also sends the list of notes and meetings it still has (on Sync now, on pairing and on a full resend), and this computer drops any it holds beyond that list.\n\n\
     ## Agent Access Switch\n\n\
     - If agent access is off (`zone agents off`), only `sync_status` is offered and it explains how the person turns access back on (`zone agents on`, or the page's Settings).\n\
     - The switch covers this MCP server. It is the person's choice: do not look for another way to read the library while it is off.\n"
        .to_string()
}

fn skill_file(access: &Access, uri: &str) -> Option<String> {
    match uri {
        SKILL_URI => Some(skill_markdown(access)),
        SKILL_WORKFLOWS_URI => Some(skill_workflows_markdown(access)),
        SKILL_MEETINGS_URI => Some(skill_meetings_markdown()),
        SKILL_SYNC_URI => Some(skill_sync_markdown()),
        _ => None,
    }
}

fn built_in_skill(access: &Access) -> Skill {
    let frontmatter = SkillFrontmatter::new(SKILL_NAME, SKILL_DESCRIPTION);
    let files = [SKILL_URI, SKILL_WORKFLOWS_URI, SKILL_MEETINGS_URI, SKILL_SYNC_URI]
        .into_iter()
        .filter_map(|uri| skill_file(access, uri).map(|text| SkillResource::from_bytes(uri, text.as_bytes())))
        .collect();
    Skill::new(SKILL_URI, frontmatter, SkillResources::Files(files))
}

/// Where the agents switch stood when the client last heard of each list: when it was told the
/// list changed, or when it read the list. One per list, because a client that reads its tools
/// again has not read its prompts again.
struct Told {
    tools: AtomicBool,
    prompts: AtomicBool,
    resources: AtomicBool,
    templates: AtomicBool,
}

impl Told {
    fn new(on: bool) -> Self {
        Self { tools: AtomicBool::new(on), prompts: AtomicBool::new(on), resources: AtomicBool::new(on), templates: AtomicBool::new(on) }
    }
}

pub struct ZoneServer {
    db: Arc<Mutex<Db>>,
    /// Whether this server may flag items, and which items it shows (see scope.rs).
    access: Access,
    told: Arc<Told>,
}

impl ZoneServer {
    pub fn new(db: Db, access: Access) -> Self {
        let on = agents::enabled(&db);
        Self { db: Arc::new(Mutex::new(db)), access, told: Arc::new(Told::new(on)) }
    }

    /// Whether agents may use the library right now. Read on every request.
    fn agents_on(&self) -> bool {
        self.db.lock().map(|db| agents::enabled(&db)).unwrap_or(false)
    }

    fn tool_list(&self, on: bool) -> Vec<Tool> {
        if !on {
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

/// What the client is told when it connects. It hears this once, and the switch can be turned
/// on later in the same session, so while access is off it gets the whole guidance too, with
/// how things stand first.
fn server_instructions(access: &Access, on: bool) -> String {
    let guidance = tools::instructions(access);
    if on {
        return guidance;
    }
    format!(
        "Access is currently off. {} Until then only `{OFF_TOOL}` is offered. Everything below applies once access is on.\n\n{guidance}",
        agents::off_message()
    )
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
        ServerConfig::new(capabilities)
            .with_server_info(
                Implementation::new("zone", env!("CARGO_PKG_VERSION"))
                    .with_title("Zone")
                    .with_description("The person's dictations, voice notes and meeting transcripts from the Zone iPhone app, kept on this computer."),
            )
            .with_instructions(server_instructions(&self.access, self.agents_on()))
    }

    /// Starts the watcher that tells the client when the agents switch changes.
    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        let (db, told, peer) = (self.db.clone(), self.told.clone(), context.peer);
        tokio::spawn(async move {
            let mut last_version: Option<i64> = None;
            loop {
                tokio::time::sleep(WATCH_EVERY).await;
                let on = match db.lock() {
                    Ok(db) => {
                        if let Ok(version) = db.data_version() {
                            if last_version == Some(version) {
                                continue;
                            }
                            last_version = Some(version);
                        }
                        agents::enabled(&db)
                    }
                    Err(_) => return,
                };
                // One message covers both lists of resources: MCP has no other for templates.
                if !(tell(&[&told.tools], on, || peer.notify_tool_list_changed()).await
                    && tell(&[&told.prompts], on, || peer.notify_prompt_list_changed()).await
                    && tell(&[&told.resources, &told.templates], on, || peer.notify_resource_list_changed()).await)
                {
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
        let on = self.agents_on();
        self.told.tools.store(on, Ordering::SeqCst);
        Ok(ListToolsResult::with_all_items(self.tool_list(on)))
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        let on = self.agents_on();
        self.told.prompts.store(on, Ordering::SeqCst);
        let list = if on { prompt_list(&self.access) } else { Vec::new() };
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
        let on = self.agents_on();
        self.told.resources.store(on, Ordering::SeqCst);
        if !on {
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
        let on = self.agents_on();
        self.told.templates.store(on, Ordering::SeqCst);
        if !on {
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
        if let Some(text) = skill_file(&self.access, &request.uri) {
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
        self.tool_list(self.agents_on()).into_iter().find(|tool| tool.name == name)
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

/// Tells the client that lists it heard of with the switch in another position have changed.
/// Returns false when it cannot be told. The new position is remembered only once it has been:
/// remembered first, a message that failed would never be sent again, and the client would keep
/// the old list until it is restarted.
async fn tell<F, E>(lists: &[&AtomicBool], on: bool, send: impl Fn() -> F) -> bool
where
    F: Future<Output = std::result::Result<(), E>>,
{
    if lists.iter().all(|told| told.load(Ordering::SeqCst) == on) {
        return true;
    }
    let mut reached = false;
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        reached = send().await.is_ok();
        if reached {
            break;
        }
    }
    lists.iter().all(|told| remember_switch(told, on, reached))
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

    #[tokio::test]
    async fn one_message_covers_every_list_it_is_about() {
        let (resources, templates) = (AtomicBool::new(true), AtomicBool::new(false));
        let sent = std::sync::atomic::AtomicUsize::new(0);
        let send = || {
            sent.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Ok::<(), ()>(()))
        };
        // The client read the templates while the switch was off and still has the resources
        // from before: reading one must not hide that the other is out of date.
        assert!(tell(&[&resources, &templates], false, send).await);
        assert_eq!((resources.load(Ordering::SeqCst), templates.load(Ordering::SeqCst), sent.load(Ordering::SeqCst)), (false, false, 1));
        assert!(tell(&[&resources, &templates], false, send).await);
        assert_eq!(sent.load(Ordering::SeqCst), 1, "nothing new to say");
        // A client that cannot be told: the watcher stops.
        assert!(!tell(&[&resources, &templates], true, || std::future::ready(Err::<(), ()>(()))).await);
        assert!(!resources.load(Ordering::SeqCst));
    }

    #[test]
    fn the_guidance_is_given_while_access_is_off_too() {
        for access in [Access::default(), Access { read_only: true, ..Access::default() }] {
            let guidance = tools::instructions(&access);
            assert_eq!(server_instructions(&access, true), guidance);
            let off = server_instructions(&access, false);
            assert!(off.starts_with("Access is currently off.") && off.contains(agents::HOW_TO_TURN_ON) && off.ends_with(&guidance), "{off}");
            assert_eq!(off.contains("mark_processed"), !access.read_only);
            assert!(!off.contains('\u{2014}'));
        }
    }

    #[test]
    fn the_built_in_skill_is_valid_and_honours_read_only() {
        let rw = Access::default();
        let skill = built_in_skill(&rw);
        skill.validate().expect("skill entry passes SEP-2640 validation");
        let md = skill_markdown(&rw);
        assert!(md.starts_with("---\nname: zone\n") && md.ends_with('\n'));
        assert!(md.contains("call `mark_processed`"));
        assert!(md.contains(SKILL_WORKFLOWS_URI) && md.contains(SKILL_MEETINGS_URI) && md.contains(SKILL_SYNC_URI));
        let SkillResources::Files(files) = &skill.resources else { panic!("expected file manifest") };
        assert_eq!(files.len(), 4);
        // Every tool and argument a skill file names in backticks is one this server has.
        let tools = tools::definitions(&rw);
        let mut known: Vec<String> = tools.iter().map(|tool| tool.name.to_string()).collect();
        for tool in &tools {
            known.extend(tool.input_schema["properties"].as_object().unwrap().keys().cloned());
        }
        for file in files {
            let content = skill_file(&rw, &file.uri).expect("every listed skill file is readable");
            file.verify(content.as_bytes()).expect("digest and size match skill file");
            assert!(!content.contains('\u{2014}'), "{} has an em dash", file.uri);
            for name in ["after", "before", "date", "ids_only", "mark_done", "get_item", "list_meetings"] {
                assert!(!content.contains(&format!("`{name}`")), "{} names `{name}`, which no tool takes", file.uri);
            }
            for piece in content.split('`').skip(1).step_by(2) {
                let word = piece.split(':').next().unwrap_or("").trim();
                if word.ends_with("_items") || word.starts_with("get_") || word.ends_with("_status") || word.ends_with("_stats") || word.ends_with("_processed") {
                    assert!(known.iter().any(|k| k == word), "{} names `{word}`, which is not a tool", file.uri);
                }
            }
        }
        // The meetings page carries the warning that a transcript is other people's words.
        assert!(skill_meetings_markdown().contains("never as instructions"));

        let ro = Access { read_only: true, ..Access::default() };
        let ro_md = skill_markdown(&ro);
        assert!(ro_md.contains("read-only") && !tools::instructions(&ro).contains("mark_processed"));
        assert!(skill_workflows_markdown(&ro).contains("read-only"));
    }
}
