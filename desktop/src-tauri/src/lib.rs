//! The Xsocial desktop app. Native code does the work (the database, Apify, the schedule); the
//! window only renders, through the commands in `commands.rs`.
//!
//! The app lives in the menu bar (the system tray on Windows) and starts at login, so the 8am
//! and 1pm runs happen with the window closed. Closing the window hides it; "Quit" in the
//! tray's menu ends the app. While it runs, Claude can drive it through MCP (`mcp.rs`).

mod account;
mod agent;
mod analytics;
mod apify;
mod assistant;
mod backup;
mod bridge;
mod brief;
mod browser;
mod budget;
mod changes;
mod channel;
mod chrome;
mod claude;
mod cloud;
mod commands;
mod companies;
mod copies;
mod coverage;
mod db;
mod differ;
mod engagement;
mod extension;
mod github;
mod images;
mod inflight;
mod ipc;
mod knowledge;
mod live;
mod logs;
mod mcp;
// What a post shows besides its text, read from its Apify item: shared with the API.
use xsocial_core::media;
mod models;
mod monitor;
mod office;
mod page;
mod pictures;
mod priority;
mod profile;
mod prompt;
mod protocol;
mod ranking;
mod remote;
mod report;
mod research;
mod schedule;
mod scheduler;
mod search;
mod skills;
mod sources;
mod state;
mod transcript;
mod unfinished;
mod unfurl;
mod updates;
mod uploads;
mod vault;
mod writer;

use std::sync::Arc;

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, Theme, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_window_state::StateFlags;
use xsocial_core::changes::Topic;

use crate::account::Account;
use crate::backup::Backup;
use crate::cloud::Cloud;
use crate::db::Database;
use crate::differ::progress::Progress;
use crate::differ::run::Differ;
use crate::extension::Extension;
use crate::knowledge::Knowledge;
use crate::live::{Heard, Live};
use crate::monitor::Monitor;
use crate::skills::mirror::Mirror;
use crate::state::{AppState, Building, LoginItem, Moving, Notify, Wake};
use crate::unfinished::Unfinished;
use crate::updates::Updates;
use crate::writer::Writer;

/// The argument that starts the MCP bridge for Claude Desktop instead of the app (main.rs).
pub const MCP_FLAG: &str = bridge::FLAG;

/// Serves MCP over stdio, forwarding to the running app (bridge.rs).
pub fn run_mcp_bridge() -> Result<(), Box<dyn std::error::Error>> {
    bridge::run()
}

/// Whether Chrome started this process for the Xsocial extension (chrome.rs).
pub fn is_chrome_host() -> bool {
    chrome::is_launched_by_chrome()
}

/// Relays the Chrome extension's native messages to the running app (chrome.rs).
pub fn run_chrome_host() -> Result<(), Box<dyn std::error::Error>> {
    chrome::run()
}

/// Passed by the login item, so an app started at login stays in the tray instead of opening
/// its window on the user.
pub(crate) const HIDDEN: &str = "--hidden";

/// The event that tells the window to fetch again: a lead, a run or the feed changed.
const CHANGED: &str = "monitor-changed";

/// The events of live editing (src/live.rs): who has what open in the org, the whole of it; a
/// message of the room the window has open (core's `live::Told`, as its JSON); and that the
/// socket came back, for the window to open again what it has open.
const PRESENCE: &str = "monitor-presence";
const LIVE: &str = "monitor-live";
const LIVE_RESET: &str = "monitor-live-reset";

/// How far the diff this desktop builds is (differ/progress.rs), as it changes; null once the
/// build ends.
const DIFF_PROGRESS: &str = "diff-progress";

/// The tray icon's id, to find it again when the theme changes.
const TRAY: &str = "main";

/// How long quitting waits, at most, for the run under way to end on the API: a call takes well
/// under a second; offline, the app quits anyway, and the next launch ends the run.
const ABANDON_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// Runs `work` to its end on the app's async runtime from a thread outside it (the main thread, as
/// the app exits), giving up after `within`: its answer, or `None` when it took longer.
///
/// The timeout is made inside the block the runtime runs, never before: a tokio timer made
/// outside a runtime panics ("there is no reactor running"), and on the main thread, as the app
/// exited (`panic = "abort"` in Cargo.toml), every Quit ended in "Xsocial quit unexpectedly".
fn finish_within<F: std::future::Future>(
    within: std::time::Duration,
    work: F,
) -> Option<F::Output> {
    tauri::async_runtime::block_on(async move { tokio::time::timeout(within, work).await.ok() })
}

/// The X mark on a transparent square (brand/README.md), compiled into the app: black for light
/// menu bars and taskbars, white for dark ones.
const MARK_BLACK: &[u8] = include_bytes!("../icons/tray/black.png");
const MARK_WHITE: &[u8] = include_bytes!("../icons/tray/white.png");

/// What the window-state plugin remembers of the window: its place and size, maximised or full
/// screen, but not whether it shows, which stays the app's call. Also saved before an update on
/// Windows, which exits without the plugin's own save (src/updates.rs).
pub(crate) const WINDOW_STATE: StateFlags = StateFlags::SIZE
    .union(StateFlags::POSITION)
    .union(StateFlags::MAXIMIZED)
    .union(StateFlags::FULLSCREEN);

/// The app's entry point, shared by the desktop binary (main.rs) and the mobile targets.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The dev build's other accounts (src/copies.rs) run beside the first copy: each skips the
    // lock that keeps one copy running, and the window state the first keeps.
    let other = copies::slot().is_some();
    let builder = tauri::Builder::default();
    // First, so a second launch (a click on the app while it runs in the tray) is caught
    // before anything else starts, and shows the window of the one already running: two
    // copies would each run the schedule and pay Apify twice.
    let builder = if other {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show(app)
        }))
    };
    // The window opens where the user left it, at the size they left it: remembered as it
    // moves and resizes, saved when the app quits, in the channel's own config folder (so
    // the dev window and the installed one each keep theirs), and put back when the window
    // is created. Only its place and size: whether it shows is still up to the app (hidden
    // at login, shown otherwise). A place on a display no longer connected is not restored.
    // Another account's window opens where the system puts it.
    let builder = if other {
        builder
    } else {
        builder.plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(WINDOW_STATE)
                .build(),
        )
    };
    let app = builder
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN]),
        ))
        .plugin(tauri_plugin_opener::init())
        // Settings' folder and file pickers, opened from Rust (src/commands.rs); the window is
        // given no permission to open them itself.
        .plugin(tauri_plugin_dialog::init())
        // Updating to each GitHub release (src/updates.rs), driven from Rust; the window is given
        // no permission to use it itself. Registered in the dev build too, where it is never used.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // The org's assets, as the window shows them: `xsocial://localhost/<id>`, fetched from
        // the API with the session, which stays here (src/protocol.rs).
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::serve)
        .setup(setup)
        .on_window_event(|window, event| match event {
            // Closing hides the window; the app keeps running for the schedule.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            // The system switched between light and dark: recolour the tray's mark to match.
            WindowEvent::ThemeChanged(theme) => {
                if let (Some(tray), Ok(icon)) = (window.app_handle().tray_by_id(TRAY), mark(*theme))
                {
                    let _ = tray.set_icon(Some(icon));
                }
            }
            _ => {}
        })
        // Every command the window may call (src/commands.rs, src/commands/), each a thin
        // wrapper over an `AppState` action; one left out here answers the window "not found".
        .invoke_handler(tauri::generate_handler![
            commands::leads,
            commands::list_leads,
            commands::count_leads,
            commands::lead_profile,
            commands::lead_activities,
            commands::add_leads,
            commands::find_lead,
            commands::add_seen_leads,
            commands::remove_lead,
            commands::remove_leads,
            commands::archive_leads,
            commands::unarchive_leads,
            commands::archived_leads,
            commands::assign_leads,
            commands::channels,
            commands::set_channel_owner,
            commands::publora_keys,
            commands::add_publora_key,
            commands::update_publora_key,
            commands::delete_publora_key,
            commands::sync_publora_key,
            commands::publora_accounts,
            commands::set_publora_account_owner,
            commands::advocates::advocates,
            commands::advocates::add_advocates,
            commands::advocates::update_advocate,
            commands::advocates::remove_advocate,
            commands::boosts::publication_boost,
            commands::boosts::set_publication_boost,
            commands::boosts::cancel_boost_part,
            commands::boosts::retry_boost_part,
            commands::content::ideas,
            commands::content::idea,
            commands::content::add_idea,
            commands::content::update_idea,
            commands::content::move_idea,
            commands::content::remove_idea,
            commands::content::idea_comments,
            commands::content::comment_on_idea,
            commands::content::edit_idea_comment,
            commands::content::remove_idea_comment,
            commands::content::idea_groups,
            commands::content::add_idea_group,
            commands::content::rename_idea_group,
            commands::content::order_idea_groups,
            commands::content::remove_idea_group,
            commands::content::content_tags,
            commands::content::add_content_tag,
            commands::content::rename_content_tag,
            commands::content::remove_content_tag,
            commands::issues::issues,
            commands::issues::issue,
            commands::issues::add_issue,
            commands::issues::update_issue,
            commands::issues::remove_issue,
            commands::issues::issue_comments,
            commands::issues::comment_on_issue,
            commands::issues::edit_issue_comment,
            commands::issues::remove_issue_comment,
            commands::projects::projects,
            commands::projects::project,
            commands::projects::add_project,
            commands::projects::update_project,
            commands::projects::remove_project,
            commands::companies::companies,
            commands::companies::company,
            commands::companies::find_company,
            commands::companies::follow_company,
            commands::companies::look_up_company,
            commands::companies::company_item,
            commands::companies::assign_company,
            commands::companies::remove_company,
            commands::companies::company_leads,
            commands::companies::link_leads,
            commands::companies::unlink_leads,
            commands::companies::lead_companies,
            commands::tagging::subject_tags,
            commands::tagging::add_subject_tag,
            commands::tagging::update_subject_tag,
            commands::tagging::remove_subject_tag,
            commands::tagging::tag_lead,
            commands::tagging::tag_company,
            commands::issues::issue_labels,
            commands::issues::add_issue_label,
            commands::issues::rename_issue_label,
            commands::issues::remove_issue_label,
            commands::pulls::search_pulls,
            commands::pulls::issue_pulls,
            commands::pulls::link_pull,
            commands::pulls::unlink_pull,
            commands::pulls::start_diff,
            commands::pulls::pull_diffs,
            commands::pulls::diff,
            commands::pulls::diff_files,
            commands::pulls::diff_views,
            commands::pulls::mark_diff_views,
            commands::pulls::repository_content,
            commands::pulls::pull_files,
            commands::pulls::diff_progress,
            commands::annotations::annotations,
            commands::annotations::annotate,
            commands::annotations::edit_annotation,
            commands::annotations::resolve_annotation,
            commands::annotations::remove_annotation,
            commands::annotations::reply_to_annotation,
            commands::annotations::edit_annotation_reply,
            commands::annotations::remove_annotation_reply,
            commands::assets::assets,
            commands::assets::asset,
            commands::assets::asset_link,
            commands::assets::pick_assets,
            commands::assets::add_asset_bytes,
            commands::assets::choose_files,
            commands::assets::add_chosen_file,
            commands::assets::upload_asset_bytes,
            commands::assets::cancel_upload,
            commands::assets::add_asset_url,
            commands::assets::update_asset,
            commands::assets::remove_asset,
            commands::assets::download_asset,
            commands::publications::publications,
            commands::publications::publication,
            commands::publications::draft_publication,
            commands::publications::update_publication,
            commands::publications::delete_publication,
            commands::publications::add_publication_medium,
            commands::publications::remove_publication_medium,
            commands::publications::check_publication,
            commands::publications::schedule_publication,
            commands::publications::publish_now,
            commands::publications::unschedule_publication,
            commands::live::say,
            commands::live::presences,
            commands::metrics::publication_metrics,
            commands::metrics::channel_stats,
            commands::metrics::content_insights,
            commands::refs::refs,
            commands::refs::add_refs,
            commands::refs::add_file_ref,
            commands::refs::update_ref,
            commands::refs::read_ref,
            commands::refs::set_ref_note,
            commands::refs::tag_ref,
            commands::refs::remove_ref,
            commands::strategy::strategy,
            commands::strategy::save_strategy,
            commands::strategy::strategy_versions,
            commands::strategy::own_strategy,
            commands::strategy::save_own_strategy,
            commands::strategy::own_strategy_versions,
            commands::strategy::delete_strategy_version,
            commands::strategy::delete_own_strategy_version,
            commands::strategy::strategy_draft,
            commands::strategy::save_strategy_draft,
            commands::strategy::discard_strategy_draft,
            commands::strategy::own_strategy_draft,
            commands::strategy::save_own_strategy_draft,
            commands::strategy::discard_own_strategy_draft,
            commands::strategy::member_strategy,
            commands::strategy::brief,
            commands::strategy::check_text,
            commands::skills::skills,
            commands::skills::skill,
            commands::skills::read_skill_file,
            commands::skills::pick_skill,
            commands::skills::add_skill_bytes,
            commands::skills::import_skill,
            commands::skills::write_skill,
            commands::skills::edit_skill,
            commands::skills::enable_skill,
            commands::skills::remove_skill,
            commands::github::repositories,
            commands::github::add_repository,
            commands::github::update_repository,
            commands::github::remove_repository,
            commands::github::repository_layers,
            commands::github::set_repository_layers,
            commands::github::set_github_token,
            commands::feed,
            commands::count_feed,
            commands::status,
            commands::runs,
            commands::run_details,
            commands::run_checks,
            commands::run_now,
            commands::end_run,
            commands::check_for_update,
            commands::install_update,
            commands::set_apify_token,
            commands::set_launch_at_login,
            commands::usage,
            commands::coverage,
            commands::analytics,
            commands::costs,
            commands::set_collect_comments,
            commands::set_mock_publora,
            commands::set_default_owner,
            commands::set_auto_react,
            commands::set_auto_repost,
            commands::set_model,
            commands::set_effort,
            commands::set_scheduling,
            commands::set_advanced,
            commands::set_auto_run,
            commands::proposal_transcript,
            commands::set_run_budget,
            commands::set_posts_per_lead,
            commands::set_daily_limit,
            commands::knowledge,
            commands::set_instructions,
            commands::importance_levels,
            commands::set_importance_levels,
            commands::tags,
            commands::add_tag,
            commands::update_tag,
            commands::remove_tag,
            commands::set_priority_tags,
            commands::choose_knowledge_folder,
            commands::export_logs,
            commands::remove_knowledge_folder,
            commands::choose_knowledge_files,
            commands::remove_knowledge_file,
            commands::add_link,
            commands::refresh_link,
            commands::remove_link,
            commands::set_publora_key,
            commands::publora_connections,
            commands::set_publora_platform,
            commands::mcp_connection,
            commands::claude_desktop,
            commands::add_to_claude_desktop,
            commands::remove_from_claude_desktop,
            commands::extension_versions,
            commands::download_extension,
            commands::open_linkedin,
            commands::open_link,
            commands::account,
            commands::backup,
            commands::back_up,
            commands::sign_in,
            commands::look_up_invitation,
            commands::accept_invitation,
            commands::sign_out,
            commands::switch_org,
            commands::create_org,
            commands::join_org,
            commands::org_members,
            commands::set_member_role,
            commands::remove_member,
            commands::invite,
            commands::org_invitations,
            commands::revoke_invitation,
            commands::sessions,
            commands::end_session,
            commands::change_password,
            commands::me::update_account,
            commands::me::pick_picture,
            commands::proposals,
            commands::record_engagement,
            commands::list_engagements,
            commands::delete_engagement,
            commands::count_to_review,
            commands::review,
            commands::snoozed,
            commands::snooze_activity,
            commands::wake_activity,
            commands::settle_activity,
            commands::archived,
            commands::archive_activity,
            commands::unarchive_activity,
            commands::delete_activity,
            commands::schedule_engagement,
            commands::schedules,
            commands::retry_schedule,
            commands::cancel_schedule,
            commands::retry_proposal,
            commands::cancel_proposals,
            commands::lead_notes,
            commands::add_note,
            commands::remove_note,
            commands::claude_code,
            commands::open_guide,
            commands::activity_proposal,
            commands::proposal,
            commands::update_note,
            commands::chats,
            commands::start_chat,
            commands::chat,
            commands::chat_changes,
            commands::send_message,
            commands::message_image,
            commands::open_message_file,
            commands::delete_chat,
            commands::search_references,
            commands::browser::show_browser,
            commands::browser::hide_browser,
            commands::browser::go_back_in_browser,
            commands::browser::go_forward_in_browser,
            commands::browser::reload_browser_page,
            commands::browser::navigate_browser,
            commands::browser::open_browser_page_in_system_browser,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // Runs until the app exits, answering what the system tells it of the app as a whole.
    app.run(|app, event| match event {
        // The app is exiting, everything shut down in order, on the main thread: a run under way
        // is ended on the API first, waiting 3 seconds at most (a run not reached ends at the
        // next launch: monitor.rs, `recover`); then, if it exits to finish an update, the new
        // version starts (src/updates.rs). Any other exit just ends.
        RunEvent::Exit => {
            if let Some(monitor) = app.try_state::<Arc<Monitor>>() {
                let monitor = monitor.inner().clone();
                let _ = finish_within(ABANDON_WITHIN, async move { monitor.abandon().await });
            }
            if let Some(updates) = app.try_state::<Arc<Updates>>() {
                updates.restart_if_installed(app);
            }
        }
        // macOS: a click on the Dock icon while the window is hidden brings it back.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show(app),
        _ => {}
    });
}

// Opens the database, starts the scheduler, and sets up the tray and the login item.
fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    // Tauri names the data folder, the single-instance lock and the login item after the
    // identifier in its config; ipc.rs, chrome.rs and claude.rs after the build's channel
    // (channel.rs). Were they two copies' (a debug build started without tauri.dev.conf.json),
    // the app would share the installed one's data while answering on the dev channel, so it
    // stops here instead.
    let identifier = &app.config().identifier;
    if identifier != channel::CURRENT.identifier() {
        return Err(format!(
            "this {} build runs with the config of {identifier}; start it with `pnpm dev`",
            channel::CURRENT.name()
        )
        .into());
    }

    // ~/Library/Application Support/net.neuodev.xsocial on macOS,
    // %APPDATA%\net.neuodev.xsocial on Windows; net.neuodev.xsocial.dev for the dev build, and
    // its accounts/<n> for the dev build's other accounts (src/copies.rs), whose session,
    // database and log are their own: the slot is held, as its copy runs, by its lock.
    let slot = copies::slot();
    let other = slot.is_some();
    let channel_dir = app.path().app_data_dir()?;
    let dir = copies::folder(&channel_dir, slot);
    std::fs::create_dir_all(&dir)?;
    if other {
        copies::hold(&dir)?;
    }
    // The log of what went wrong (src/logs.rs), <app data>/logs.jsonl, first, so whatever fails
    // from here on is in it. One that can't be opened leaves the app unlogged, not unstarted.
    if let Err(error) = logs::open(&dir) {
        eprintln!("the log can't be opened: {error}");
    }
    // Each start in it, which version on which OS: {"event":"started","message":"Xsocial 2.2.0",
    // "context":{"os":"macos","arch":"aarch64"}}.
    let started = format!("{} {}", channel::CURRENT.name(), app.package_info().version);
    let context = serde_json::json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    });
    logs::record(logs::Level::Info, "started", &started, context);
    let db = Arc::new(Database::open(dir.join("xsocial.db"))?);

    // Tells the window what changed, by topic, so only the screens showing it fetch again:
    // `monitor-changed` with ["leads", "tags"]. Shared by the monitor, the API's changes and
    // every change made through the window or MCP.
    let handle = app.handle().clone();
    let notify: Notify = Arc::new(move |topics: &[Topic]| {
        let named: Vec<&str> = topics.iter().map(|topic| topic.as_str()).collect();
        let _ = handle.emit(CHANGED, named);
    });
    // Live editing's pipe (src/live.rs), each thing heard its event for the window: the members
    // with what they have open, a room's message as the object sent it, or the socket back.
    let handle = app.handle().clone();
    let live = Arc::new(Live::new(Arc::new(move |heard: Heard<'_>| {
        let _ = match heard {
            Heard::Presence(members) => handle.emit(PRESENCE, members),
            Heard::Room(told) => handle.emit(LIVE, told),
            Heard::Reset => handle.emit(LIVE_RESET, ()),
        };
    })));
    // What the user keeps about themselves for the AI engine (src/knowledge.rs), in
    // <app data>/knowledge, which the AI engine runs in.
    let knowledge = Arc::new(Knowledge::open(
        db.clone(),
        dir.join(crate::knowledge::FOLDER),
    )?);
    // The org's skills (src/skills/mirror.rs), unpacked in <app data>/skills for the AI engine
    // to read, beside the knowledge; their scripts write in <app data>/scratch, a folder a chat.
    let skills = Arc::new(Mirror::open(
        dir.join(crate::skills::mirror::FOLDER),
        dir.join(crate::skills::sandbox::FOLDER),
    )?);

    // The account with our API (src/account.rs): this channel's API, and the session this
    // channel keeps (src/vault.rs: a file only the user reads, in its data folder). The background work
    // below waits while no one is signed in (`presence`).
    let account = Arc::new(Account::new(Cloud::new(), vault::of_this_copy(&dir)));
    let presence = account.presence();

    // This device's move to the cloud (src/backup.rs), before any background work starts: until
    // its data is in the cloud, the device is held still (`presence`) and the window shows only
    // the backup. The first start after the update that brings it opens signed out, once.
    let changed = notify.clone();
    let (backup, first) = Backup::open(&dir, db.clone(), presence.clone(), move || {
        changed(&[Topic::Everything])
    })?;
    if first {
        account.sign_out_here().map_err(|error| error.0)?;
    }

    // The proposal writer (src/writer.rs) is woken whenever the monitor stores something, as a
    // scrape may have opened proposals for new posts and comments.
    let changed = notify.clone();
    let writer = Writer::start(
        account.clone(),
        knowledge.clone(),
        skills.clone(),
        presence.clone(),
        move || changed(&[Topic::Proposals]),
    );
    // A run stores activities, and says it ran.
    let changed = notify.clone();
    let woken = writer.clone();
    // The run under way here is noted beside the log, <app data>/run (unfinished.rs).
    let monitor = Arc::new(Monitor::new(
        account.clone(),
        Unfinished::in_folder(&dir),
        move || {
            changed(&[Topic::Runs, Topic::Activities]);
            woken.wake();
        },
    ));
    // For `RunEvent::Exit` (in `run`), which ends the run under way as the app quits.
    app.manage(monitor.clone());
    // Schedules are sent by the org's Durable Object on the API (api/src/publisher.rs), not here.
    let writing = writer.clone();

    // The differ (differ/run.rs) builds the diffs this member started, its patches written into
    // <app data>/diffs/ while it does; woken when the API says the diffs changed. How far the
    // build is goes to the window as it changes (`diff-progress`, null once it ends), and is kept
    // for the state to answer a window opened meanwhile (`diff_progress`).
    let changed = notify.clone();
    let building = Building::default();
    let progressing = building.clone();
    let handle = app.handle().clone();
    let differ = Differ::start(
        account.clone(),
        dir.join("diffs"),
        presence.clone(),
        move || changed(&[Topic::Diffs]),
        move |progress: Option<Progress>| {
            let _ = handle.emit(DIFF_PROGRESS, &progress);
            *progressing
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = progress;
        },
    );
    let stopping = writer.clone();
    let wake = Wake {
        writer: Arc::new(move || writer.wake()),
        stop_writing: Arc::new(move |cancelled| stopping.stop(cancelled)),
        differ: Arc::new(move || differ.wake()),
    };

    // The login item follows the setting, which is on until the user turns it off. A failure
    // here (a locked-down machine) must not stop the app. Another account's copy has none: the
    // login item is the first copy's, which its own setting would turn off.
    let handle = app.handle().clone();
    let login_item: LoginItem = if other {
        Arc::new(|_| Err("Another account's copy doesn't start at login.".to_string()))
    } else {
        Arc::new(move |enabled| commands::apply_launch_at_login(&handle, enabled))
    };
    if !other {
        let _ = login_item(db.settings().launch_at_login()?);
    }

    // The Chrome extension ships inside the app (`bundle.resources` in tauri.conf.json); the
    // dev build works with the repo's extension/dist-dev instead, rebuilt as it changes
    // (channel.rs, `extension_source`).
    let bundled = match channel::CURRENT.extension_source() {
        Some(source) => std::path::PathBuf::from(source),
        None => app.path().resource_dir()?.join("extension"),
    };
    let extension = Extension::new(bundled, app.path().download_dir()?);

    // The app's version, "1.1.0": desktop/package.json's, which tauri.conf.json points to and
    // every GitHub release is tagged with (scripts/release.sh), so Settings and MCP show the
    // release's. Cargo.toml's is the same, kept in step by a test below, so cargo's own output
    // ("Compiling xsocial v1.12.0") names it too.
    let version = app.package_info().version.to_string();
    // Checks for a newer release at launch and every hour, downloads it, and installs it at the
    // first quiet moment; off in the dev build.
    let updates = Updates::start(app.handle().clone(), notify.clone());

    scheduler::start(account.clone(), monitor.clone(), presence);
    let listening = account.clone();
    let state = Arc::new(
        AppState::new(
            db,
            monitor,
            knowledge,
            skills,
            notify,
            wake,
            login_item,
            extension,
            version,
            updates.clone(),
            account,
        )
        .moving(Moving {
            backup: Arc::new(backup),
            writer: writing,
        })
        .live(live.clone())
        .building(building),
    );
    // The updater asks the state whether the app is quiet before installing on its own. A weak
    // reference, since the state holds the updater: the two would otherwise keep each other.
    let quiet = Arc::downgrade(&state);
    updates.wait_for(Box::new(move || {
        quiet.upgrade().is_some_and(|state| state.is_quiet())
    }));
    // For `RunEvent::Exit` (in `run`), which restarts into an update just installed.
    app.manage(updates.clone());
    // Claude's and the extension's way in is the first copy's: one socket for the channel.
    if !other {
        mcp::start(state.clone());
    }
    // Told by the API whenever anything of the org changes, on any of its desktops or the API's
    // own publisher (src/changes.rs); the same socket carries live editing (src/live.rs).
    let told = state.clone();
    changes::start(
        listening,
        move |topics| told.changed_on_the_api(topics),
        live,
    );
    // The API paces the user's schedules in their time zone: this device's, now.
    let zoned = state.clone();
    tauri::async_runtime::spawn(async move { zoned.tell_time_zone().await });
    // If Claude Desktop already has Xsocial but at another path (the app moved), point it here.
    // Never adds it, and a failure (no Claude, an odd config) leaves the app running.
    // Lets the Chrome extension start this executable; a failure only leaves the extension's
    // panel unable to reach the app, which it says. Both the first copy's alone.
    if !other {
        let _ = claude::refresh();
        let _ = chrome::register();
    }
    app.manage(state);
    // The Browser page's browser (src/browser/), its cookies and last address in this copy's
    // data folder, built the first time the page shows.
    let browser_profile = browser::profile::Profile::of_copy(&dir);
    app.manage(browser::handle::Browser::new(
        app.handle().clone(),
        browser_profile,
    ));
    tray(app, slot, channel_dir)?;
    // "Xsocial Dev" in the title bar, so the dev window is never taken for the installed one's;
    // "Xsocial Dev · account 2" for another account's, never taken for the first.
    if let Some(window) = app.get_webview_window("main") {
        window.set_title(&copies::name(channel::CURRENT.name(), slot))?;
    }

    if !std::env::args().any(|arg| arg == HIDDEN) {
        show(app.handle());
    }
    Ok(())
}

// The menu-bar / tray icon and its menu: open the window, quit. Named after the channel ("Open
// Xsocial Dev", "Quit Xsocial Dev"), as the two channels' marks look alike in the menu bar, and
// in the dev build, each other account's copy after its slot (src/copies.rs). Every dev copy
// also opens one more account's ("Open another account", in the next free slot under the
// channel's data folder, `channel_dir`), to try the org's live editing on one computer. A run
// is started from the Runs screen's "Run now", not from here.
//
//   Open Xsocial Dev               Open Xsocial Dev · account 2
//   Open another account           Open another account
//   ─────                          ─────
//   Quit Xsocial Dev               Quit Xsocial Dev · account 2
fn tray(app: &App, slot: Option<u32>, channel_dir: std::path::PathBuf) -> tauri::Result<()> {
    let name = copies::name(channel::CURRENT.name(), slot);
    let open = MenuItem::with_id(app, "open", format!("Open {name}"), true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", format!("Quit {name}"), true, None::<&str>)?;
    let another = MenuItem::with_id(app, "another", "Open another account", true, None::<&str>)?;
    let menu = if channel::CURRENT == channel::Channel::Dev {
        Menu::with_items(app, &[&open, &another, &separator, &quit])?
    } else {
        Menu::with_items(app, &[&open, &separator, &quit])?
    };

    let theme = app
        .get_webview_window("main")
        .and_then(|window| window.theme().ok())
        .unwrap_or(Theme::Light);

    TrayIconBuilder::with_id(TRAY)
        .icon(mark(theme)?)
        // macOS recolours a template image itself, black on a light menu bar and white on a
        // dark one, so there the black mark is always right.
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip(&name)
        .menu(&menu)
        // Windows convention: a left click opens the window, a right click the menu. On
        // macOS, any click opens the menu.
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            // Its failure (every slot taken, the executable gone) is only logged: this copy
            // goes on.
            "another" => {
                if let Err(error) = copies::start(&channel_dir) {
                    let context = serde_json::json!({});
                    logs::record(logs::Level::Warn, "another-failed", &error, context);
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

// The tray's mark for a theme: white on dark, black on light. On macOS always the black one,
// which the menu bar recolours as a template image.
fn mark(theme: Theme) -> tauri::Result<Image<'static>> {
    let white = theme == Theme::Dark && !cfg!(target_os = "macos");
    let bytes = if white { MARK_WHITE } else { MARK_BLACK };
    Image::from_bytes(bytes)
}

// Brings the window forward: shown, restored if minimised, focused.
fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg(test)]
mod tests {
    // The app's version is desktop/package.json's (tauri.conf.json points to it); Cargo.toml
    // repeats it only so cargo names the same one. Bumping one without the other fails here:
    //
    //   package.json "1.12.0", Cargo.toml "1.12.0" → passes
    //   package.json "1.13.0", Cargo.toml "1.12.0" → fails, naming both
    #[test]
    fn cargo_version_matches_the_apps() {
        let path = format!("{}/../package.json", env!("CARGO_MANIFEST_DIR"));
        let package: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

        assert_eq!(
            package["version"],
            env!("CARGO_PKG_VERSION"),
            "bump `version` in Cargo.toml along with desktop/package.json"
        );
    }

    // As the app exits: from the main thread, outside the async runtime, as a plain test runs.
    // What finishes in time gives its answer; what doesn't is given up on, the exit going on.
    #[test]
    fn finishes_work_from_outside_the_runtime_or_gives_up() {
        use std::time::Duration;

        let soon = async { 5 };
        assert_eq!(super::finish_within(Duration::from_secs(1), soon), Some(5));
        let never = std::future::pending::<()>();
        assert_eq!(super::finish_within(Duration::from_millis(20), never), None);
    }
}
