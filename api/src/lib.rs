//! xsocial's API, the backend the desktop app talks to (see docs/cloud.md), run as a Cloudflare
//! Worker and compiled to WebAssembly by worker-build. The Workers runtime calls `fetch` for
//! every request: `routes` decides which action it asks for, `accounts` or `orgs` does it, and
//! a refusal (`http::Refusal`) becomes its JSON error. It calls `scheduled` on the cron, the
//! publisher's backstop.

use worker::{
    Bucket, Context, Date, Env, ObjectNamespace, Request, Response, Result, ScheduleContext,
    ScheduledEvent, console_error, event,
};

use crate::conversations::conversation::ConversationPath;
use crate::conversations::messages::MessagePath;
use crate::http::Refusal;
use crate::models::Db;
use crate::routes::{Route, Routed, View};

mod accounts;
mod analytics;
mod annotations;
mod assets;
mod auth;
mod channels;
mod chats;
mod cipher;
mod collection;
mod companies;
mod content;
mod conversations;
mod diffs;
mod email;
mod engagements;
mod events;
mod github;
mod graphql;
mod health;
mod http;
mod ids;
mod imports;
mod insights;
mod issues;
mod keys;
mod knowledge;
mod leads;
mod metrics;
mod mock;
mod models;
mod names;
mod notes;
mod object;
mod orgs;
mod password;
mod pictures;
mod posts;
mod proposals;
mod publications;
mod publisher;
mod publora;
mod random;
mod refs;
mod repositories;
mod review;
mod routes;
mod schedules;
mod secrets;
mod settings;
mod signing;
mod skills;
mod socials;
mod strategy;
mod tagging;
mod tags;
mod throttle;
mod views;
mod visits;

/// What every action has to hand: the database, the bucket of large values (R2), the orgs'
/// Durable Objects, the time the request came in, and the IP it came from, which Cloudflare
/// gives every request (`CF-Connecting-IP`) and a local `wrangler dev` may not.
pub struct Call<'a> {
    pub db: &'a Db,
    pub files: &'a Bucket,
    /// Each org's `Org` object (src/object.rs), by the org's id.
    pub objects: &'a ObjectNamespace,
    pub now: i64,
    pub ip: Option<String>,
    /// The key the org's secrets are sealed under (src/cipher.rs): the Worker secret
    /// `SECRETS_KEY`; `None` where it isn't set, which only the routes on secrets refuse.
    pub secrets_key: Option<String>,
    /// Where Publora's API is (`publora_url`).
    pub publora_url: String,
    /// Where GitHub's API is (`github_url`).
    pub github_url: String,
    /// Whether an org may turn the mocked Publora on: only on a local API, as the request's host
    /// says (`mock::allowed_at`).
    pub mocks_allowed: bool,
}

impl Call<'_> {
    /// The publisher, to send the org's schedules through Publora (src/publisher.rs).
    pub fn publisher(&self) -> publisher::Publisher<'_> {
        publisher::Publisher {
            db: self.db,
            files: self.files,
            secrets_key: self.secrets_key.as_deref(),
            publora_url: &self.publora_url,
        }
    }
}

/// Where Publora's API is: the var `PUBLORA_URL` (wrangler.jsonc), its real address unless the
/// tests set their stand-in's.
pub fn publora_url(env: &Env) -> String {
    env.var("PUBLORA_URL")
        .map(|url| url.to_string())
        .unwrap_or_else(|_| xsocial_core::publora::API.to_string())
}

/// Where GitHub's API is: the var `GITHUB_URL` (wrangler.jsonc), its real address unless the
/// tests set their stand-in's.
pub fn github_url(env: &Env) -> String {
    env.var("GITHUB_URL")
        .map(|url| url.to_string())
        .unwrap_or_else(|_| github::API.to_string())
}

/// Answers one request. Once one that may change an org's data has (`routes::changes`), the org's
/// desktops are told (src/object.rs), after the answer is on its way.
#[event(fetch)]
async fn fetch(mut request: Request, env: Env, context: Context) -> Result<Response> {
    let path = request.path();
    let method = request.method();
    let route = match routes::route(&method, &path) {
        Routed::To(route) => route,
        Routed::MethodNotAllowed => return Refusal::method_not_allowed().response(),
        Routed::NotFound => return Refusal::not_found().response(),
    };

    let db = Db::new(env.d1("DB")?);
    let files = env.bucket("DATA")?;
    let objects = env.durable_object("ORG")?;
    let call = Call {
        db: &db,
        files: &files,
        objects: &objects,
        now: now(),
        ip: request.headers().get("CF-Connecting-IP")?,
        secrets_key: env.secret("SECRETS_KEY").ok().map(|key| key.to_string()),
        publora_url: publora_url(&env),
        github_url: github_url(&env),
        mocks_allowed: mock::allowed_at(request.url()?.host_str()),
    };
    match answer(route, &mut request, &call).await {
        Ok(response) => {
            // A refusal changed nothing; whatever answered 2xx may have, unless it says it
            // didn't (`http::unchanged_if`: the extension's page seen again).
            // Its members' desktops are told what it changed, named, to reload only that.
            if let Some((org, topics)) = routes::changes(&method, &path)
                && (200..300).contains(&response.status_code())
                && !http::changed_nothing(&response)
            {
                let change = object::OrgChange {
                    org,
                    topics: &topics,
                };
                object::tell_change(&objects, &change, &context);
            }
            Ok(response)
        }
        Err(refusal) => refusal.response(),
    }
}

/// The publisher's backstop, on the cron (wrangler.jsonc, `triggers`; every 10 minutes): each
/// org with a part waiting or being sent has its object set its alarm again (object.rs,
/// `arm_org_alarm`),
/// so a queue whose alarm was lost goes on within 10 minutes. Nothing is sent from here: the
/// alarm sends, as it always does. An org that can't be reached is logged and the next is armed.
#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _context: ScheduleContext) {
    if let Err(error) = rearm(&env).await {
        console_error!("the cron could not re-arm the orgs' alarms: {error}");
    }
}

/// Re-arms every org's alarm with something waiting, as [`scheduled`] says.
async fn rearm(env: &Env) -> Result<()> {
    let db = Db::new(env.d1("DB")?);
    let objects = env.durable_object("ORG")?;
    for org in db.schedules().orgs_waiting().await? {
        if let Err(error) = object::arm_org_alarm(&objects, &org).await {
            console_error!("org {org}'s alarm could not be set again: {error}");
        }
    }
    Ok(())
}

/// The answer to `route`: the action it names, done.
async fn answer(
    route: Route<'_>,
    request: &mut Request,
    call: &Call<'_>,
) -> std::result::Result<Response, Refusal> {
    match route {
        Route::Health => health::answer(call).await,
        Route::LookUpInvitation => accounts::lookup(request, call).await,
        Route::CreateAccount => accounts::create(request, call).await,
        Route::SignIn => accounts::sign_in(request, call).await,
        Route::PubloraEvents(org) => events::receive(org, request, call).await,
        Route::Sessions => accounts::sessions(request, call).await,
        Route::SignOut => accounts::sign_out(request, call).await,
        Route::EndSession(id) => accounts::end_session(id, request, call).await,
        Route::Me => accounts::me(request, call).await,
        Route::ChangePassword => accounts::change_password(request, call).await,
        Route::UpdateMe => accounts::update(request, call).await,
        Route::SetPicture => accounts::set_picture(request, call).await,

        Route::CreateOrg => orgs::create_org(request, call).await,
        Route::Orgs => orgs::list_orgs(request, call).await,
        Route::JoinOrg => orgs::join_org(request, call).await,
        Route::Org(org) => orgs::read_org(org, request, call).await,
        Route::Changes(org) => object::connect_socket(org, request, call).await,
        Route::Members(org) => orgs::list_members(org, request, call).await,
        Route::SetRole { org, user } => {
            orgs::set_member_role(&orgs::MemberPath { org, user }, request, call).await
        }
        Route::RemoveMember { org, user } => {
            orgs::remove_member(&orgs::MemberPath { org, user }, request, call).await
        }
        Route::MemberPicture { org, user } => pictures::get(org, user, request, call).await,
        Route::Invite(org) => orgs::invite_member(org, request, call).await,
        Route::Invitations(org) => orgs::list_invitations(org, request, call).await,
        Route::Revoke { org, invitation } => {
            let path = orgs::InvitationPath { org, invitation };
            orgs::revoke_invitation(&path, request, call).await
        }

        Route::JoinedConversations(org) => {
            conversations::conversation::list_joined_conversations(org, request, call).await
        }
        Route::BrowsableChannels(org) => {
            conversations::conversation::list_browsable_channels(org, request, call).await
        }
        Route::MakeChannel(org) => conversations::channels::make_channel(org, request, call).await,
        Route::OpenDirect(org) => conversations::direct::open_direct(org, request, call).await,
        Route::Conversation { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::conversation::read_conversation(&path, request, call).await
        }
        Route::UpdateChannel { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::channels::update_channel(&path, request, call).await
        }
        Route::ArchiveChannel { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::channels::archive_channel(&path, request, call).await
        }
        Route::JoinChannel { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::channels::join_channel(&path, request, call).await
        }
        Route::LeaveChannel { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::channels::leave_channel(&path, request, call).await
        }
        Route::AddChannelMembers { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::channels::add_channel_members(&path, request, call).await
        }
        Route::ConversationMessages { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::messages::list_messages(&path, request, call).await
        }
        Route::WriteMessage { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::messages::write_message(&path, request, call).await
        }
        Route::EditMessage {
            org,
            conversation,
            message,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message,
            };
            conversations::messages::edit_message(&path, request, call).await
        }
        Route::DeleteMessage {
            org,
            conversation,
            message,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message,
            };
            conversations::messages::delete_message(&path, request, call).await
        }
        Route::Thread {
            org,
            conversation,
            root,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message: root,
            };
            conversations::messages::read_thread(&path, request, call).await
        }
        Route::MarkRead { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::messages::mark_read(&path, request, call).await
        }
        Route::UnreadConversations(org) => {
            conversations::conversation::list_unread(org, request, call).await
        }
        Route::AddReaction {
            org,
            conversation,
            message,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message,
            };
            conversations::reactions::add_reaction(&path, request, call).await
        }
        Route::RemoveReaction {
            org,
            conversation,
            message,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message,
            };
            conversations::reactions::remove_reaction(&path, request, call).await
        }
        Route::UploadConversationFile { org, conversation } => {
            let path = ConversationPath { org, conversation };
            conversations::files::upload_file(&path, request, call).await
        }
        Route::ConversationFile {
            org,
            conversation,
            file,
        } => {
            let path = conversations::files::FilePath {
                org,
                conversation,
                file,
            };
            conversations::files::download_file(&path, request, call).await
        }
        Route::FollowThread {
            org,
            conversation,
            root,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message: root,
            };
            conversations::threads::follow_thread(&path, request, call).await
        }
        Route::UnfollowThread {
            org,
            conversation,
            root,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message: root,
            };
            conversations::threads::unfollow_thread(&path, request, call).await
        }
        Route::MarkThreadRead {
            org,
            conversation,
            root,
        } => {
            let path = MessagePath {
                org,
                conversation,
                message: root,
            };
            conversations::threads::mark_thread_read(&path, request, call).await
        }
        Route::Chats(org) => chats::list(org, request, call).await,
        Route::StartChat(org) => chats::start(org, request, call).await,
        Route::Chat { org, chat } => chats::show(org, chat, request, call).await,
        Route::DeleteChat { org, chat } => chats::delete(org, chat, request, call).await,
        Route::ChatSession { org, chat } => chats::set_session(org, chat, request, call).await,
        Route::AddMessage { org, chat } => chats::add(org, chat, request, call).await,
        Route::ChatMessages { org, chat } => chats::messages(org, chat, request, call).await,
        Route::CallTool { org, chat } => chats::call_tool(org, chat, request, call).await,
        Route::EndTool { org, message } => chats::end_tool(org, message, request, call).await,
        Route::Image { org, image } => chats::image(org, image, request, call).await,
        Route::MessageFile { org, file } => chats::file(org, file, request, call).await,
        Route::Knowledge(org) => knowledge::show(org, request, call).await,
        Route::PutFile(org) => knowledge::put_file(org, request, call).await,
        Route::File(org) => knowledge::file(org, request, call).await,
        Route::RemoveFile(org) => knowledge::remove_file(org, request, call).await,
        Route::SaveLink(org) => knowledge::save_link(org, request, call).await,
        Route::LinkBody { org, link } => knowledge::link_body(org, link, request, call).await,
        Route::RemoveLink { org, link } => knowledge::remove_link(org, link, request, call).await,
        Route::Leads(org) => leads::list(org, request, call).await,
        Route::AllLeads(org) => leads::all(org, request, call).await,
        Route::AddLeads(org) => leads::add(org, request, call).await,
        Route::FindLead(org) => leads::find(org, request, call).await,
        Route::RemoveLeads(org) => leads::remove(org, request, call).await,
        Route::ArchiveLeads(org) => leads::archive(org, request, call).await,
        Route::UnarchiveLeads(org) => leads::unarchive(org, request, call).await,
        Route::AssignLeads(org) => leads::assign_leads(org, request, call).await,
        Route::Lead { org, lead } => leads::show(org, lead, request, call).await,
        Route::Notes { org, lead } => notes::list(org, lead, request, call).await,
        Route::AddNote { org, lead } => notes::add(org, lead, request, call).await,
        Route::UpdateNote { org, note } => notes::update(org, note, request, call).await,
        Route::RemoveNote { org, note } => notes::remove(org, note, request, call).await,
        Route::LeadCompanies { org, lead } => companies::of_lead(org, lead, request, call).await,
        Route::SubjectTags { org, subject } => tagging::list(subject, org, request, call).await,
        Route::AddSubjectTag { org, subject } => tagging::add(subject, org, request, call).await,
        Route::UpdateSubjectTag { org, subject, tag } => {
            tagging::update(subject, org, tag, request, call).await
        }
        Route::RemoveSubjectTag { org, subject, tag } => {
            tagging::remove(subject, org, tag, request, call).await
        }
        Route::TagLead { org, lead } => tagging::set_on_lead(org, lead, request, call).await,
        Route::TagCompany { org, company } => {
            tagging::set_on_company(org, company, request, call).await
        }
        Route::Retag { org, subject } => tagging::retag(subject, org, request, call).await,
        Route::Companies(org) => companies::list(org, request, call).await,
        Route::AddCompany(org) => companies::add(org, request, call).await,
        Route::FindCompany(org) => companies::find(org, request, call).await,
        Route::Company { org, company } => companies::show(org, company, request, call).await,
        Route::RemoveCompany { org, company } => {
            companies::remove(org, company, request, call).await
        }
        Route::LookUpCompany { org, company } => {
            companies::look_up(org, company, request, call).await
        }
        Route::CompanyRaw { org, company } => companies::raw(org, company, request, call).await,
        Route::AssignCompany { org, company } => {
            companies::assign(org, company, request, call).await
        }
        Route::CompanyLeads { org, company } => companies::leads(org, company, request, call).await,
        Route::LinkLeads { org, company } => companies::link(org, company, request, call).await,
        Route::UnlinkLeads { org, company } => companies::unlink(org, company, request, call).await,
        Route::Blacklist(org) => leads::blacklist(org, request, call).await,
        Route::AddToBlacklist(org) => leads::add_to_blacklist(org, request, call).await,
        Route::RemoveFromBlacklist(org) => leads::remove_from_blacklist(org, request, call).await,
        Route::Tags(org) => tags::list(org, request, call).await,
        Route::AddTag(org) => tags::add(org, request, call).await,
        Route::RankTags(org) => tags::rank(org, request, call).await,
        Route::UpdateTag { org, tag } => tags::update(org, tag, request, call).await,
        Route::RemoveTag { org, tag } => tags::remove(org, tag, request, call).await,

        Route::Runs(org) => collection::list(org, request, call).await,
        Route::StartRun(org) => collection::start(org, request, call).await,
        Route::LeadsToCheck(org) => collection::leads_to_check(org, request, call).await,
        Route::Run { org, run } => collection::show(org, run, request, call).await,
        Route::FinishRun { org, run } => collection::finish(org, run, request, call).await,
        Route::HoldRun { org, run } => collection::hold(org, run, request, call).await,
        Route::Scrapes { org, run } => collection::scrapes(org, run, request, call).await,
        Route::StartScrape { org, run } => collection::start_scrape(org, run, request, call).await,
        Route::OnApify { org, scrape } => collection::on_apify(org, scrape, request, call).await,
        Route::FailScrape { org, scrape } => collection::fail(org, scrape, request, call).await,
        Route::ScrapeResults { org, scrape } => {
            collection::results(org, scrape, request, call).await
        }
        Route::LeadActivities { org, lead } => {
            collection::lead_activities(org, lead, request, call).await
        }
        Route::LeadCost { org, lead } => analytics::lead_cost(org, lead, request, call).await,

        Route::LeaseProposal(org) => proposals::lease(org, request, call).await,
        Route::Proposal { org, proposal } => proposals::show(org, proposal, request, call).await,
        Route::AnswerProposal { org, proposal } => {
            proposals::answer(org, proposal, request, call).await
        }
        Route::FailProposal { org, proposal } => {
            proposals::fail(org, proposal, request, call).await
        }
        Route::RetryProposal { org, proposal } => {
            proposals::retry(org, proposal, request, call).await
        }
        Route::CancelProposals(org) => proposals::cancel_many(org, request, call).await,
        Route::ReviseProposal { org, proposal } => {
            proposals::revise(org, proposal, request, call).await
        }
        Route::SuggestProposal { org, proposal } => {
            proposals::suggest(org, proposal, request, call).await
        }
        Route::Transcript { org, proposal } => {
            proposals::transcript(org, proposal, request, call).await
        }
        Route::Proposals(org) => review::proposals(org, request, call).await,
        Route::ProposalCount(org) => review::proposal_count(org, request, call).await,

        Route::Review(org) => review::review(org, request, call).await,
        Route::ReviewCounts(org) => review::review_counts(org, request, call).await,
        Route::ReviewCards(org) => review::review_cards(org, request, call).await,
        Route::Feed(org) => review::feed(org, request, call).await,
        Route::FeedCounts(org) => review::feed_counts(org, request, call).await,
        Route::Activity { org, activity } => review::show(org, activity, request, call).await,
        Route::Cards(org) => review::cards(org, request, call).await,
        Route::SetImportance { org, activity } => {
            review::set_importance(org, activity, request, call).await
        }
        Route::SetTags { org, activity } => review::set_tags(org, activity, request, call).await,
        Route::Raw { org, activity } => review::raw(org, activity, request, call).await,
        Route::Settle { org, activity } => review::settle(org, activity, request, call).await,
        Route::SettleMany(org) => review::settle_many(org, request, call).await,
        Route::SnoozeMany(org) => review::snooze_many(org, request, call).await,
        Route::Snooze { org, activity } => review::snooze(org, activity, request, call).await,
        Route::Wake { org, activity } => review::wake(org, activity, request, call).await,
        Route::ArchiveActivity { org, activity } => {
            review::archive(org, activity, request, call).await
        }
        Route::UnarchiveActivity { org, activity } => {
            review::unarchive(org, activity, request, call).await
        }
        Route::RemoveActivity { org, activity } => {
            review::remove(org, activity, request, call).await
        }

        Route::Engagements { org, activity } => {
            engagements::list(org, activity, request, call).await
        }
        Route::RecordEngagement { org, activity } => {
            engagements::record(org, activity, request, call).await
        }
        Route::Responses { org, activity } => {
            engagements::responses(org, activity, request, call).await
        }
        Route::Engaged(org) => engagements::engaged(org, request, call).await,
        Route::EngagedComments(org) => engagements::on_comments(org, request, call).await,
        Route::DeleteEngagement { org, engagement } => {
            engagements::delete(org, engagement, request, call).await
        }
        Route::Respond(org) => engagements::respond(org, request, call).await,
        Route::ShownReplies(org) => engagements::shown(org, request, call).await,
        Route::Past { org, lead } => engagements::past(org, lead, request, call).await,

        Route::ScheduleEngagement { org, activity } => {
            let activity_at = schedules::ActivityAt { org, id: activity };
            schedules::schedule(&activity_at, request, call).await
        }
        Route::ActivitySchedules { org, activity } => {
            schedules::of_activity(org, activity, request, call).await
        }
        Route::Schedules(org) => schedules::list(org, request, call).await,
        Route::ScheduleCount(org) => schedules::count(org, request, call).await,
        Route::RetrySchedule { org, schedule } => {
            schedules::retry(org, schedule, request, call).await
        }
        Route::CancelSchedule { org, schedule } => {
            schedules::cancel(org, schedule, request, call).await
        }
        Route::CancelSchedules(org) => schedules::cancel_many(org, request, call).await,
        Route::PubloraConnections(org) => schedules::connections(org, request, call).await,
        Route::PubloraKeys(org) => keys::list_keys(org, request, call).await,
        Route::AddPubloraKey(org) => keys::add_key(org, request, call).await,
        Route::UpdatePubloraKey { org, key } => keys::update_key(org, key, request, call).await,
        Route::DeletePubloraKey { org, key } => keys::delete_key(org, key, request, call).await,
        Route::SyncPubloraKey { org, key } => {
            socials::sync_publora_key(org, key, request, call).await
        }
        Route::PubloraAccounts(org) => socials::list_accounts(org, request, call).await,
        Route::SetPubloraAccountOwner { org, account } => {
            socials::set_account_owner(org, account, request, call).await
        }

        Route::Channels(org) => channels::list_channels(org, request, call).await,
        Route::ChannelStats { org, channel } => metrics::channel(org, channel, request, call).await,
        Route::SetChannelOwner { org, channel } => {
            channels::set_channel_owner(org, channel, request, call).await
        }
        Route::ContentTags(org) => content::tags::list(org, request, call).await,
        Route::AddContentTag(org) => content::tags::add(org, request, call).await,
        Route::RenameContentTag { org, tag } => {
            content::tags::rename(org, tag, request, call).await
        }
        Route::RemoveContentTag { org, tag } => {
            content::tags::remove(org, tag, request, call).await
        }
        Route::IdeaGroups(org) => content::groups::list(org, request, call).await,
        Route::AddIdeaGroup(org) => content::groups::add(org, request, call).await,
        Route::OrderIdeaGroups(org) => content::groups::order(org, request, call).await,
        Route::RenameIdeaGroup { org, group } => {
            content::groups::rename(org, group, request, call).await
        }
        Route::RemoveIdeaGroup { org, group } => {
            content::groups::remove(org, group, request, call).await
        }
        Route::Ideas(org) => content::ideas::list(org, request, call).await,
        Route::AddIdea(org) => content::ideas::add(org, request, call).await,
        Route::Idea { org, idea } => content::ideas::get(org, idea, request, call).await,
        Route::UpdateIdea { org, idea } => content::ideas::update(org, idea, request, call).await,
        Route::PlaceIdea { org, idea } => content::ideas::place(org, idea, request, call).await,
        Route::RemoveIdea { org, idea } => content::ideas::remove(org, idea, request, call).await,
        Route::IdeaComments { org, idea } => {
            content::comments::list(org, idea, request, call).await
        }
        Route::AddIdeaComment { org, idea } => {
            content::comments::add(org, idea, request, call).await
        }
        Route::EditIdeaComment { org, comment } => {
            content::comments::edit(org, comment, request, call).await
        }
        Route::RemoveIdeaComment { org, comment } => {
            content::comments::remove(org, comment, request, call).await
        }

        Route::Issues(org) => issues::issue::list(org, request, call).await,
        Route::AddIssue(org) => issues::issue::add(org, request, call).await,
        Route::Issue { org, issue } => issues::issue::get(org, issue, request, call).await,
        Route::UpdateIssue { org, issue } => issues::issue::update(org, issue, request, call).await,
        Route::RemoveIssue { org, issue } => issues::issue::remove(org, issue, request, call).await,
        Route::IssueComments { org, issue } => {
            issues::comments::list(org, issue, request, call).await
        }
        Route::AddIssueComment { org, issue } => {
            issues::comments::add(org, issue, request, call).await
        }
        Route::EditIssueComment { org, comment } => {
            issues::comments::edit(org, comment, request, call).await
        }
        Route::RemoveIssueComment { org, comment } => {
            issues::comments::remove(org, comment, request, call).await
        }
        Route::IssuePulls { org, issue } => issues::pulls::list(org, issue, request, call).await,
        Route::LinkPull { org, issue } => issues::pulls::link(org, issue, request, call).await,
        Route::UnlinkPull {
            org,
            issue,
            repository,
            number,
        } => issues::pulls::unlink(org, issue, (repository, number), request, call).await,
        Route::Pulls(org) => issues::pulls::search(org, request, call).await,
        Route::Projects(org) => issues::projects::list(org, request, call).await,
        Route::AddProject(org) => issues::projects::add(org, request, call).await,
        Route::Project { org, project } => issues::projects::get(org, project, request, call).await,
        Route::UpdateProject { org, project } => {
            issues::projects::update(org, project, request, call).await
        }
        Route::RemoveProject { org, project } => {
            issues::projects::remove(org, project, request, call).await
        }
        Route::IssueLabels(org) => issues::labels::list(org, request, call).await,
        Route::AddIssueLabel(org) => issues::labels::add(org, request, call).await,
        Route::RenameIssueLabel { org, label } => {
            issues::labels::rename(org, label, request, call).await
        }
        Route::RemoveIssueLabel { org, label } => {
            issues::labels::remove(org, label, request, call).await
        }

        Route::RecordViews(org) => views::record(org, request, call).await,
        Route::Viewers(org) => views::viewers(org, request, call).await,
        Route::Views(org) => views::list(org, request, call).await,
        Route::RecordVisits(org) => visits::record(org, request, call).await,
        Route::MyVisits(org) => visits::read_mine(org, request, call).await,
        Route::MemberVisits { org, user } => {
            let member_at = visits::MemberAt { org, user };
            visits::read_member(&member_at, request, call).await
        }
        Route::Refs(org) => refs::list(org, request, call).await,
        Route::SaveRef(org) => refs::save(org, request, call).await,
        Route::AddRefs(org) => refs::add(org, request, call).await,
        Route::Ref { org, saved } => refs::get(org, saved, request, call).await,
        Route::RefPage { org, saved } => refs::page(org, saved, request, call).await,
        Route::ChangeRef { org, saved } => refs::change(org, saved, request, call).await,
        Route::NoteRef { org, saved } => refs::note(org, saved, request, call).await,
        Route::TagRef { org, saved } => refs::tags(org, saved, request, call).await,
        Route::Assets(org) => assets::list(org, request, call).await,
        Route::AddAsset(org) => assets::add(org, request, call).await,
        Route::Asset { org, asset } => assets::get(org, asset, request, call).await,
        Route::AssetFile { org, asset } => assets::file(org, asset, request, call).await,
        Route::AssetLink { org, asset } => assets::link(org, asset, request, call).await,
        Route::UpdateAsset { org, asset } => assets::update(org, asset, request, call).await,
        Route::RemoveAsset { org, asset } => assets::remove(org, asset, request, call).await,
        Route::StartUpload(org) => assets::uploads::start(org, request, call).await,
        Route::UploadPart { org, asset, part } => {
            let sent = assets::uploads::Part {
                upload: assets::uploads::Upload { org, asset },
                number: part,
            };
            assets::uploads::part(&sent, request, call).await
        }
        Route::EndUpload { org, asset } => {
            let upload = assets::uploads::Upload { org, asset };
            assets::uploads::end(&upload, request, call).await
        }
        Route::AbortUpload { org, asset } => {
            let upload = assets::uploads::Upload { org, asset };
            assets::uploads::abort(&upload, request, call).await
        }
        Route::Skills(org) => skills::list(org, request, call).await,
        Route::AddSkill(org) => skills::add(org, request, call).await,
        Route::Skill { org, skill } => skills::get(org, skill, request, call).await,
        Route::UpdateSkill { org, skill } => skills::update(org, skill, request, call).await,
        Route::SaveSkill { org, skill } => skills::save(org, skill, request, call).await,
        Route::SkillArchive {
            org,
            skill,
            version,
        } => skills::archive(org, skill, version, request, call).await,
        Route::RemoveSkill { org, skill } => skills::remove(org, skill, request, call).await,
        Route::Publications(org) => publications::list(org, request, call).await,
        Route::DraftPublication(org) => publications::create(org, request, call).await,
        Route::Publication { org, publication } => {
            publications::get(org, publication, request, call).await
        }
        Route::ChangePublication { org, publication } => {
            publications::change(org, publication, request, call).await
        }
        Route::RemovePublication { org, publication } => {
            let publication_at = publications::PublicationAt {
                org,
                id: publication,
            };
            publications::remove(&publication_at, request, call).await
        }
        Route::AddMedium { org, publication } => {
            publications::add_medium(org, publication, request, call).await
        }
        Route::RemoveMedium {
            org,
            publication,
            medium,
        } => publications::remove_medium(org, publication, medium, request, call).await,
        Route::SchedulePublication { org, publication } => {
            let publication_at = publications::PublicationAt {
                org,
                id: publication,
            };
            publications::schedule(&publication_at, request, call).await
        }
        Route::PublishPublication { org, publication } => {
            let publication_at = publications::PublicationAt {
                org,
                id: publication,
            };
            publications::publish(&publication_at, request, call).await
        }
        Route::UnschedulePublication { org, publication } => {
            let publication_at = publications::PublicationAt {
                org,
                id: publication,
            };
            publications::unschedule(&publication_at, request, call).await
        }
        Route::PublicationMetrics { org, publication } => {
            metrics::publication(org, publication, request, call).await
        }
        Route::Insights(org) => insights::get(org, request, call).await,
        Route::RemoveRef { org, saved } => refs::remove(org, saved, request, call).await,

        Route::OrgSettings(org) => settings::org(org, request, call).await,
        Route::SetOrgSettings(org) => settings::set_org(org, request, call).await,
        Route::SetSecret { org, secret } => settings::set_secret(org, secret, request, call).await,
        Route::ClearSecret { org, secret } => {
            settings::clear_secret(org, secret, request, call).await
        }
        Route::RevealSecret { org, secret } => settings::reveal(org, secret, request, call).await,
        Route::MemberSettings(org) => settings::member(org, request, call).await,
        Route::SetMemberSettings(org) => settings::set_member(org, request, call).await,

        Route::Repositories(org) => repositories::list(org, request, call).await,
        Route::AddRepository(org) => repositories::add(org, request, call).await,
        Route::UpdateRepository { org, repository } => {
            repositories::update(org, repository, request, call).await
        }
        Route::RemoveRepository { org, repository } => {
            repositories::remove(org, repository, request, call).await
        }
        Route::RepositoryLayers { org, repository } => {
            repositories::layers(org, repository, request, call).await
        }
        Route::SetRepositoryLayers { org, repository } => {
            repositories::set_layers(org, repository, request, call).await
        }
        Route::PullDiffs {
            org,
            repository,
            number,
        } => diffs::read::of_pull(org, (repository, number), request, call).await,
        Route::StartDiff {
            org,
            repository,
            number,
        } => diffs::start::start(org, (repository, number), request, call).await,
        Route::Diff { org, diff } => diffs::read::show(org, diff, request, call).await,
        Route::DiffFiles { org, diff } => diffs::read::files(org, diff, request, call).await,
        Route::LeaseDiff(org) => diffs::build::lease(org, request, call).await,
        Route::RenewDiff { org, diff } => diffs::build::renew(org, diff, request, call).await,
        Route::AnswerDiff { org, diff } => diffs::build::answer(org, diff, request, call).await,
        Route::FailDiff { org, diff } => diffs::build::fail(org, diff, request, call).await,
        Route::DiffViews { org, diff } => diffs::views::of_diff(org, diff, request, call).await,
        Route::MarkDiffViews { org, diff } => diffs::views::mark(org, diff, request, call).await,
        Route::RepositoryContent { org, repository } => {
            diffs::content::content(org, repository, request, call).await
        }
        Route::PullFiles {
            org,
            repository,
            number,
        } => diffs::current::files(org, (repository, number), request, call).await,
        Route::PullAnnotations {
            org,
            repository,
            number,
        } => annotations::list(org, (repository, number), request, call).await,
        Route::AddAnnotation {
            org,
            repository,
            number,
        } => annotations::add(org, (repository, number), request, call).await,
        Route::EditAnnotation { org, annotation } => {
            annotations::edit(org, annotation, request, call).await
        }
        Route::ResolveAnnotation { org, annotation } => {
            annotations::resolve(org, annotation, request, call).await
        }
        Route::RemoveAnnotation { org, annotation } => {
            annotations::remove(org, annotation, request, call).await
        }
        Route::ReplyToAnnotation { org, annotation } => {
            annotations::reply(org, annotation, request, call).await
        }
        Route::EditAnnotationReply { org, reply } => {
            annotations::edit_reply(org, reply, request, call).await
        }
        Route::RemoveAnnotationReply { org, reply } => {
            annotations::remove_reply(org, reply, request, call).await
        }
        Route::QueryGithub(org) => github::query(org, request, call).await,

        Route::OrgStrategy(org) => strategy::org(org, request, call).await,
        Route::SetOrgStrategy(org) => strategy::set_org(org, request, call).await,
        Route::OrgStrategyVersions(org) => strategy::org_versions(org, request, call).await,
        Route::OrgStrategyDraft(org) => strategy::org_draft(org, request, call).await,
        Route::SetOrgStrategyDraft(org) => strategy::set_org_draft(org, request, call).await,
        Route::DiscardOrgStrategyDraft(org) => {
            strategy::discard_org_draft(org, request, call).await
        }
        Route::OwnStrategy(org) => strategy::own(org, request, call).await,
        Route::OwnStrategyDraft(org) => strategy::own_draft(org, request, call).await,
        Route::SetOwnStrategyDraft(org) => strategy::set_own_draft(org, request, call).await,
        Route::DiscardOwnStrategyDraft(org) => {
            strategy::discard_own_draft(org, request, call).await
        }
        Route::SetOwnStrategy(org) => strategy::set_own(org, request, call).await,
        Route::OwnStrategyVersions(org) => strategy::own_versions(org, request, call).await,
        Route::DeleteOrgStrategyVersion { org, version } => {
            strategy::delete_org_version(org, version, request, call).await
        }
        Route::DeleteOwnStrategyVersion { org, version } => {
            strategy::delete_own_version(org, version, request, call).await
        }
        Route::MemberStrategy { org, member } => strategy::member(org, member, request, call).await,

        Route::Analytics { org, view } => match view {
            View::Engagement => analytics::engagement(org, request, call).await,
            View::Costs => analytics::costs(org, request, call).await,
            View::Coverage => analytics::coverage(org, request, call).await,
            View::Usage => analytics::usage(org, request, call).await,
        },
        Route::Research(org) => analytics::research(org, request, call).await,

        Route::StartImport(org) => imports::start(org, request, call).await,
        Route::Import { org, import } => imports::show(org, import, request, call).await,
        Route::ImportRows { org, import } => imports::rows(org, import, request, call).await,
        Route::CheckImport { org, import } => imports::check(org, import, request, call).await,
        Route::ImportSettings { org, import } => {
            imports::settings(org, import, request, call).await
        }
        Route::FinishImport { org, import } => imports::finish(org, import, request, call).await,
    }
}

/// The time, in milliseconds since the epoch. A Worker's clock only moves between requests'
/// awaits, never within a computation, so one reading per request is all an action needs.
fn now() -> i64 {
    // A u64 of milliseconds since 1970 fits an i64 for the next 290 million years.
    Date::now().as_millis() as i64
}
