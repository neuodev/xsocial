//! Which action a request asks for, decided from its method and path alone, apart from the
//! actions themselves (accounts.rs, orgs.rs), so the routing is tested natively with
//! `cargo test`.
//!
//! ```text
//! GET    /health                              it answers, and how migrated D1 is (no session)
//!
//! POST   /v1/invitations/lookup               what a code is for                 (no session)
//! POST   /v1/accounts                         create an account with a code      (no session)
//! POST   /v1/sessions                         sign in                            (no session)
//! POST   /v1/publora/<org>/events             Publora's news of the org's posts  (signed, no session)
//! GET    /v1/sessions                         the user's sessions
//! DELETE /v1/sessions/current                 sign out
//! DELETE /v1/sessions/<id>                    end one of the user's sessions
//! GET    /v1/me                               who is signed in
//! PUT    /v1/me                               change one's details (name), each left out kept
//! PUT    /v1/me/password                      change one's password
//! PUT    /v1/me/picture                       set one's picture: its bytes
//!
//! POST   /v1/orgs                             create an org
//! GET    /v1/orgs                             the user's orgs
//! POST   /v1/invitations/accept               join an org with its code
//! GET    /v1/orgs/<org>                       the org
//! GET    /v1/orgs/<org>/changes               a WebSocket told "changed" after each change
//! GET    /v1/orgs/<org>/members               its members
//! PUT    /v1/orgs/<org>/members/<user>        change a member's role             (admins)
//! DELETE /v1/orgs/<org>/members/<user>        remove a member, or leave
//! GET    /v1/orgs/<org>/members/<user>/picture  a member's picture (?v=<pictureAt>)
//! POST   /v1/orgs/<org>/invitations           invite: make a code                (admins)
//! GET    /v1/orgs/<org>/invitations           its open invitations               (admins)
//! DELETE /v1/orgs/<org>/invitations/<id>      revoke one                         (admins)
//!
//! GET    /v1/orgs/<org>/leads                 a page of its leads (?archived=&search=&from=&limit=)
//! POST   /v1/orgs/<org>/leads                 add leads
//! GET    /v1/orgs/<org>/leads/all             every lead on the list
//! GET    /v1/orgs/<org>/leads/find            the lead of a profile (?profile=)
//! POST   /v1/orgs/<org>/leads/remove          remove (delete) leads    (one's own, or admins)
//! POST   /v1/orgs/<org>/leads/archive         archive leads            (one's own, or admins)
//! POST   /v1/orgs/<org>/leads/unarchive       unarchive leads          (one's own, or admins)
//! PUT    /v1/orgs/<org>/leads/owner           give leads to a member   (admins)
//! GET    /v1/orgs/<org>/leads/<id>            one lead
//! GET    /v1/orgs/<org>/leads/<id>/notes      a lead's notes
//! POST   /v1/orgs/<org>/leads/<id>/notes      write a note on it
//! PUT    /v1/orgs/<org>/notes/<id>            rewrite a note                     (its author)
//! DELETE /v1/orgs/<org>/notes/<id>            remove a note                      (its author)
//! GET    /v1/orgs/<org>/leads/<id>/companies  the companies a lead works at
//! GET    /v1/orgs/<org>/companies             a page of its companies (?search=&assignee=&from=&limit=)
//! POST   /v1/orgs/<org>/companies             follow a company, from its page
//! GET    /v1/orgs/<org>/companies/find        the company of a page (?profile=)
//! GET    /v1/orgs/<org>/companies/<id>        one company
//! DELETE /v1/orgs/<org>/companies/<id>        stop following it
//! PUT    /v1/orgs/<org>/companies/<id>/details   what HarvestAPI told of it  (the desktop)
//! GET    /v1/orgs/<org>/companies/<id>/raw    the item HarvestAPI returned, as received
//! PUT    /v1/orgs/<org>/companies/<id>/assignee  assign it, or to no one
//! GET    /v1/orgs/<org>/companies/<id>/leads  a page of its leads (?from=&limit=)
//! POST   /v1/orgs/<org>/companies/<id>/leads  link leads to it
//! POST   /v1/orgs/<org>/companies/<id>/leads/remove  unlink leads from it
//! PUT    /v1/orgs/<org>/leads/<id>/tags       set a lead's tags
//! PUT    /v1/orgs/<org>/companies/<id>/tags   set a company's tags
//! GET    /v1/orgs/<org>/lead-tags             its lead tags (company-tags: its company tags)
//! POST   /v1/orgs/<org>/lead-tags             add one
//! PUT    /v1/orgs/<org>/lead-tags/<id>        rename and redescribe one
//! DELETE /v1/orgs/<org>/lead-tags/<id>        remove one
//! GET    /v1/orgs/<org>/blacklist             its blacklisted profiles
//! POST   /v1/orgs/<org>/blacklist             blacklist profiles
//! DELETE /v1/orgs/<org>/blacklist             take one off it (?profile=)
//! GET    /v1/orgs/<org>/tags                  its tags
//! POST   /v1/orgs/<org>/tags                  add a tag
//! PUT    /v1/orgs/<org>/tags/priority         rank the tags
//! PUT    /v1/orgs/<org>/tags/<id>             change a tag
//! DELETE /v1/orgs/<org>/tags/<id>             remove a tag
//!
//! GET    /v1/orgs/<org>/runs                  a page of its runs (?from=&limit=)
//! POST   /v1/orgs/<org>/runs                  start a run, on one's desktop
//! GET    /v1/orgs/<org>/runs/candidates       the leads, as a run plans them
//! GET    /v1/orgs/<org>/runs/<id>             one run
//! POST   /v1/orgs/<org>/runs/<id>/finish      end it                      (its member, an admin)
//! POST   /v1/orgs/<org>/runs/<id>/lease       hold it, still at it (every minute) (its member)
//! GET    /v1/orgs/<org>/runs/<id>/scrapes     a page of its scrapes
//! POST   /v1/orgs/<org>/runs/<id>/scrapes     start one                          (its member)
//! POST   /v1/orgs/<org>/scrapes/<id>/apify    the Apify run it became            (its member)
//! POST   /v1/orgs/<org>/scrapes/<id>/fail     it failed                          (its member)
//! POST   /v1/orgs/<org>/scrapes/<id>/results  what it found                      (its member)
//! GET    /v1/orgs/<org>/leads/<id>/activities a page of what was found of a lead
//! GET    /v1/orgs/<org>/leads/<id>/cost       what checking a lead cost, ever
//!
//! POST   /v1/orgs/<org>/proposals/lease       the next one to write, on one's desktop
//! GET    /v1/orgs/<org>/proposals/<id>        one proposal
//! POST   /v1/orgs/<org>/proposals/<id>/answer what Claude wrote               (its writer)
//! POST   /v1/orgs/<org>/proposals/<id>/fail   writing it failed               (its writer)
//! POST   /v1/orgs/<org>/proposals/<id>/retry  write it again                  (its lead's owner)
//! POST   /v1/orgs/<org>/proposals/cancel      cancel one's waiting ones at once (all, or by id)
//! PUT    /v1/orgs/<org>/proposals/<id>/choices     revise its choices         (its lead's owner)
//! PUT    /v1/orgs/<org>/proposals/<id>/suggestion  change its suggestion      (its lead's owner)
//! GET    /v1/orgs/<org>/proposals/<id>/transcript  how Claude wrote it        (its lead's owner)
//! GET    /v1/orgs/<org>/proposals             a page of one's own, by status (?status=)
//! GET    /v1/orgs/<org>/proposals/count       how many of one's own, by status (?status=)
//!
//! GET    /v1/orgs/<org>/review                a page of one's review (?shelf=&importance=)
//! GET    /v1/orgs/<org>/review/counts         its counts by importance (?shelf=)
//! GET    /v1/orgs/<org>/review/cards          a page of it as cards (as /review)
//! GET    /v1/orgs/<org>/feed                  a page of the org's feed (?kind=&leads=&importance=)
//! GET    /v1/orgs/<org>/feed/counts           its counts by importance (?kind=&leads=)
//! GET    /v1/orgs/<org>/activities/<id>       one activity
//! POST   /v1/orgs/<org>/activities/<id>/settle  settle it                     (its lead's owner)
//! POST   /v1/orgs/<org>/activities/settle       settle one's own at once (by importance or id)
//! POST   /v1/orgs/<org>/activities/snooze       snooze one's own at once (by importance or id)
//! POST   /v1/orgs/<org>/activities/<id>/snooze  snooze it                     (its lead's owner)
//! POST   /v1/orgs/<org>/activities/<id>/wake    wake it                       (its lead's owner)
//! POST   /v1/orgs/<org>/activities/<id>/archive    archive it                 (its lead's owner)
//! POST   /v1/orgs/<org>/activities/<id>/unarchive  back in review             (its lead's owner)
//! POST   /v1/orgs/<org>/activities/<id>/remove     delete it                  (its lead's owner)
//! PUT    /v1/orgs/<org>/activities/<id>/importance  set how much it matters     (its lead's owner)
//! PUT    /v1/orgs/<org>/activities/<id>/tags    set its tags                  (its lead's owner)
//! GET    /v1/orgs/<org>/activities/<id>/raw     its Apify item, as collected
//! POST   /v1/orgs/<org>/activities/cards        activities as the review shows them
//!
//! GET    /v1/orgs/<org>/activities/<id>/engagements  one's engagements on it
//! POST   /v1/orgs/<org>/activities/<id>/engagements  record one made by hand
//! GET    /v1/orgs/<org>/activities/<id>/responses    the responses to one's comments on it
//! POST   /v1/orgs/<org>/engaged               record one, by LinkedIn's id (the extension)
//! POST   /v1/orgs/<org>/engaged/comments      the activities one's comments are on
//! DELETE /v1/orgs/<org>/engagements/<id>      delete one recorded by mistake  (its member)
//! POST   /v1/orgs/<org>/responses             record a response, from a notification
//! POST   /v1/orgs/<org>/responses/shown       complete replies a post's page shows
//! GET    /v1/orgs/<org>/leads/<id>/past       what came of earlier proposals for a lead
//!
//! POST   /v1/orgs/<org>/activities/<id>/schedules  schedule an engagement     (its lead's owner)
//! GET    /v1/orgs/<org>/activities/<id>/schedules  one's schedules of its proposal
//! GET    /v1/orgs/<org>/schedules             a page of one's own, by status (?status=)
//! GET    /v1/orgs/<org>/schedules/count       how many of one's own, by status (?status=)
//! POST   /v1/orgs/<org>/schedules/<id>/retry  send a failed one again           (its member)
//! POST   /v1/orgs/<org>/schedules/<id>/cancel cancel one still waiting          (its member)
//! POST   /v1/orgs/<org>/schedules/cancel      cancel one's waiting ones at once (all, or by id)
//! GET    /v1/orgs/<org>/publora/connections   the LinkedIn accounts to send as
//! GET    /v1/orgs/<org>/publora/keys          its Publora keys
//! POST   /v1/orgs/<org>/publora/keys          bring one                         (admins)
//! PUT    /v1/orgs/<org>/publora/keys/<id>     rename, replace or publish through one (admins)
//! DELETE /v1/orgs/<org>/publora/keys/<id>     remove one                        (admins)
//! POST   /v1/orgs/<org>/publora/keys/<id>/sync read one's accounts from Publora now
//! GET    /v1/orgs/<org>/publora/accounts      its accounts, across every key (?platform=&key=)
//! PUT    /v1/orgs/<org>/publora/accounts/<id>/owner  whose one is: the org's, a member's, or nobody's
//!
//! GET    /v1/orgs/<org>/channels              its channels, read from Publora
//! GET    /v1/orgs/<org>/channels/<id>/stats   one's followers and totals, read from Publora
//! PUT    /v1/orgs/<org>/channels/<id>/owner   whose it is: the org's, a member's, or nobody's
//! GET    /v1/orgs/<org>/content-tags          its content tags
//! POST   /v1/orgs/<org>/content-tags          add one
//! PUT    /v1/orgs/<org>/content-tags/<id>     rename one
//! DELETE /v1/orgs/<org>/content-tags/<id>     remove one
//! GET    /v1/orgs/<org>/idea-groups           the Ideas board's groups
//! POST   /v1/orgs/<org>/idea-groups           add one
//! PUT    /v1/orgs/<org>/idea-groups/order     order them
//! PUT    /v1/orgs/<org>/idea-groups/<id>      rename one
//! DELETE /v1/orgs/<org>/idea-groups/<id>      remove one, its ideas moved
//! GET    /v1/orgs/<org>/ideas                 a page of its ideas (?group=&tag=&search=)
//! POST   /v1/orgs/<org>/ideas                 add one
//! GET    /v1/orgs/<org>/ideas/<id>            one idea
//! PUT    /v1/orgs/<org>/ideas/<id>            change one
//! PUT    /v1/orgs/<org>/ideas/<id>/place      move one on the board
//! DELETE /v1/orgs/<org>/ideas/<id>            remove one
//! GET    /v1/orgs/<org>/ideas/<id>/comments   a page of its threads, each with its replies
//! POST   /v1/orgs/<org>/ideas/<id>/comments   comment on it, or reply in a thread
//! PUT    /v1/orgs/<org>/idea-comments/<id>    edit one's text, its writer only
//! DELETE /v1/orgs/<org>/idea-comments/<id>    remove one, its writer or an admin
//!
//! GET    /v1/orgs/<org>/issues                a page of its issues (?status=&priority=&assignee=&label=&search=)
//! POST   /v1/orgs/<org>/issues                add one
//! GET    /v1/orgs/<org>/issues/<id or number> one issue
//! PUT    /v1/orgs/<org>/issues/<id or number> change one
//! DELETE /v1/orgs/<org>/issues/<id or number> remove one
//! GET    /v1/orgs/<org>/issues/<id or number>/comments  a page of its comments, oldest first
//! POST   /v1/orgs/<org>/issues/<id or number>/comments  comment on it
//! PUT    /v1/orgs/<org>/issue-comments/<id>   edit one                           (its writer)
//! DELETE /v1/orgs/<org>/issue-comments/<id>   remove one                  (its writer, admins)
//! GET    /v1/orgs/<org>/issues/<id or number>/pulls     its pull requests, live from GitHub
//! POST   /v1/orgs/<org>/issues/<id or number>/pulls     link one
//! DELETE /v1/orgs/<org>/issues/<id or number>/pulls/<repository>/<number>   unlink one
//! GET    /v1/orgs/<org>/pulls                 a page of its repositories' pull requests (?search=)
//! GET    /v1/orgs/<org>/projects              a page of its projects (?status=)
//! POST   /v1/orgs/<org>/projects              add one
//! GET    /v1/orgs/<org>/projects/<id>         one project
//! PUT    /v1/orgs/<org>/projects/<id>         change one
//! DELETE /v1/orgs/<org>/projects/<id>         remove one, its issues kept
//! GET    /v1/orgs/<org>/issue-labels          its issue labels
//! POST   /v1/orgs/<org>/issue-labels          add one
//! PUT    /v1/orgs/<org>/issue-labels/<id>     rename one
//! DELETE /v1/orgs/<org>/issue-labels/<id>     remove one
//!
//! POST   /v1/orgs/<org>/profile-views         record the views of one's profile a page shows
//! POST   /v1/orgs/<org>/profile-views/viewers the leads among a page's viewers, with views
//! GET    /v1/orgs/<org>/profile-views         the leads who viewed one's profile (?since=)
//! POST   /v1/orgs/<org>/visits                record the LinkedIn pages one's account viewed
//! GET    /v1/orgs/<org>/me/visits             one's visits: counts, limits, levels, 30 days
//! GET    /v1/orgs/<org>/members/<user>/visits a member's visits             (admins)
//! GET    /v1/orgs/<org>/refs                  a page of its refs (?kind=&tag=&search=)
//! POST   /v1/orgs/<org>/refs                  save a post a page shows as a ref
//! POST   /v1/orgs/<org>/refs/add              save activities, links, texts and files as refs
//! GET    /v1/orgs/<org>/refs/<id>             one ref
//! GET    /v1/orgs/<org>/refs/<id>/page        a link's page, as text
//! PUT    /v1/orgs/<org>/refs/<id>             a file's title, address and source
//! PUT    /v1/orgs/<org>/refs/<id>/note        note a ref
//! PUT    /v1/orgs/<org>/refs/<id>/tags        tag a ref
//! DELETE /v1/orgs/<org>/refs/<id>             forget a ref
//!
//! GET    /v1/orgs/<org>/assets                a page of its library (?kind=&tag=&search=)
//! POST   /v1/orgs/<org>/assets                add a file (?name=), its bytes as the body
//! GET    /v1/orgs/<org>/assets/<id>           one asset
//! GET    /v1/orgs/<org>/assets/<id>/file      its bytes, a range of them with `Range`
//! GET    /v1/orgs/<org>/assets/<id>/link      a signed address of its bytes, needing no session
//! PUT   /v1/orgs/<org>/assets/<id>           rename it, write its alt text, tag it
//! DELETE /v1/orgs/<org>/assets/<id>           forget it
//! POST   /v1/orgs/<org>/assets/uploads        begin a file in parts, over 100 MB, up to 1 GB
//! PUT    /v1/orgs/<org>/assets/uploads/<id>/<n>  send its part n (?upload=), up to 50 MB
//! POST   /v1/orgs/<org>/assets/uploads/<id>   end it, adding the asset
//! DELETE /v1/orgs/<org>/assets/uploads/<id>   drop it (?upload=)
//!
//! GET    /v1/orgs/<org>/skills                all its skills, by name
//! POST   /v1/orgs/<org>/skills                add one (?name=&description=), zipped as the body
//! GET    /v1/orgs/<org>/skills/<id>           one skill
//! PUT    /v1/orgs/<org>/skills/<id>           turn it on or off          (its adder, or admins)
//! POST   /v1/orgs/<org>/skills/<id>/versions  save a new version         (its adder, or admins)
//! GET    /v1/orgs/<org>/skills/<id>/versions/<version>   that version's archive
//! DELETE /v1/orgs/<org>/skills/<id>           forget it                  (its adder, or admins)
//!
//! GET    /v1/orgs/<org>/publications          a page of its posts in Publora (?status=)
//! POST   /v1/orgs/<org>/publications          draft one
//! GET    /v1/orgs/<org>/publications/<id>     one, whole
//! PUT    /v1/orgs/<org>/publications/<id>     change one being written
//! DELETE /v1/orgs/<org>/publications/<id>     delete one
//! POST   /v1/orgs/<org>/publications/<id>/media       put a file of the library in it
//! DELETE /v1/orgs/<org>/publications/<id>/media/<id>  take a file off it
//! POST   /v1/orgs/<org>/publications/<id>/schedule    send it at a time, or another
//! POST   /v1/orgs/<org>/publications/<id>/publish     send it now
//! POST   /v1/orgs/<org>/publications/<id>/unschedule  back to a draft
//! GET    /v1/orgs/<org>/publications/<id>/metrics     how it did on each channel
//! GET    /v1/orgs/<org>/insights              what went out in a period says (?after=&before=)
//!
//! GET    /v1/orgs/<org>/conversations         one's channels and DMs (docs/chat.md)
//! GET    /v1/orgs/<org>/conversations/channels  the channels to browse
//! POST   /v1/orgs/<org>/conversations/channels  make a channel
//! POST   /v1/orgs/<org>/conversations/direct  open a DM, or find the one there is
//! GET    /v1/orgs/<org>/conversations/<id>    one                                (who sees it)
//! PUT    /v1/orgs/<org>/conversations/<id>    rename a channel, set its topic    (its members)
//! POST   /v1/orgs/<org>/conversations/<id>/archive  archive a channel  (its members, admins)
//! POST   /v1/orgs/<org>/conversations/<id>/join     join a public channel
//! POST   /v1/orgs/<org>/conversations/<id>/leave    leave a channel                (its members)
//! POST   /v1/orgs/<org>/conversations/<id>/members  add members to one             (its members)
//! GET    /v1/orgs/<org>/conversations/<id>/messages  a page of its messages, the newest first
//! POST   /v1/orgs/<org>/conversations/<id>/messages  write one, or a reply         (its members)
//! PUT    /v1/orgs/<org>/conversations/<id>/messages/<id>  edit one               (its author)
//! DELETE /v1/orgs/<org>/conversations/<id>/messages/<id>  delete one             (its author)
//! GET    /v1/orgs/<org>/conversations/<id>/threads/<id>   a thread, a page of its replies
//! POST   /v1/orgs/<org>/conversations/<id>/read     mark it read up to a message  (its members)
//! GET    /v1/orgs/<org>/conversations/unread  what one hasn't read: conversations, threads
//! POST   /v1/orgs/<org>/conversations/<id>/messages/<id>/reactions  give an emoji (its members)
//! DELETE /v1/orgs/<org>/conversations/<id>/messages/<id>/reactions  take one's back (?emoji=)
//! POST   /v1/orgs/<org>/conversations/<id>/files    upload a file's bytes (?name=) (its members)
//! GET    /v1/orgs/<org>/conversations/<id>/files/<id>  a file's bytes
//! PUT    /v1/orgs/<org>/conversations/<id>/threads/<id>/follow  follow a thread
//! DELETE /v1/orgs/<org>/conversations/<id>/threads/<id>/follow  stop following it
//! POST   /v1/orgs/<org>/conversations/<id>/threads/<id>/read    mark it read up to a reply
//!
//! GET    /v1/orgs/<org>/chats                 one's chats
//! POST   /v1/orgs/<org>/chats                 start one
//! GET    /v1/orgs/<org>/chats/<id>            one, with its messages             (its member)
//! DELETE /v1/orgs/<org>/chats/<id>            delete one                         (its member)
//! PUT    /v1/orgs/<org>/chats/<id>/session    the session a desktop answers it in (its member)
//! GET    /v1/orgs/<org>/chats/<id>/messages   what changed since (?after=&refresh=) (its member)
//! POST   /v1/orgs/<org>/chats/<id>/messages   add a message                      (its member)
//! POST   /v1/orgs/<org>/chats/<id>/tools      a tool call the agent made         (its member)
//! PUT    /v1/orgs/<org>/messages/<id>/tool    end a tool call                    (its member)
//! GET    /v1/orgs/<org>/images/<id>           an image sent with a message       (its member)
//! GET    /v1/orgs/<org>/message-files/<id>    a file sent with a message         (its member)
//! GET    /v1/orgs/<org>/knowledge             one's files and links
//! PUT    /v1/orgs/<org>/files                 upload a file
//! GET    /v1/orgs/<org>/files                 one, its bytes (?name=)
//! DELETE /v1/orgs/<org>/files                 forget one (?name=)
//! POST   /v1/orgs/<org>/links                 save a page linked to
//! GET    /v1/orgs/<org>/links/<id>/body       its saved page
//! DELETE /v1/orgs/<org>/links/<id>            forget one
//!
//! GET    /v1/orgs/<org>/settings              its settings, its secrets' hints
//! PUT    /v1/orgs/<org>/settings              change them                        (admins)
//! PUT    /v1/orgs/<org>/secrets/<name>        set a secret                       (admins)
//! DELETE /v1/orgs/<org>/secrets/<name>        clear one                          (admins)
//! GET    /v1/orgs/<org>/secrets/apify-token   the Apify token, for a collection
//! GET    /v1/orgs/<org>/me/settings           one's own settings in it
//! PUT    /v1/orgs/<org>/me/settings           change them
//!
//! GET    /v1/orgs/<org>/repositories          its GitHub repositories
//! POST   /v1/orgs/<org>/repositories          list one                           (admins)
//! PUT    /v1/orgs/<org>/repositories/<id>     say anew what one is               (admins)
//! DELETE /v1/orgs/<org>/repositories/<id>     take one off                       (admins)
//! GET    /v1/orgs/<org>/repositories/<id>/layers   its layers, in their order
//! PUT    /v1/orgs/<org>/repositories/<id>/layers   set them, the whole list         (admins)
//! GET    /v1/orgs/<org>/repositories/<id>/pulls/<number>/diffs   a PR's diffs, newest first
//! POST   /v1/orgs/<org>/repositories/<id>/pulls/<number>/diffs   start one, superseding
//! GET    /v1/orgs/<org>/diffs/<id>            one diff
//! GET    /v1/orgs/<org>/diffs/<id>/files      its snapshot of the changed files
//! POST   /v1/orgs/<org>/diffs/lease           the oldest of mine to build, with a lease
//! POST   /v1/orgs/<org>/diffs/<id>/lease      its heartbeat, under the lease
//! POST   /v1/orgs/<org>/diffs/<id>/answer     its groups, under the lease
//! POST   /v1/orgs/<org>/diffs/<id>/fail       why it couldn't be built, under the lease
//! GET    /v1/orgs/<org>/diffs/<id>/views      its files the member marked viewed
//! PUT    /v1/orgs/<org>/diffs/<id>/views      mark them viewed, or not
//! POST   /v1/orgs/<org>/github/graphql        ask GitHub a query with its token, only reading
//!
//! GET    /v1/orgs/<org>/strategy              its strategy
//! PUT    /v1/orgs/<org>/strategy              publish it, whole, dropping its draft (admins)
//! GET    /v1/orgs/<org>/strategy/versions     a page of its versions (?from=&limit=)
//! GET    /v1/orgs/<org>/strategy/draft        what is being edited of it, or null (admins)
//! PUT    /v1/orgs/<org>/strategy/draft        save that, whole                   (admins)
//! DELETE /v1/orgs/<org>/strategy/draft        drop it                            (admins)
//! GET    /v1/orgs/<org>/me/strategy           one's own strategy in it
//! PUT    /v1/orgs/<org>/me/strategy           publish it, whole, dropping its draft
//! GET    /v1/orgs/<org>/me/strategy/versions  a page of its versions (?from=&limit=)
//! GET    /v1/orgs/<org>/me/strategy/draft     what one is editing of it, or null
//! PUT    /v1/orgs/<org>/me/strategy/draft     save that, whole
//! DELETE /v1/orgs/<org>/me/strategy/draft     drop it
//! DELETE /v1/orgs/<org>/strategy/versions/<id>    delete an older version  (admins)
//! DELETE /v1/orgs/<org>/me/strategy/versions/<id> delete one of one's own older ones
//! GET    /v1/orgs/<org>/members/<id>/strategy another member's
//!
//! GET    /v1/orgs/<org>/analytics/engagement  one's own leads' (?since=)
//! GET    /v1/orgs/<org>/analytics/costs       its charges and returns by day (?since=&offset=)
//! GET    /v1/orgs/<org>/analytics/coverage    its runs and checks by tier (?since=)
//! GET    /v1/orgs/<org>/analytics/usage       its runs' spending and research (?since=)
//! POST   /v1/orgs/<org>/researches            record a research one ran
//!
//! POST   /v1/orgs/<org>/imports               start or resume one's import from a device
//! GET    /v1/orgs/<org>/imports/<id>          how far it got                    (its member)
//! POST   /v1/orgs/<org>/imports/<id>/rows     land a chunk of a table's rows    (its member)
//! POST   /v1/orgs/<org>/imports/<id>/check    which of a table's rows are missing (its member)
//! PUT    /v1/orgs/<org>/imports/<id>/settings fill what is not set yet          (its member)
//! POST   /v1/orgs/<org>/imports/<id>/finish   it is verified: done              (its member)
//! ```

use worker::Method;
use xsocial_core::changes::{Topic, topics_of};
use xsocial_core::tagging::Subject;

/// An action of the API, with the ids its path names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route<'a> {
    /// `GET /health`, outside `/v1` as it is no part of the API's versioned contract: what a
    /// release asks once it deployed (scripts/release.sh).
    Health,

    LookUpInvitation,
    CreateAccount,
    SignIn,
    PubloraEvents(&'a str),
    Sessions,
    SignOut,
    EndSession(&'a str),
    Me,
    ChangePassword,
    /// `PUT /v1/me`: the user's details, each one left out kept (accounts.rs, `update`).
    UpdateMe,
    /// `PUT /v1/me/picture`: the user's picture, its bytes (accounts.rs, `set_picture`).
    SetPicture,

    CreateOrg,
    Orgs,
    JoinOrg,
    Org(&'a str),
    Changes(&'a str),
    Members(&'a str),
    SetRole {
        org: &'a str,
        user: &'a str,
    },
    RemoveMember {
        org: &'a str,
        user: &'a str,
    },
    /// `GET /v1/orgs/<org>/members/<user>/picture` (pictures.rs, `get`).
    MemberPicture {
        org: &'a str,
        user: &'a str,
    },
    Invite(&'a str),
    Invitations(&'a str),
    Revoke {
        org: &'a str,
        invitation: &'a str,
    },

    /// The conversations the member is in (`GET …/conversations`), docs/chat.md.
    JoinedConversations(&'a str),
    /// The channels the member may browse (`GET …/conversations/channels`).
    BrowsableChannels(&'a str),
    /// Make a channel (`POST …/conversations/channels`).
    MakeChannel(&'a str),
    /// Open a DM, or find the one there is (`POST …/conversations/direct`).
    OpenDirect(&'a str),
    /// One conversation (`GET …/conversations/<conversation>`).
    Conversation {
        org: &'a str,
        conversation: &'a str,
    },
    /// Rename a channel, or set its topic (`PUT …/conversations/<conversation>`).
    UpdateChannel {
        org: &'a str,
        conversation: &'a str,
    },
    /// Archive a channel (`POST …/conversations/<conversation>/archive`).
    ArchiveChannel {
        org: &'a str,
        conversation: &'a str,
    },
    /// Join a public channel (`POST …/conversations/<conversation>/join`).
    JoinChannel {
        org: &'a str,
        conversation: &'a str,
    },
    /// Leave a channel (`POST …/conversations/<conversation>/leave`).
    LeaveChannel {
        org: &'a str,
        conversation: &'a str,
    },
    /// Add members to a channel (`POST …/conversations/<conversation>/members`).
    AddChannelMembers {
        org: &'a str,
        conversation: &'a str,
    },
    /// A page of a conversation's messages (`GET …/conversations/<conversation>/messages`).
    ConversationMessages {
        org: &'a str,
        conversation: &'a str,
    },
    /// Write a message, or a reply (`POST …/conversations/<conversation>/messages`).
    WriteMessage {
        org: &'a str,
        conversation: &'a str,
    },
    /// Edit one's message (`PUT …/conversations/<conversation>/messages/<message>`).
    EditMessage {
        org: &'a str,
        conversation: &'a str,
        message: &'a str,
    },
    /// Delete one's message (`DELETE …/conversations/<conversation>/messages/<message>`).
    DeleteMessage {
        org: &'a str,
        conversation: &'a str,
        message: &'a str,
    },
    /// A thread: its root and a page of its replies (`GET …/conversations/<c>/threads/<root>`).
    Thread {
        org: &'a str,
        conversation: &'a str,
        root: &'a str,
    },
    /// Mark a conversation read up to a message (`POST …/conversations/<conversation>/read`).
    MarkRead {
        org: &'a str,
        conversation: &'a str,
    },
    /// What the member hasn't read yet (`GET …/conversations/unread`).
    UnreadConversations(&'a str),
    /// Give an emoji to a message (`POST …/conversations/<c>/messages/<m>/reactions`).
    AddReaction {
        org: &'a str,
        conversation: &'a str,
        message: &'a str,
    },
    /// Take back one's emoji (`DELETE …/conversations/<c>/messages/<m>/reactions?emoji=`).
    RemoveReaction {
        org: &'a str,
        conversation: &'a str,
        message: &'a str,
    },
    /// Upload a file for a message to come (`POST …/conversations/<conversation>/files`).
    UploadConversationFile {
        org: &'a str,
        conversation: &'a str,
    },
    /// A file's bytes (`GET …/conversations/<conversation>/files/<file>`).
    ConversationFile {
        org: &'a str,
        conversation: &'a str,
        file: &'a str,
    },
    /// Follow a thread (`PUT …/conversations/<c>/threads/<root>/follow`).
    FollowThread {
        org: &'a str,
        conversation: &'a str,
        root: &'a str,
    },
    /// Stop following a thread (`DELETE …/conversations/<c>/threads/<root>/follow`).
    UnfollowThread {
        org: &'a str,
        conversation: &'a str,
        root: &'a str,
    },
    /// Mark a thread read up to a reply (`POST …/conversations/<c>/threads/<root>/read`).
    MarkThreadRead {
        org: &'a str,
        conversation: &'a str,
        root: &'a str,
    },

    Chats(&'a str),
    StartChat(&'a str),
    Chat {
        org: &'a str,
        chat: &'a str,
    },
    DeleteChat {
        org: &'a str,
        chat: &'a str,
    },
    ChatSession {
        org: &'a str,
        chat: &'a str,
    },
    AddMessage {
        org: &'a str,
        chat: &'a str,
    },
    /// What changed in a chat since a reader last read it (`GET …/chats/<id>/messages`).
    ChatMessages {
        org: &'a str,
        chat: &'a str,
    },
    CallTool {
        org: &'a str,
        chat: &'a str,
    },
    EndTool {
        org: &'a str,
        message: &'a str,
    },
    Image {
        org: &'a str,
        image: &'a str,
    },
    MessageFile {
        org: &'a str,
        file: &'a str,
    },
    Knowledge(&'a str),
    PutFile(&'a str),
    File(&'a str),
    RemoveFile(&'a str),
    SaveLink(&'a str),
    LinkBody {
        org: &'a str,
        link: &'a str,
    },
    RemoveLink {
        org: &'a str,
        link: &'a str,
    },

    Leads(&'a str),
    AllLeads(&'a str),
    AddLeads(&'a str),
    FindLead(&'a str),
    RemoveLeads(&'a str),
    ArchiveLeads(&'a str),
    UnarchiveLeads(&'a str),
    AssignLeads(&'a str),
    Lead {
        org: &'a str,
        lead: &'a str,
    },
    Notes {
        org: &'a str,
        lead: &'a str,
    },
    AddNote {
        org: &'a str,
        lead: &'a str,
    },
    UpdateNote {
        org: &'a str,
        note: &'a str,
    },
    RemoveNote {
        org: &'a str,
        note: &'a str,
    },

    Companies(&'a str),
    AddCompany(&'a str),
    FindCompany(&'a str),
    Company {
        org: &'a str,
        company: &'a str,
    },
    RemoveCompany {
        org: &'a str,
        company: &'a str,
    },
    LookUpCompany {
        org: &'a str,
        company: &'a str,
    },
    CompanyRaw {
        org: &'a str,
        company: &'a str,
    },
    AssignCompany {
        org: &'a str,
        company: &'a str,
    },
    CompanyLeads {
        org: &'a str,
        company: &'a str,
    },
    LinkLeads {
        org: &'a str,
        company: &'a str,
    },
    UnlinkLeads {
        org: &'a str,
        company: &'a str,
    },
    LeadCompanies {
        org: &'a str,
        lead: &'a str,
    },
    SubjectTags {
        org: &'a str,
        subject: Subject,
    },
    AddSubjectTag {
        org: &'a str,
        subject: Subject,
    },
    UpdateSubjectTag {
        org: &'a str,
        subject: Subject,
        tag: &'a str,
    },
    RemoveSubjectTag {
        org: &'a str,
        subject: Subject,
        tag: &'a str,
    },
    TagLead {
        org: &'a str,
        lead: &'a str,
    },
    TagCompany {
        org: &'a str,
        company: &'a str,
    },
    /// Changes the tags of many leads or companies at once.
    Retag {
        org: &'a str,
        subject: Subject,
    },
    Blacklist(&'a str),
    AddToBlacklist(&'a str),
    RemoveFromBlacklist(&'a str),
    Tags(&'a str),
    AddTag(&'a str),
    RankTags(&'a str),
    UpdateTag {
        org: &'a str,
        tag: &'a str,
    },
    RemoveTag {
        org: &'a str,
        tag: &'a str,
    },

    Runs(&'a str),
    StartRun(&'a str),
    /// The leads a run may check (`GET …/runs/candidates`).
    LeadsToCheck(&'a str),
    Run {
        org: &'a str,
        run: &'a str,
    },
    FinishRun {
        org: &'a str,
        run: &'a str,
    },
    HoldRun {
        org: &'a str,
        run: &'a str,
    },
    Scrapes {
        org: &'a str,
        run: &'a str,
    },
    StartScrape {
        org: &'a str,
        run: &'a str,
    },
    OnApify {
        org: &'a str,
        scrape: &'a str,
    },
    FailScrape {
        org: &'a str,
        scrape: &'a str,
    },
    ScrapeResults {
        org: &'a str,
        scrape: &'a str,
    },
    LeadActivities {
        org: &'a str,
        lead: &'a str,
    },
    /// What checking one lead cost, ever (`GET …/leads/<lead>/cost`).
    LeadCost {
        org: &'a str,
        lead: &'a str,
    },

    LeaseProposal(&'a str),
    Proposal {
        org: &'a str,
        proposal: &'a str,
    },
    AnswerProposal {
        org: &'a str,
        proposal: &'a str,
    },
    FailProposal {
        org: &'a str,
        proposal: &'a str,
    },
    RetryProposal {
        org: &'a str,
        proposal: &'a str,
    },
    CancelProposals(&'a str),
    ReviseProposal {
        org: &'a str,
        proposal: &'a str,
    },
    SuggestProposal {
        org: &'a str,
        proposal: &'a str,
    },
    Transcript {
        org: &'a str,
        proposal: &'a str,
    },
    Proposals(&'a str),
    ProposalCount(&'a str),

    Review(&'a str),
    ReviewCounts(&'a str),
    ReviewCards(&'a str),
    Feed(&'a str),
    FeedCounts(&'a str),
    Activity {
        org: &'a str,
        activity: &'a str,
    },
    Cards(&'a str),
    SetImportance {
        org: &'a str,
        activity: &'a str,
    },
    SetTags {
        org: &'a str,
        activity: &'a str,
    },
    Raw {
        org: &'a str,
        activity: &'a str,
    },
    Settle {
        org: &'a str,
        activity: &'a str,
    },
    SettleMany(&'a str),
    SnoozeMany(&'a str),
    Snooze {
        org: &'a str,
        activity: &'a str,
    },
    Wake {
        org: &'a str,
        activity: &'a str,
    },
    ArchiveActivity {
        org: &'a str,
        activity: &'a str,
    },
    UnarchiveActivity {
        org: &'a str,
        activity: &'a str,
    },
    RemoveActivity {
        org: &'a str,
        activity: &'a str,
    },

    Engagements {
        org: &'a str,
        activity: &'a str,
    },
    RecordEngagement {
        org: &'a str,
        activity: &'a str,
    },
    Responses {
        org: &'a str,
        activity: &'a str,
    },
    Engaged(&'a str),
    EngagedComments(&'a str),
    DeleteEngagement {
        org: &'a str,
        engagement: &'a str,
    },
    Respond(&'a str),
    ShownReplies(&'a str),
    Past {
        org: &'a str,
        lead: &'a str,
    },

    ScheduleEngagement {
        org: &'a str,
        activity: &'a str,
    },
    ActivitySchedules {
        org: &'a str,
        activity: &'a str,
    },
    Schedules(&'a str),
    ScheduleCount(&'a str),
    RetrySchedule {
        org: &'a str,
        schedule: &'a str,
    },
    CancelSchedule {
        org: &'a str,
        schedule: &'a str,
    },
    CancelSchedules(&'a str),
    PubloraConnections(&'a str),
    PubloraKeys(&'a str),
    AddPubloraKey(&'a str),
    UpdatePubloraKey {
        org: &'a str,
        key: &'a str,
    },
    DeletePubloraKey {
        org: &'a str,
        key: &'a str,
    },
    SyncPubloraKey {
        org: &'a str,
        key: &'a str,
    },
    PubloraAccounts(&'a str),
    SetPubloraAccountOwner {
        org: &'a str,
        account: &'a str,
    },

    Channels(&'a str),
    ChannelStats {
        org: &'a str,
        channel: &'a str,
    },
    SetChannelOwner {
        org: &'a str,
        channel: &'a str,
    },
    ContentTags(&'a str),
    AddContentTag(&'a str),
    RenameContentTag {
        org: &'a str,
        tag: &'a str,
    },
    RemoveContentTag {
        org: &'a str,
        tag: &'a str,
    },
    IdeaGroups(&'a str),
    AddIdeaGroup(&'a str),
    OrderIdeaGroups(&'a str),
    RenameIdeaGroup {
        org: &'a str,
        group: &'a str,
    },
    RemoveIdeaGroup {
        org: &'a str,
        group: &'a str,
    },
    Ideas(&'a str),
    AddIdea(&'a str),
    Idea {
        org: &'a str,
        idea: &'a str,
    },
    UpdateIdea {
        org: &'a str,
        idea: &'a str,
    },
    PlaceIdea {
        org: &'a str,
        idea: &'a str,
    },
    RemoveIdea {
        org: &'a str,
        idea: &'a str,
    },
    IdeaComments {
        org: &'a str,
        idea: &'a str,
    },
    AddIdeaComment {
        org: &'a str,
        idea: &'a str,
    },
    EditIdeaComment {
        org: &'a str,
        comment: &'a str,
    },
    RemoveIdeaComment {
        org: &'a str,
        comment: &'a str,
    },

    Issues(&'a str),
    AddIssue(&'a str),
    /// `issue` is its id or its number, as the path names it.
    Issue {
        org: &'a str,
        issue: &'a str,
    },
    UpdateIssue {
        org: &'a str,
        issue: &'a str,
    },
    RemoveIssue {
        org: &'a str,
        issue: &'a str,
    },
    IssueComments {
        org: &'a str,
        issue: &'a str,
    },
    AddIssueComment {
        org: &'a str,
        issue: &'a str,
    },
    EditIssueComment {
        org: &'a str,
        comment: &'a str,
    },
    RemoveIssueComment {
        org: &'a str,
        comment: &'a str,
    },
    IssuePulls {
        org: &'a str,
        issue: &'a str,
    },
    LinkPull {
        org: &'a str,
        issue: &'a str,
    },
    /// The PR `number` of the org's repository `repository` (its id).
    UnlinkPull {
        org: &'a str,
        issue: &'a str,
        repository: &'a str,
        number: &'a str,
    },
    Pulls(&'a str),
    Projects(&'a str),
    AddProject(&'a str),
    Project {
        org: &'a str,
        project: &'a str,
    },
    UpdateProject {
        org: &'a str,
        project: &'a str,
    },
    RemoveProject {
        org: &'a str,
        project: &'a str,
    },
    IssueLabels(&'a str),
    AddIssueLabel(&'a str),
    RenameIssueLabel {
        org: &'a str,
        label: &'a str,
    },
    RemoveIssueLabel {
        org: &'a str,
        label: &'a str,
    },

    RecordViews(&'a str),
    Viewers(&'a str),
    Views(&'a str),
    /// `POST /v1/orgs/<org>/visits`: the extension records the pages the user's account viewed.
    RecordVisits(&'a str),
    /// `GET /v1/orgs/<org>/me/visits`: the user's own visits.
    MyVisits(&'a str),
    /// `GET /v1/orgs/<org>/members/<user>/visits`: an admin reads a member's visits.
    MemberVisits {
        org: &'a str,
        user: &'a str,
    },
    Refs(&'a str),
    SaveRef(&'a str),
    AddRefs(&'a str),
    Ref {
        org: &'a str,
        saved: &'a str,
    },
    RefPage {
        org: &'a str,
        saved: &'a str,
    },
    ChangeRef {
        org: &'a str,
        saved: &'a str,
    },
    NoteRef {
        org: &'a str,
        saved: &'a str,
    },
    TagRef {
        org: &'a str,
        saved: &'a str,
    },
    RemoveRef {
        org: &'a str,
        saved: &'a str,
    },
    Assets(&'a str),
    AddAsset(&'a str),
    Asset {
        org: &'a str,
        asset: &'a str,
    },
    AssetFile {
        org: &'a str,
        asset: &'a str,
    },
    AssetLink {
        org: &'a str,
        asset: &'a str,
    },
    UpdateAsset {
        org: &'a str,
        asset: &'a str,
    },
    RemoveAsset {
        org: &'a str,
        asset: &'a str,
    },
    StartUpload(&'a str),
    UploadPart {
        org: &'a str,
        asset: &'a str,
        /// Its number, from 1, as the path gives it: "2".
        part: &'a str,
    },
    EndUpload {
        org: &'a str,
        asset: &'a str,
    },
    AbortUpload {
        org: &'a str,
        asset: &'a str,
    },
    Skills(&'a str),
    AddSkill(&'a str),
    Skill {
        org: &'a str,
        skill: &'a str,
    },
    UpdateSkill {
        org: &'a str,
        skill: &'a str,
    },
    SaveSkill {
        org: &'a str,
        skill: &'a str,
    },
    SkillArchive {
        org: &'a str,
        skill: &'a str,
        version: &'a str,
    },
    RemoveSkill {
        org: &'a str,
        skill: &'a str,
    },
    Publications(&'a str),
    DraftPublication(&'a str),
    Publication {
        org: &'a str,
        publication: &'a str,
    },
    ChangePublication {
        org: &'a str,
        publication: &'a str,
    },
    RemovePublication {
        org: &'a str,
        publication: &'a str,
    },
    AddMedium {
        org: &'a str,
        publication: &'a str,
    },
    RemoveMedium {
        org: &'a str,
        publication: &'a str,
        medium: &'a str,
    },
    SchedulePublication {
        org: &'a str,
        publication: &'a str,
    },
    PublishPublication {
        org: &'a str,
        publication: &'a str,
    },
    UnschedulePublication {
        org: &'a str,
        publication: &'a str,
    },
    PublicationMetrics {
        org: &'a str,
        publication: &'a str,
    },
    Insights(&'a str),

    OrgSettings(&'a str),
    SetOrgSettings(&'a str),
    SetSecret {
        org: &'a str,
        secret: &'a str,
    },
    ClearSecret {
        org: &'a str,
        secret: &'a str,
    },
    RevealSecret {
        org: &'a str,
        secret: &'a str,
    },
    MemberSettings(&'a str),
    SetMemberSettings(&'a str),

    Repositories(&'a str),
    AddRepository(&'a str),
    UpdateRepository {
        org: &'a str,
        repository: &'a str,
    },
    RemoveRepository {
        org: &'a str,
        repository: &'a str,
    },
    RepositoryLayers {
        org: &'a str,
        repository: &'a str,
    },
    SetRepositoryLayers {
        org: &'a str,
        repository: &'a str,
    },
    /// The PR `number` of the org's repository `repository` (its id).
    PullDiffs {
        org: &'a str,
        repository: &'a str,
        number: &'a str,
    },
    StartDiff {
        org: &'a str,
        repository: &'a str,
        number: &'a str,
    },
    Diff {
        org: &'a str,
        diff: &'a str,
    },
    DiffFiles {
        org: &'a str,
        diff: &'a str,
    },
    /// Building a diff, by a desktop of the member who started it: its lease, its heartbeat, its
    /// answer, or why it failed.
    LeaseDiff(&'a str),
    RenewDiff {
        org: &'a str,
        diff: &'a str,
    },
    AnswerDiff {
        org: &'a str,
        diff: &'a str,
    },
    FailDiff {
        org: &'a str,
        diff: &'a str,
    },
    /// The diff's files the member marked viewed, and marking them.
    DiffViews {
        org: &'a str,
        diff: &'a str,
    },
    MarkDiffViews {
        org: &'a str,
        diff: &'a str,
    },
    /// A repository's file at a commit (`?path=…&ref=<sha>`): a PR's SVG before and after.
    RepositoryContent {
        org: &'a str,
        repository: &'a str,
    },
    /// A pull request's files as GitHub lists them now, before any diff.
    PullFiles {
        org: &'a str,
        repository: &'a str,
        number: &'a str,
    },
    /// A pull request's annotations on its lines, and making one; one annotation, its comment,
    /// resolving it, removing it and replying under it; one reply.
    PullAnnotations {
        org: &'a str,
        repository: &'a str,
        number: &'a str,
    },
    AddAnnotation {
        org: &'a str,
        repository: &'a str,
        number: &'a str,
    },
    EditAnnotation {
        org: &'a str,
        annotation: &'a str,
    },
    ResolveAnnotation {
        org: &'a str,
        annotation: &'a str,
    },
    RemoveAnnotation {
        org: &'a str,
        annotation: &'a str,
    },
    ReplyToAnnotation {
        org: &'a str,
        annotation: &'a str,
    },
    EditAnnotationReply {
        org: &'a str,
        reply: &'a str,
    },
    RemoveAnnotationReply {
        org: &'a str,
        reply: &'a str,
    },
    QueryGithub(&'a str),

    OrgStrategy(&'a str),
    SetOrgStrategy(&'a str),
    OrgStrategyVersions(&'a str),
    OrgStrategyDraft(&'a str),
    SetOrgStrategyDraft(&'a str),
    DiscardOrgStrategyDraft(&'a str),
    OwnStrategy(&'a str),
    SetOwnStrategy(&'a str),
    OwnStrategyVersions(&'a str),
    OwnStrategyDraft(&'a str),
    SetOwnStrategyDraft(&'a str),
    DiscardOwnStrategyDraft(&'a str),
    DeleteOrgStrategyVersion {
        org: &'a str,
        version: &'a str,
    },
    DeleteOwnStrategyVersion {
        org: &'a str,
        version: &'a str,
    },
    MemberStrategy {
        org: &'a str,
        member: &'a str,
    },

    Analytics {
        org: &'a str,
        view: View,
    },
    Research(&'a str),

    StartImport(&'a str),
    Import {
        org: &'a str,
        import: &'a str,
    },
    ImportRows {
        org: &'a str,
        import: &'a str,
    },
    CheckImport {
        org: &'a str,
        import: &'a str,
    },
    ImportSettings {
        org: &'a str,
        import: &'a str,
    },
    FinishImport {
        org: &'a str,
        import: &'a str,
    },
}

/// Which facts an analytics route serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Engagement,
    Costs,
    Coverage,
    Usage,
}

/// Where a request goes: an action, or why none.
#[derive(Debug, PartialEq, Eq)]
pub enum Routed<'a> {
    To(Route<'a>),
    /// The path exists, but not with this method: `GET /v1/accounts` → 405.
    MethodNotAllowed,
    /// No such path: `GET /v1/nope`, or `/v1/me/` with its trailing slash → 404.
    NotFound,
}

/// Where `method` on `path` goes. `DELETE /v1/sessions/0d6b…` →
/// `To(EndSession("0d6b…"))`; `PUT /v1/sessions` → `MethodNotAllowed`.
pub fn route<'a>(method: &Method, path: &'a str) -> Routed<'a> {
    // "/v1/sessions/current" → ["v1", "sessions", "current"]. An empty segment (a doubled or
    // trailing slash) is no id, so it matches no route.
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Routed::NotFound;
    }

    let to = |routes: &[(Method, Route<'a>)]| -> Routed<'a> { pick(method, routes) };
    match segments.as_slice() {
        ["health"] => to(&[(Method::Get, Route::Health)]),
        ["v1", "invitations", "lookup"] => to(&[(Method::Post, Route::LookUpInvitation)]),
        ["v1", "accounts"] => to(&[(Method::Post, Route::CreateAccount)]),
        ["v1", "publora", org, "events"] => to(&[(Method::Post, Route::PubloraEvents(org))]),
        ["v1", "sessions"] => to(&[
            (Method::Post, Route::SignIn),
            (Method::Get, Route::Sessions),
        ]),
        ["v1", "sessions", "current"] => to(&[(Method::Delete, Route::SignOut)]),
        ["v1", "sessions", id] => to(&[(Method::Delete, Route::EndSession(id))]),
        ["v1", "me"] => to(&[(Method::Get, Route::Me), (Method::Put, Route::UpdateMe)]),
        ["v1", "me", "password"] => to(&[(Method::Put, Route::ChangePassword)]),
        ["v1", "me", "picture"] => to(&[(Method::Put, Route::SetPicture)]),

        ["v1", "orgs"] => to(&[(Method::Post, Route::CreateOrg), (Method::Get, Route::Orgs)]),
        ["v1", "invitations", "accept"] => to(&[(Method::Post, Route::JoinOrg)]),
        ["v1", "orgs", org] => to(&[(Method::Get, Route::Org(org))]),
        ["v1", "orgs", org, "changes"] => to(&[(Method::Get, Route::Changes(org))]),
        ["v1", "orgs", org, "members"] => to(&[(Method::Get, Route::Members(org))]),
        ["v1", "orgs", org, "members", user] => to(&[
            (Method::Put, Route::SetRole { org, user }),
            (Method::Delete, Route::RemoveMember { org, user }),
        ]),
        ["v1", "orgs", org, "members", user, "picture"] => {
            to(&[(Method::Get, Route::MemberPicture { org, user })])
        }
        ["v1", "orgs", org, "invitations"] => to(&[
            (Method::Post, Route::Invite(org)),
            (Method::Get, Route::Invitations(org)),
        ]),
        ["v1", "orgs", org, "invitations", invitation] => {
            to(&[(Method::Delete, Route::Revoke { org, invitation })])
        }

        ["v1", "orgs", org, "conversations"] => {
            to(&[(Method::Get, Route::JoinedConversations(org))])
        }
        ["v1", "orgs", org, "conversations", "channels"] => to(&[
            (Method::Get, Route::BrowsableChannels(org)),
            (Method::Post, Route::MakeChannel(org)),
        ]),
        ["v1", "orgs", org, "conversations", "direct"] => {
            to(&[(Method::Post, Route::OpenDirect(org))])
        }
        ["v1", "orgs", org, "conversations", "unread"] => {
            to(&[(Method::Get, Route::UnreadConversations(org))])
        }
        [
            "v1",
            "orgs",
            org,
            "conversations",
            conversation,
            "messages",
            message,
            "reactions",
        ] => to(&[
            (
                Method::Post,
                Route::AddReaction {
                    org,
                    conversation,
                    message,
                },
            ),
            (
                Method::Delete,
                Route::RemoveReaction {
                    org,
                    conversation,
                    message,
                },
            ),
        ]),
        ["v1", "orgs", org, "conversations", conversation, "files"] => to(&[(
            Method::Post,
            Route::UploadConversationFile { org, conversation },
        )]),
        [
            "v1",
            "orgs",
            org,
            "conversations",
            conversation,
            "files",
            file,
        ] => to(&[(
            Method::Get,
            Route::ConversationFile {
                org,
                conversation,
                file,
            },
        )]),
        [
            "v1",
            "orgs",
            org,
            "conversations",
            conversation,
            "threads",
            root,
            "follow",
        ] => to(&[
            (
                Method::Put,
                Route::FollowThread {
                    org,
                    conversation,
                    root,
                },
            ),
            (
                Method::Delete,
                Route::UnfollowThread {
                    org,
                    conversation,
                    root,
                },
            ),
        ]),
        [
            "v1",
            "orgs",
            org,
            "conversations",
            conversation,
            "threads",
            root,
            "read",
        ] => to(&[(
            Method::Post,
            Route::MarkThreadRead {
                org,
                conversation,
                root,
            },
        )]),
        ["v1", "orgs", org, "conversations", conversation] => to(&[
            (Method::Get, Route::Conversation { org, conversation }),
            (Method::Put, Route::UpdateChannel { org, conversation }),
        ]),
        ["v1", "orgs", org, "conversations", conversation, "archive"] => {
            to(&[(Method::Post, Route::ArchiveChannel { org, conversation })])
        }
        ["v1", "orgs", org, "conversations", conversation, "join"] => {
            to(&[(Method::Post, Route::JoinChannel { org, conversation })])
        }
        ["v1", "orgs", org, "conversations", conversation, "leave"] => {
            to(&[(Method::Post, Route::LeaveChannel { org, conversation })])
        }
        ["v1", "orgs", org, "conversations", conversation, "members"] => {
            to(&[(Method::Post, Route::AddChannelMembers { org, conversation })])
        }
        ["v1", "orgs", org, "conversations", conversation, "messages"] => to(&[
            (
                Method::Get,
                Route::ConversationMessages { org, conversation },
            ),
            (Method::Post, Route::WriteMessage { org, conversation }),
        ]),
        [
            "v1",
            "orgs",
            org,
            "conversations",
            conversation,
            "messages",
            message,
        ] => to(&[
            (
                Method::Put,
                Route::EditMessage {
                    org,
                    conversation,
                    message,
                },
            ),
            (
                Method::Delete,
                Route::DeleteMessage {
                    org,
                    conversation,
                    message,
                },
            ),
        ]),
        [
            "v1",
            "orgs",
            org,
            "conversations",
            conversation,
            "threads",
            root,
        ] => to(&[(
            Method::Get,
            Route::Thread {
                org,
                conversation,
                root,
            },
        )]),
        ["v1", "orgs", org, "conversations", conversation, "read"] => {
            to(&[(Method::Post, Route::MarkRead { org, conversation })])
        }

        ["v1", "orgs", org, "chats"] => to(&[
            (Method::Get, Route::Chats(org)),
            (Method::Post, Route::StartChat(org)),
        ]),
        ["v1", "orgs", org, "chats", chat] => to(&[
            (Method::Get, Route::Chat { org, chat }),
            (Method::Delete, Route::DeleteChat { org, chat }),
        ]),
        ["v1", "orgs", org, "chats", chat, "session"] => {
            to(&[(Method::Put, Route::ChatSession { org, chat })])
        }
        ["v1", "orgs", org, "chats", chat, "messages"] => to(&[
            (Method::Get, Route::ChatMessages { org, chat }),
            (Method::Post, Route::AddMessage { org, chat }),
        ]),
        ["v1", "orgs", org, "chats", chat, "tools"] => {
            to(&[(Method::Post, Route::CallTool { org, chat })])
        }
        ["v1", "orgs", org, "messages", message, "tool"] => {
            to(&[(Method::Put, Route::EndTool { org, message })])
        }
        ["v1", "orgs", org, "images", image] => to(&[(Method::Get, Route::Image { org, image })]),
        ["v1", "orgs", org, "message-files", file] => {
            to(&[(Method::Get, Route::MessageFile { org, file })])
        }
        ["v1", "orgs", org, "knowledge"] => to(&[(Method::Get, Route::Knowledge(org))]),
        ["v1", "orgs", org, "files"] => to(&[
            (Method::Put, Route::PutFile(org)),
            (Method::Get, Route::File(org)),
            (Method::Delete, Route::RemoveFile(org)),
        ]),
        ["v1", "orgs", org, "links"] => to(&[(Method::Post, Route::SaveLink(org))]),
        ["v1", "orgs", org, "links", link, "body"] => {
            to(&[(Method::Get, Route::LinkBody { org, link })])
        }
        ["v1", "orgs", org, "links", link] => {
            to(&[(Method::Delete, Route::RemoveLink { org, link })])
        }
        ["v1", "orgs", org, "leads"] => to(&[
            (Method::Get, Route::Leads(org)),
            (Method::Post, Route::AddLeads(org)),
        ]),
        // Before `leads/<id>`: no lead's id is "find", "remove", "archive", "unarchive", "owner",
        // "all" or "tags".
        ["v1", "orgs", org, "leads", "find"] => to(&[(Method::Get, Route::FindLead(org))]),
        ["v1", "orgs", org, "leads", "remove"] => to(&[(Method::Post, Route::RemoveLeads(org))]),
        ["v1", "orgs", org, "leads", "archive"] => to(&[(Method::Post, Route::ArchiveLeads(org))]),
        ["v1", "orgs", org, "leads", "unarchive"] => {
            to(&[(Method::Post, Route::UnarchiveLeads(org))])
        }
        ["v1", "orgs", org, "leads", "owner"] => to(&[(Method::Put, Route::AssignLeads(org))]),
        ["v1", "orgs", org, "leads", "all"] => to(&[(Method::Get, Route::AllLeads(org))]),
        ["v1", "orgs", org, "leads", "tags"] => to(&[(
            Method::Post,
            Route::Retag {
                org,
                subject: Subject::Lead,
            },
        )]),
        ["v1", "orgs", org, "leads", lead] => to(&[(Method::Get, Route::Lead { org, lead })]),
        ["v1", "orgs", org, "leads", lead, "notes"] => to(&[
            (Method::Get, Route::Notes { org, lead }),
            (Method::Post, Route::AddNote { org, lead }),
        ]),
        ["v1", "orgs", org, "leads", lead, "companies"] => {
            to(&[(Method::Get, Route::LeadCompanies { org, lead })])
        }
        ["v1", "orgs", org, "companies"] => to(&[
            (Method::Get, Route::Companies(org)),
            (Method::Post, Route::AddCompany(org)),
        ]),
        // Before `companies/<id>`: no company's id is "find" or "tags".
        ["v1", "orgs", org, "companies", "find"] => to(&[(Method::Get, Route::FindCompany(org))]),
        ["v1", "orgs", org, "companies", "tags"] => to(&[(
            Method::Post,
            Route::Retag {
                org,
                subject: Subject::Company,
            },
        )]),
        ["v1", "orgs", org, "companies", company] => to(&[
            (Method::Get, Route::Company { org, company }),
            (Method::Delete, Route::RemoveCompany { org, company }),
        ]),
        ["v1", "orgs", org, "companies", company, "details"] => {
            to(&[(Method::Put, Route::LookUpCompany { org, company })])
        }
        ["v1", "orgs", org, "companies", company, "raw"] => {
            to(&[(Method::Get, Route::CompanyRaw { org, company })])
        }
        ["v1", "orgs", org, "companies", company, "assignee"] => {
            to(&[(Method::Put, Route::AssignCompany { org, company })])
        }
        ["v1", "orgs", org, "companies", company, "leads"] => to(&[
            (Method::Get, Route::CompanyLeads { org, company }),
            (Method::Post, Route::LinkLeads { org, company }),
        ]),
        ["v1", "orgs", org, "companies", company, "leads", "remove"] => {
            to(&[(Method::Post, Route::UnlinkLeads { org, company })])
        }
        ["v1", "orgs", org, "leads", lead, "tags"] => {
            to(&[(Method::Put, Route::TagLead { org, lead })])
        }
        ["v1", "orgs", org, "companies", company, "tags"] => {
            to(&[(Method::Put, Route::TagCompany { org, company })])
        }
        // "lead-tags" → the lead tags, "company-tags" → the company tags.
        ["v1", "orgs", org, set @ ("lead-tags" | "company-tags")] => {
            let subject = subject_of(set);
            to(&[
                (Method::Get, Route::SubjectTags { org, subject }),
                (Method::Post, Route::AddSubjectTag { org, subject }),
            ])
        }
        ["v1", "orgs", org, set @ ("lead-tags" | "company-tags"), tag] => {
            let subject = subject_of(set);
            to(&[
                (Method::Put, Route::UpdateSubjectTag { org, subject, tag }),
                (
                    Method::Delete,
                    Route::RemoveSubjectTag { org, subject, tag },
                ),
            ])
        }
        ["v1", "orgs", org, "notes", note] => to(&[
            (Method::Put, Route::UpdateNote { org, note }),
            (Method::Delete, Route::RemoveNote { org, note }),
        ]),
        ["v1", "orgs", org, "blacklist"] => to(&[
            (Method::Get, Route::Blacklist(org)),
            (Method::Post, Route::AddToBlacklist(org)),
            (Method::Delete, Route::RemoveFromBlacklist(org)),
        ]),
        ["v1", "orgs", org, "tags"] => to(&[
            (Method::Get, Route::Tags(org)),
            (Method::Post, Route::AddTag(org)),
        ]),
        // Before `tags/<id>`: no tag's id is "priority".
        ["v1", "orgs", org, "tags", "priority"] => to(&[(Method::Put, Route::RankTags(org))]),
        ["v1", "orgs", org, "tags", tag] => to(&[
            (Method::Put, Route::UpdateTag { org, tag }),
            (Method::Delete, Route::RemoveTag { org, tag }),
        ]),
        ["v1", "orgs", org, "leads", lead, "activities"] => {
            to(&[(Method::Get, Route::LeadActivities { org, lead })])
        }
        ["v1", "orgs", org, "leads", lead, "cost"] => {
            to(&[(Method::Get, Route::LeadCost { org, lead })])
        }

        ["v1", "orgs", org, "runs"] => to(&[
            (Method::Get, Route::Runs(org)),
            (Method::Post, Route::StartRun(org)),
        ]),
        // Before `runs/<id>`: no run's id is "candidates".
        ["v1", "orgs", org, "runs", "candidates"] => to(&[(Method::Get, Route::LeadsToCheck(org))]),
        ["v1", "orgs", org, "runs", run] => to(&[(Method::Get, Route::Run { org, run })]),
        ["v1", "orgs", org, "runs", run, "finish"] => {
            to(&[(Method::Post, Route::FinishRun { org, run })])
        }
        ["v1", "orgs", org, "runs", run, "lease"] => {
            to(&[(Method::Post, Route::HoldRun { org, run })])
        }
        ["v1", "orgs", org, "runs", run, "scrapes"] => to(&[
            (Method::Get, Route::Scrapes { org, run }),
            (Method::Post, Route::StartScrape { org, run }),
        ]),
        ["v1", "orgs", org, "scrapes", scrape, "apify"] => {
            to(&[(Method::Post, Route::OnApify { org, scrape })])
        }
        ["v1", "orgs", org, "scrapes", scrape, "fail"] => {
            to(&[(Method::Post, Route::FailScrape { org, scrape })])
        }
        ["v1", "orgs", org, "scrapes", scrape, "results"] => {
            to(&[(Method::Post, Route::ScrapeResults { org, scrape })])
        }

        ["v1", "orgs", org, "proposals"] => to(&[(Method::Get, Route::Proposals(org))]),
        // Before `proposals/<id>`: no proposal's id is "lease", "count" or "cancel".
        ["v1", "orgs", org, "proposals", "lease"] => {
            to(&[(Method::Post, Route::LeaseProposal(org))])
        }
        ["v1", "orgs", org, "proposals", "cancel"] => {
            to(&[(Method::Post, Route::CancelProposals(org))])
        }
        ["v1", "orgs", org, "proposals", "count"] => {
            to(&[(Method::Get, Route::ProposalCount(org))])
        }
        ["v1", "orgs", org, "proposals", proposal] => {
            to(&[(Method::Get, Route::Proposal { org, proposal })])
        }
        ["v1", "orgs", org, "proposals", proposal, "answer"] => {
            to(&[(Method::Post, Route::AnswerProposal { org, proposal })])
        }
        ["v1", "orgs", org, "proposals", proposal, "fail"] => {
            to(&[(Method::Post, Route::FailProposal { org, proposal })])
        }
        ["v1", "orgs", org, "proposals", proposal, "retry"] => {
            to(&[(Method::Post, Route::RetryProposal { org, proposal })])
        }
        ["v1", "orgs", org, "proposals", proposal, "choices"] => {
            to(&[(Method::Put, Route::ReviseProposal { org, proposal })])
        }
        ["v1", "orgs", org, "proposals", proposal, "suggestion"] => {
            to(&[(Method::Put, Route::SuggestProposal { org, proposal })])
        }
        ["v1", "orgs", org, "proposals", proposal, "transcript"] => {
            to(&[(Method::Get, Route::Transcript { org, proposal })])
        }

        ["v1", "orgs", org, "review"] => to(&[(Method::Get, Route::Review(org))]),
        ["v1", "orgs", org, "review", "counts"] => to(&[(Method::Get, Route::ReviewCounts(org))]),
        ["v1", "orgs", org, "review", "cards"] => to(&[(Method::Get, Route::ReviewCards(org))]),
        ["v1", "orgs", org, "feed"] => to(&[(Method::Get, Route::Feed(org))]),
        ["v1", "orgs", org, "feed", "counts"] => to(&[(Method::Get, Route::FeedCounts(org))]),
        ["v1", "orgs", org, "activities", "cards"] => to(&[(Method::Post, Route::Cards(org))]),
        ["v1", "orgs", org, "activities", "settle"] => {
            to(&[(Method::Post, Route::SettleMany(org))])
        }
        ["v1", "orgs", org, "activities", "snooze"] => {
            to(&[(Method::Post, Route::SnoozeMany(org))])
        }
        ["v1", "orgs", org, "activities", activity, "importance"] => {
            to(&[(Method::Put, Route::SetImportance { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "tags"] => {
            to(&[(Method::Put, Route::SetTags { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "raw"] => {
            to(&[(Method::Get, Route::Raw { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity] => {
            to(&[(Method::Get, Route::Activity { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "settle"] => {
            to(&[(Method::Post, Route::Settle { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "snooze"] => {
            to(&[(Method::Post, Route::Snooze { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "wake"] => {
            to(&[(Method::Post, Route::Wake { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "archive"] => {
            to(&[(Method::Post, Route::ArchiveActivity { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "unarchive"] => {
            to(&[(Method::Post, Route::UnarchiveActivity { org, activity })])
        }
        ["v1", "orgs", org, "activities", activity, "remove"] => {
            to(&[(Method::Post, Route::RemoveActivity { org, activity })])
        }

        ["v1", "orgs", org, "activities", activity, "engagements"] => to(&[
            (Method::Get, Route::Engagements { org, activity }),
            (Method::Post, Route::RecordEngagement { org, activity }),
        ]),
        ["v1", "orgs", org, "activities", activity, "responses"] => {
            to(&[(Method::Get, Route::Responses { org, activity })])
        }
        ["v1", "orgs", org, "engaged"] => to(&[(Method::Post, Route::Engaged(org))]),
        ["v1", "orgs", org, "engaged", "comments"] => {
            to(&[(Method::Post, Route::EngagedComments(org))])
        }
        ["v1", "orgs", org, "engagements", engagement] => {
            to(&[(Method::Delete, Route::DeleteEngagement { org, engagement })])
        }
        ["v1", "orgs", org, "responses"] => to(&[(Method::Post, Route::Respond(org))]),
        ["v1", "orgs", org, "responses", "shown"] => {
            to(&[(Method::Post, Route::ShownReplies(org))])
        }
        ["v1", "orgs", org, "leads", lead, "past"] => {
            to(&[(Method::Get, Route::Past { org, lead })])
        }

        ["v1", "orgs", org, "activities", activity, "schedules"] => to(&[
            (Method::Post, Route::ScheduleEngagement { org, activity }),
            (Method::Get, Route::ActivitySchedules { org, activity }),
        ]),
        ["v1", "orgs", org, "schedules"] => to(&[(Method::Get, Route::Schedules(org))]),
        ["v1", "orgs", org, "schedules", "count"] => {
            to(&[(Method::Get, Route::ScheduleCount(org))])
        }
        ["v1", "orgs", org, "schedules", "cancel"] => {
            to(&[(Method::Post, Route::CancelSchedules(org))])
        }
        ["v1", "orgs", org, "schedules", schedule, "retry"] => {
            to(&[(Method::Post, Route::RetrySchedule { org, schedule })])
        }
        ["v1", "orgs", org, "schedules", schedule, "cancel"] => {
            to(&[(Method::Post, Route::CancelSchedule { org, schedule })])
        }
        ["v1", "orgs", org, "publora", "connections"] => {
            to(&[(Method::Get, Route::PubloraConnections(org))])
        }
        ["v1", "orgs", org, "publora", "keys"] => to(&[
            (Method::Get, Route::PubloraKeys(org)),
            (Method::Post, Route::AddPubloraKey(org)),
        ]),
        ["v1", "orgs", org, "publora", "keys", key] => to(&[
            (Method::Put, Route::UpdatePubloraKey { org, key }),
            (Method::Delete, Route::DeletePubloraKey { org, key }),
        ]),
        ["v1", "orgs", org, "publora", "keys", key, "sync"] => {
            to(&[(Method::Post, Route::SyncPubloraKey { org, key })])
        }
        ["v1", "orgs", org, "publora", "accounts"] => {
            to(&[(Method::Get, Route::PubloraAccounts(org))])
        }
        ["v1", "orgs", org, "publora", "accounts", account, "owner"] => {
            to(&[(Method::Put, Route::SetPubloraAccountOwner { org, account })])
        }

        ["v1", "orgs", org, "channels"] => to(&[(Method::Get, Route::Channels(org))]),
        ["v1", "orgs", org, "channels", channel, "stats"] => {
            to(&[(Method::Get, Route::ChannelStats { org, channel })])
        }
        ["v1", "orgs", org, "channels", channel, "owner"] => {
            to(&[(Method::Put, Route::SetChannelOwner { org, channel })])
        }
        ["v1", "orgs", org, "content-tags"] => to(&[
            (Method::Get, Route::ContentTags(org)),
            (Method::Post, Route::AddContentTag(org)),
        ]),
        ["v1", "orgs", org, "content-tags", tag] => to(&[
            (Method::Put, Route::RenameContentTag { org, tag }),
            (Method::Delete, Route::RemoveContentTag { org, tag }),
        ]),
        ["v1", "orgs", org, "idea-groups"] => to(&[
            (Method::Get, Route::IdeaGroups(org)),
            (Method::Post, Route::AddIdeaGroup(org)),
        ]),
        // Before `idea-groups/<id>`: no group's id is "order".
        ["v1", "orgs", org, "idea-groups", "order"] => {
            to(&[(Method::Put, Route::OrderIdeaGroups(org))])
        }
        ["v1", "orgs", org, "idea-groups", group] => to(&[
            (Method::Put, Route::RenameIdeaGroup { org, group }),
            (Method::Delete, Route::RemoveIdeaGroup { org, group }),
        ]),
        ["v1", "orgs", org, "ideas"] => to(&[
            (Method::Get, Route::Ideas(org)),
            (Method::Post, Route::AddIdea(org)),
        ]),
        ["v1", "orgs", org, "ideas", idea] => to(&[
            (Method::Get, Route::Idea { org, idea }),
            (Method::Put, Route::UpdateIdea { org, idea }),
            (Method::Delete, Route::RemoveIdea { org, idea }),
        ]),
        ["v1", "orgs", org, "ideas", idea, "place"] => {
            to(&[(Method::Put, Route::PlaceIdea { org, idea })])
        }
        ["v1", "orgs", org, "ideas", idea, "comments"] => to(&[
            (Method::Get, Route::IdeaComments { org, idea }),
            (Method::Post, Route::AddIdeaComment { org, idea }),
        ]),
        ["v1", "orgs", org, "idea-comments", comment] => to(&[
            (Method::Put, Route::EditIdeaComment { org, comment }),
            (Method::Delete, Route::RemoveIdeaComment { org, comment }),
        ]),

        ["v1", "orgs", org, "issues"] => to(&[
            (Method::Get, Route::Issues(org)),
            (Method::Post, Route::AddIssue(org)),
        ]),
        ["v1", "orgs", org, "issues", issue] => to(&[
            (Method::Get, Route::Issue { org, issue }),
            (Method::Put, Route::UpdateIssue { org, issue }),
            (Method::Delete, Route::RemoveIssue { org, issue }),
        ]),
        ["v1", "orgs", org, "issues", issue, "comments"] => to(&[
            (Method::Get, Route::IssueComments { org, issue }),
            (Method::Post, Route::AddIssueComment { org, issue }),
        ]),
        ["v1", "orgs", org, "issue-comments", comment] => to(&[
            (Method::Put, Route::EditIssueComment { org, comment }),
            (Method::Delete, Route::RemoveIssueComment { org, comment }),
        ]),
        // An issue's pull requests, and the picker's search of the org's.
        ["v1", "orgs", org, "issues", issue, "pulls"] => to(&[
            (Method::Get, Route::IssuePulls { org, issue }),
            (Method::Post, Route::LinkPull { org, issue }),
        ]),
        [
            "v1",
            "orgs",
            org,
            "issues",
            issue,
            "pulls",
            repository,
            number,
        ] => to(&[(
            Method::Delete,
            Route::UnlinkPull {
                org,
                issue,
                repository,
                number,
            },
        )]),
        ["v1", "orgs", org, "pulls"] => to(&[(Method::Get, Route::Pulls(org))]),
        ["v1", "orgs", org, "projects"] => to(&[
            (Method::Get, Route::Projects(org)),
            (Method::Post, Route::AddProject(org)),
        ]),
        ["v1", "orgs", org, "projects", project] => to(&[
            (Method::Get, Route::Project { org, project }),
            (Method::Put, Route::UpdateProject { org, project }),
            (Method::Delete, Route::RemoveProject { org, project }),
        ]),
        ["v1", "orgs", org, "issue-labels"] => to(&[
            (Method::Get, Route::IssueLabels(org)),
            (Method::Post, Route::AddIssueLabel(org)),
        ]),
        ["v1", "orgs", org, "issue-labels", label] => to(&[
            (Method::Put, Route::RenameIssueLabel { org, label }),
            (Method::Delete, Route::RemoveIssueLabel { org, label }),
        ]),

        ["v1", "orgs", org, "profile-views"] => to(&[
            (Method::Post, Route::RecordViews(org)),
            (Method::Get, Route::Views(org)),
        ]),
        ["v1", "orgs", org, "profile-views", "viewers"] => {
            to(&[(Method::Post, Route::Viewers(org))])
        }
        ["v1", "orgs", org, "visits"] => to(&[(Method::Post, Route::RecordVisits(org))]),
        ["v1", "orgs", org, "me", "visits"] => to(&[(Method::Get, Route::MyVisits(org))]),
        ["v1", "orgs", org, "members", user, "visits"] => {
            to(&[(Method::Get, Route::MemberVisits { org, user })])
        }
        ["v1", "orgs", org, "refs"] => to(&[
            (Method::Get, Route::Refs(org)),
            (Method::Post, Route::SaveRef(org)),
        ]),
        // Before `refs/<id>`: no ref's id is "add".
        ["v1", "orgs", org, "refs", "add"] => to(&[(Method::Post, Route::AddRefs(org))]),
        ["v1", "orgs", org, "refs", saved] => to(&[
            (Method::Get, Route::Ref { org, saved }),
            (Method::Put, Route::ChangeRef { org, saved }),
            (Method::Delete, Route::RemoveRef { org, saved }),
        ]),
        ["v1", "orgs", org, "refs", saved, "page"] => {
            to(&[(Method::Get, Route::RefPage { org, saved })])
        }
        ["v1", "orgs", org, "refs", saved, "note"] => {
            to(&[(Method::Put, Route::NoteRef { org, saved })])
        }
        ["v1", "orgs", org, "refs", saved, "tags"] => {
            to(&[(Method::Put, Route::TagRef { org, saved })])
        }
        ["v1", "orgs", org, "assets"] => to(&[
            (Method::Get, Route::Assets(org)),
            (Method::Post, Route::AddAsset(org)),
        ]),
        // Before an asset's routes, which would read `uploads` as an asset's id.
        ["v1", "orgs", org, "assets", "uploads"] => to(&[(Method::Post, Route::StartUpload(org))]),
        ["v1", "orgs", org, "assets", "uploads", asset] => to(&[
            (Method::Post, Route::EndUpload { org, asset }),
            (Method::Delete, Route::AbortUpload { org, asset }),
        ]),
        ["v1", "orgs", org, "assets", "uploads", asset, part] => {
            to(&[(Method::Put, Route::UploadPart { org, asset, part })])
        }
        ["v1", "orgs", org, "assets", asset] => to(&[
            (Method::Get, Route::Asset { org, asset }),
            (Method::Put, Route::UpdateAsset { org, asset }),
            (Method::Delete, Route::RemoveAsset { org, asset }),
        ]),
        ["v1", "orgs", org, "assets", asset, "file"] => {
            to(&[(Method::Get, Route::AssetFile { org, asset })])
        }
        ["v1", "orgs", org, "assets", asset, "link"] => {
            to(&[(Method::Get, Route::AssetLink { org, asset })])
        }
        ["v1", "orgs", org, "skills"] => to(&[
            (Method::Get, Route::Skills(org)),
            (Method::Post, Route::AddSkill(org)),
        ]),
        ["v1", "orgs", org, "skills", skill] => to(&[
            (Method::Get, Route::Skill { org, skill }),
            (Method::Put, Route::UpdateSkill { org, skill }),
            (Method::Delete, Route::RemoveSkill { org, skill }),
        ]),
        ["v1", "orgs", org, "skills", skill, "versions"] => {
            to(&[(Method::Post, Route::SaveSkill { org, skill })])
        }
        ["v1", "orgs", org, "skills", skill, "versions", version] => to(&[(
            Method::Get,
            Route::SkillArchive {
                org,
                skill,
                version,
            },
        )]),
        ["v1", "orgs", org, "publications"] => to(&[
            (Method::Get, Route::Publications(org)),
            (Method::Post, Route::DraftPublication(org)),
        ]),
        ["v1", "orgs", org, "publications", publication] => to(&[
            (Method::Get, Route::Publication { org, publication }),
            (Method::Put, Route::ChangePublication { org, publication }),
            (
                Method::Delete,
                Route::RemovePublication { org, publication },
            ),
        ]),
        ["v1", "orgs", org, "publications", publication, "media"] => {
            to(&[(Method::Post, Route::AddMedium { org, publication })])
        }
        ["v1", "orgs", org, "publications", publication, "schedule"] => to(&[(
            Method::Post,
            Route::SchedulePublication { org, publication },
        )]),
        ["v1", "orgs", org, "publications", publication, "publish"] => {
            to(&[(Method::Post, Route::PublishPublication { org, publication })])
        }
        ["v1", "orgs", org, "publications", publication, "unschedule"] => to(&[(
            Method::Post,
            Route::UnschedulePublication { org, publication },
        )]),
        ["v1", "orgs", org, "publications", publication, "metrics"] => {
            to(&[(Method::Get, Route::PublicationMetrics { org, publication })])
        }
        ["v1", "orgs", org, "insights"] => to(&[(Method::Get, Route::Insights(org))]),
        [
            "v1",
            "orgs",
            org,
            "publications",
            publication,
            "media",
            medium,
        ] => to(&[(
            Method::Delete,
            Route::RemoveMedium {
                org,
                publication,
                medium,
            },
        )]),

        ["v1", "orgs", org, "settings"] => to(&[
            (Method::Get, Route::OrgSettings(org)),
            (Method::Put, Route::SetOrgSettings(org)),
        ]),
        ["v1", "orgs", org, "secrets", secret] => to(&[
            (Method::Put, Route::SetSecret { org, secret }),
            (Method::Delete, Route::ClearSecret { org, secret }),
            (Method::Get, Route::RevealSecret { org, secret }),
        ]),
        ["v1", "orgs", org, "me", "settings"] => to(&[
            (Method::Get, Route::MemberSettings(org)),
            (Method::Put, Route::SetMemberSettings(org)),
        ]),
        ["v1", "orgs", org, "repositories"] => to(&[
            (Method::Get, Route::Repositories(org)),
            (Method::Post, Route::AddRepository(org)),
        ]),
        ["v1", "orgs", org, "repositories", repository] => to(&[
            (Method::Put, Route::UpdateRepository { org, repository }),
            (Method::Delete, Route::RemoveRepository { org, repository }),
        ]),
        // A repository's layers, read by any member, set whole by its admins.
        ["v1", "orgs", org, "repositories", repository, "layers"] => to(&[
            (Method::Get, Route::RepositoryLayers { org, repository }),
            (Method::Put, Route::SetRepositoryLayers { org, repository }),
        ]),
        // A repository's file at a commit, read by any member.
        ["v1", "orgs", org, "repositories", repository, "contents"] => {
            to(&[(Method::Get, Route::RepositoryContent { org, repository })])
        }
        // A pull request's files as GitHub lists them now, before any diff orders them.
        [
            "v1",
            "orgs",
            org,
            "repositories",
            repository,
            "pulls",
            number,
            "files",
        ] => to(&[(
            Method::Get,
            Route::PullFiles {
                org,
                repository,
                number,
            },
        )]),
        // A pull request's diffs: read by any member, started by any; one diff, and its files.
        [
            "v1",
            "orgs",
            org,
            "repositories",
            repository,
            "pulls",
            number,
            "diffs",
        ] => to(&[
            (
                Method::Get,
                Route::PullDiffs {
                    org,
                    repository,
                    number,
                },
            ),
            (
                Method::Post,
                Route::StartDiff {
                    org,
                    repository,
                    number,
                },
            ),
        ]),
        // Building one, by the desktop of the member who started it: `lease` before any id.
        ["v1", "orgs", org, "diffs", "lease"] => to(&[(Method::Post, Route::LeaseDiff(org))]),
        ["v1", "orgs", org, "diffs", diff] => to(&[(Method::Get, Route::Diff { org, diff })]),
        ["v1", "orgs", org, "diffs", diff, "files"] => {
            to(&[(Method::Get, Route::DiffFiles { org, diff })])
        }
        ["v1", "orgs", org, "diffs", diff, "lease"] => {
            to(&[(Method::Post, Route::RenewDiff { org, diff })])
        }
        ["v1", "orgs", org, "diffs", diff, "answer"] => {
            to(&[(Method::Post, Route::AnswerDiff { org, diff })])
        }
        ["v1", "orgs", org, "diffs", diff, "fail"] => {
            to(&[(Method::Post, Route::FailDiff { org, diff })])
        }
        ["v1", "orgs", org, "diffs", diff, "views"] => to(&[
            (Method::Get, Route::DiffViews { org, diff }),
            (Method::Put, Route::MarkDiffViews { org, diff }),
        ]),
        // A pull request's annotations: read, made, resolved and replied to by any member.
        [
            "v1",
            "orgs",
            org,
            "repositories",
            repository,
            "pulls",
            number,
            "annotations",
        ] => to(&[
            (
                Method::Get,
                Route::PullAnnotations {
                    org,
                    repository,
                    number,
                },
            ),
            (
                Method::Post,
                Route::AddAnnotation {
                    org,
                    repository,
                    number,
                },
            ),
        ]),
        ["v1", "orgs", org, "annotations", annotation] => to(&[
            (Method::Put, Route::EditAnnotation { org, annotation }),
            (Method::Delete, Route::RemoveAnnotation { org, annotation }),
        ]),
        ["v1", "orgs", org, "annotations", annotation, "resolved"] => {
            to(&[(Method::Put, Route::ResolveAnnotation { org, annotation })])
        }
        ["v1", "orgs", org, "annotations", annotation, "replies"] => {
            to(&[(Method::Post, Route::ReplyToAnnotation { org, annotation })])
        }
        ["v1", "orgs", org, "annotation-replies", reply] => to(&[
            (Method::Put, Route::EditAnnotationReply { org, reply }),
            (Method::Delete, Route::RemoveAnnotationReply { org, reply }),
        ]),
        ["v1", "orgs", org, "github", "graphql"] => to(&[(Method::Post, Route::QueryGithub(org))]),

        ["v1", "orgs", org, "strategy"] => to(&[
            (Method::Get, Route::OrgStrategy(org)),
            (Method::Put, Route::SetOrgStrategy(org)),
        ]),
        ["v1", "orgs", org, "strategy", "versions"] => {
            to(&[(Method::Get, Route::OrgStrategyVersions(org))])
        }
        ["v1", "orgs", org, "strategy", "versions", version] => to(&[(
            Method::Delete,
            Route::DeleteOrgStrategyVersion { org, version },
        )]),
        ["v1", "orgs", org, "strategy", "draft"] => to(&[
            (Method::Get, Route::OrgStrategyDraft(org)),
            (Method::Put, Route::SetOrgStrategyDraft(org)),
            (Method::Delete, Route::DiscardOrgStrategyDraft(org)),
        ]),
        ["v1", "orgs", org, "me", "strategy"] => to(&[
            (Method::Get, Route::OwnStrategy(org)),
            (Method::Put, Route::SetOwnStrategy(org)),
        ]),
        ["v1", "orgs", org, "me", "strategy", "versions"] => {
            to(&[(Method::Get, Route::OwnStrategyVersions(org))])
        }
        ["v1", "orgs", org, "me", "strategy", "versions", version] => to(&[(
            Method::Delete,
            Route::DeleteOwnStrategyVersion { org, version },
        )]),
        ["v1", "orgs", org, "me", "strategy", "draft"] => to(&[
            (Method::Get, Route::OwnStrategyDraft(org)),
            (Method::Put, Route::SetOwnStrategyDraft(org)),
            (Method::Delete, Route::DiscardOwnStrategyDraft(org)),
        ]),
        ["v1", "orgs", org, "members", member, "strategy"] => {
            to(&[(Method::Get, Route::MemberStrategy { org, member })])
        }

        ["v1", "orgs", org, "analytics", view] => {
            let view = match *view {
                "engagement" => View::Engagement,
                "costs" => View::Costs,
                "coverage" => View::Coverage,
                "usage" => View::Usage,
                _ => return Routed::NotFound,
            };
            to(&[(Method::Get, Route::Analytics { org, view })])
        }
        ["v1", "orgs", org, "researches"] => to(&[(Method::Post, Route::Research(org))]),

        ["v1", "orgs", org, "imports"] => to(&[(Method::Post, Route::StartImport(org))]),
        ["v1", "orgs", org, "imports", import] => {
            to(&[(Method::Get, Route::Import { org, import })])
        }
        ["v1", "orgs", org, "imports", import, "rows"] => {
            to(&[(Method::Post, Route::ImportRows { org, import })])
        }
        ["v1", "orgs", org, "imports", import, "check"] => {
            to(&[(Method::Post, Route::CheckImport { org, import })])
        }
        ["v1", "orgs", org, "imports", import, "settings"] => {
            to(&[(Method::Put, Route::ImportSettings { org, import })])
        }
        ["v1", "orgs", org, "imports", import, "finish"] => {
            to(&[(Method::Post, Route::FinishImport { org, import })])
        }
        _ => Routed::NotFound,
    }
}

/// The org whose data `method` on `path` may change, and what of it (core's `changes::Topic`),
/// which its members' desktops are told of once it did (src/object.rs): any request but a read
/// on a path within an org. `None` for a read, and for what is no org's (signing in, creating an
/// org). A read is a GET, or one of the POSTs that only read, taking a list too long for a query
/// ([`READ_ONLY`]): telling the desktops of those would have each read again, and tell them
/// again, without end.
///
/// | method | path                               | org, topics                       |
/// | ------ | ---------------------------------- | --------------------------------- |
/// | POST   | /v1/orgs/acme/leads                | `acme`, leads                     |
/// | DELETE | /v1/orgs/acme/members/u            | `acme`, members                   |
/// | PUT    | /v1/orgs/acme/me/strategy/draft    | `acme`, strategy                  |
/// | GET    | /v1/orgs/acme/leads                | none                              |
/// | POST   | /v1/orgs/acme/activities/cards     | none                              |
/// | POST   | /v1/orgs/acme/conversations/c/join | none: chat tells by its events    |
/// | POST   | /v1/orgs                           | none                              |
/// | POST   | /v1/sessions                       | none                              |
/// | POST   | /v1/publora/acme/events            | `acme`, schedules, publications   |
///
/// The last is Publora's news of the org's publications and the parts it sent (events.rs), which
/// it sends itself.
pub fn changes<'a>(method: &Method, path: &'a str) -> Option<(&'a str, Vec<Topic>)> {
    if *method == Method::Get || *method == Method::Head {
        return None;
    }
    match path.split('/').skip(1).collect::<Vec<_>>().as_slice() {
        ["v1", "orgs", _, rest @ ..] if READ_ONLY.iter().any(|read| reads(read, rest)) => None,
        // Chat tells only those who may read it, by its own events (core's `ChatEvent`,
        // docs/chat.md §4), never "changed" to the whole org.
        ["v1", "orgs", _, "conversations", ..] => None,
        ["v1", "orgs", org, rest @ ..] if !org.is_empty() && !rest.is_empty() => {
            Some((org, topics_of(rest)))
        }
        ["v1", "publora", org, "events"] if !org.is_empty() => {
            Some((org, vec![Topic::Schedules, Topic::Publications]))
        }
        _ => None,
    }
}

/// The POSTs within an org that only read, by their path after `/v1/orgs/<org>/`; `*` is any
/// one segment (an id). Leasing a proposal to write changes nothing a window shows, and its
/// desktop asks again until none is left, which, told, every writer would. Holding a run (every
/// minute while it runs) changes only when it was last heard from, which no window reloads for. A
/// question of GitHub only reads, there and here.
const READ_ONLY: [&[&str]; 7] = [
    &["activities", "cards"],
    &["proposals", "lease"],
    &["runs", "*", "lease"],
    &["engaged", "comments"],
    &["profile-views", "viewers"],
    &["imports", "*", "check"],
    &["github", "graphql"],
];

/// Whether `segments` are those of `pattern`, `*` matching any one.
fn reads(pattern: &[&str], segments: &[&str]) -> bool {
    pattern.len() == segments.len()
        && pattern
            .iter()
            .zip(segments)
            .all(|(expected, segment)| *expected == "*" || expected == segment)
}

/// The route of `routes` that takes `method`, else `MethodNotAllowed`: the path exists.
fn pick<'a>(method: &Method, routes: &[(Method, Route<'a>)]) -> Routed<'a> {
    routes
        .iter()
        .find(|(taken, _)| taken == method)
        .map_or(Routed::MethodNotAllowed, |(_, route)| {
            Routed::To(route.clone())
        })
}

/// Whose tags a path's set is: "lead-tags" → leads', "company-tags" → companies'. The router
/// only passes those two.
fn subject_of(set: &str) -> Subject {
    match set {
        "company-tags" => Subject::Company,
        _ => Subject::Lead,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_each_action() {
        let cases = [
            (Method::Get, "/health", Route::Health),
            (
                Method::Post,
                "/v1/invitations/lookup",
                Route::LookUpInvitation,
            ),
            (Method::Post, "/v1/accounts", Route::CreateAccount),
            (Method::Post, "/v1/sessions", Route::SignIn),
            (
                Method::Post,
                "/v1/publora/o/events",
                Route::PubloraEvents("o"),
            ),
            (Method::Get, "/v1/sessions", Route::Sessions),
            (Method::Delete, "/v1/sessions/current", Route::SignOut),
            (Method::Delete, "/v1/sessions/abc", Route::EndSession("abc")),
            (Method::Get, "/v1/me", Route::Me),
            (Method::Put, "/v1/me/password", Route::ChangePassword),
            (Method::Put, "/v1/me", Route::UpdateMe),
            (Method::Put, "/v1/me/picture", Route::SetPicture),
            (
                Method::Get,
                "/v1/orgs/o/members/u/picture",
                Route::MemberPicture {
                    org: "o",
                    user: "u",
                },
            ),
            (Method::Post, "/v1/orgs", Route::CreateOrg),
            (Method::Get, "/v1/orgs", Route::Orgs),
            (Method::Post, "/v1/invitations/accept", Route::JoinOrg),
            (Method::Get, "/v1/orgs/o", Route::Org("o")),
            (Method::Get, "/v1/orgs/o/changes", Route::Changes("o")),
            (
                Method::Get,
                "/v1/orgs/o/conversations",
                Route::JoinedConversations("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/conversations/channels",
                Route::BrowsableChannels("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/channels",
                Route::MakeChannel("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/direct",
                Route::OpenDirect("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/conversations/c",
                Route::Conversation {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/conversations/c",
                Route::UpdateChannel {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/archive",
                Route::ArchiveChannel {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/join",
                Route::JoinChannel {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/leave",
                Route::LeaveChannel {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/members",
                Route::AddChannelMembers {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/conversations/c/messages",
                Route::ConversationMessages {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/messages",
                Route::WriteMessage {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/conversations/c/messages/m",
                Route::EditMessage {
                    org: "o",
                    conversation: "c",
                    message: "m",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/conversations/c/messages/m",
                Route::DeleteMessage {
                    org: "o",
                    conversation: "c",
                    message: "m",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/conversations/c/threads/m",
                Route::Thread {
                    org: "o",
                    conversation: "c",
                    root: "m",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/read",
                Route::MarkRead {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/conversations/unread",
                Route::UnreadConversations("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/messages/m/reactions",
                Route::AddReaction {
                    org: "o",
                    conversation: "c",
                    message: "m",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/conversations/c/messages/m/reactions",
                Route::RemoveReaction {
                    org: "o",
                    conversation: "c",
                    message: "m",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/files",
                Route::UploadConversationFile {
                    org: "o",
                    conversation: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/conversations/c/files/f",
                Route::ConversationFile {
                    org: "o",
                    conversation: "c",
                    file: "f",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/conversations/c/threads/m/follow",
                Route::FollowThread {
                    org: "o",
                    conversation: "c",
                    root: "m",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/conversations/c/threads/m/follow",
                Route::UnfollowThread {
                    org: "o",
                    conversation: "c",
                    root: "m",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/conversations/c/threads/m/read",
                Route::MarkThreadRead {
                    org: "o",
                    conversation: "c",
                    root: "m",
                },
            ),
            (Method::Get, "/v1/orgs/o/members", Route::Members("o")),
            (
                Method::Put,
                "/v1/orgs/o/members/u",
                Route::SetRole {
                    org: "o",
                    user: "u",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/members/u",
                Route::RemoveMember {
                    org: "o",
                    user: "u",
                },
            ),
            (Method::Post, "/v1/orgs/o/invitations", Route::Invite("o")),
            (
                Method::Get,
                "/v1/orgs/o/invitations",
                Route::Invitations("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/invitations/i",
                Route::Revoke {
                    org: "o",
                    invitation: "i",
                },
            ),
            (Method::Get, "/v1/orgs/o/chats", Route::Chats("o")),
            (Method::Post, "/v1/orgs/o/chats", Route::StartChat("o")),
            (
                Method::Get,
                "/v1/orgs/o/chats/c",
                Route::Chat {
                    org: "o",
                    chat: "c",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/chats/c",
                Route::DeleteChat {
                    org: "o",
                    chat: "c",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/chats/c/session",
                Route::ChatSession {
                    org: "o",
                    chat: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/chats/c/messages",
                Route::AddMessage {
                    org: "o",
                    chat: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/chats/c/messages",
                Route::ChatMessages {
                    org: "o",
                    chat: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/chats/c/tools",
                Route::CallTool {
                    org: "o",
                    chat: "c",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/messages/m/tool",
                Route::EndTool {
                    org: "o",
                    message: "m",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/images/i",
                Route::Image {
                    org: "o",
                    image: "i",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/message-files/f",
                Route::MessageFile {
                    org: "o",
                    file: "f",
                },
            ),
            (Method::Get, "/v1/orgs/o/knowledge", Route::Knowledge("o")),
            (Method::Put, "/v1/orgs/o/files", Route::PutFile("o")),
            (Method::Get, "/v1/orgs/o/files", Route::File("o")),
            (Method::Delete, "/v1/orgs/o/files", Route::RemoveFile("o")),
            (Method::Post, "/v1/orgs/o/links", Route::SaveLink("o")),
            (
                Method::Get,
                "/v1/orgs/o/links/l/body",
                Route::LinkBody {
                    org: "o",
                    link: "l",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/links/l",
                Route::RemoveLink {
                    org: "o",
                    link: "l",
                },
            ),
            (Method::Get, "/v1/orgs/o/leads", Route::Leads("o")),
            (Method::Get, "/v1/orgs/o/leads/all", Route::AllLeads("o")),
            (Method::Post, "/v1/orgs/o/leads", Route::AddLeads("o")),
            (
                Method::Get,
                "/v1/orgs/o/leads/l/companies",
                Route::LeadCompanies {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/leads/l/tags",
                Route::TagLead {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/companies/c/tags",
                Route::TagCompany {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/leads/tags",
                Route::Retag {
                    org: "o",
                    subject: Subject::Lead,
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/companies/tags",
                Route::Retag {
                    org: "o",
                    subject: Subject::Company,
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/lead-tags",
                Route::SubjectTags {
                    org: "o",
                    subject: Subject::Lead,
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/company-tags",
                Route::AddSubjectTag {
                    org: "o",
                    subject: Subject::Company,
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/company-tags/t",
                Route::UpdateSubjectTag {
                    org: "o",
                    subject: Subject::Company,
                    tag: "t",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/lead-tags/t",
                Route::RemoveSubjectTag {
                    org: "o",
                    subject: Subject::Lead,
                    tag: "t",
                },
            ),
            (Method::Get, "/v1/orgs/o/companies", Route::Companies("o")),
            (Method::Post, "/v1/orgs/o/companies", Route::AddCompany("o")),
            (
                Method::Get,
                "/v1/orgs/o/companies/find",
                Route::FindCompany("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/companies/c",
                Route::Company {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/companies/c",
                Route::RemoveCompany {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/companies/c/details",
                Route::LookUpCompany {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/companies/c/raw",
                Route::CompanyRaw {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/companies/c/assignee",
                Route::AssignCompany {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/companies/c/leads",
                Route::CompanyLeads {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/companies/c/leads",
                Route::LinkLeads {
                    org: "o",
                    company: "c",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/companies/c/leads/remove",
                Route::UnlinkLeads {
                    org: "o",
                    company: "c",
                },
            ),
            (Method::Get, "/v1/orgs/o/leads/find", Route::FindLead("o")),
            (
                Method::Post,
                "/v1/orgs/o/leads/remove",
                Route::RemoveLeads("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/leads/archive",
                Route::ArchiveLeads("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/leads/unarchive",
                Route::UnarchiveLeads("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/leads/owner",
                Route::AssignLeads("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/leads/l",
                Route::Lead {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/leads/l/notes",
                Route::Notes {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/leads/l/notes",
                Route::AddNote {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/notes/n",
                Route::UpdateNote {
                    org: "o",
                    note: "n",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/notes/n",
                Route::RemoveNote {
                    org: "o",
                    note: "n",
                },
            ),
            (Method::Get, "/v1/orgs/o/blacklist", Route::Blacklist("o")),
            (
                Method::Post,
                "/v1/orgs/o/blacklist",
                Route::AddToBlacklist("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/blacklist",
                Route::RemoveFromBlacklist("o"),
            ),
            (Method::Get, "/v1/orgs/o/tags", Route::Tags("o")),
            (Method::Post, "/v1/orgs/o/tags", Route::AddTag("o")),
            (
                Method::Put,
                "/v1/orgs/o/tags/priority",
                Route::RankTags("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/tags/t",
                Route::UpdateTag { org: "o", tag: "t" },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/tags/t",
                Route::RemoveTag { org: "o", tag: "t" },
            ),
            (
                Method::Get,
                "/v1/orgs/o/leads/l/activities",
                Route::LeadActivities {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/leads/l/cost",
                Route::LeadCost {
                    org: "o",
                    lead: "l",
                },
            ),
            (Method::Get, "/v1/orgs/o/runs", Route::Runs("o")),
            (Method::Post, "/v1/orgs/o/runs", Route::StartRun("o")),
            (
                Method::Get,
                "/v1/orgs/o/runs/candidates",
                Route::LeadsToCheck("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/runs/r",
                Route::Run { org: "o", run: "r" },
            ),
            (
                Method::Post,
                "/v1/orgs/o/runs/r/finish",
                Route::FinishRun { org: "o", run: "r" },
            ),
            (
                Method::Post,
                "/v1/orgs/o/runs/r/lease",
                Route::HoldRun { org: "o", run: "r" },
            ),
            (
                Method::Get,
                "/v1/orgs/o/runs/r/scrapes",
                Route::Scrapes { org: "o", run: "r" },
            ),
            (
                Method::Post,
                "/v1/orgs/o/runs/r/scrapes",
                Route::StartScrape { org: "o", run: "r" },
            ),
            (
                Method::Post,
                "/v1/orgs/o/scrapes/s/apify",
                Route::OnApify {
                    org: "o",
                    scrape: "s",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/scrapes/s/fail",
                Route::FailScrape {
                    org: "o",
                    scrape: "s",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/scrapes/s/results",
                Route::ScrapeResults {
                    org: "o",
                    scrape: "s",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/proposals/lease",
                Route::LeaseProposal("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/proposals/p",
                Route::Proposal {
                    org: "o",
                    proposal: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/proposals/p/answer",
                Route::AnswerProposal {
                    org: "o",
                    proposal: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/proposals/p/fail",
                Route::FailProposal {
                    org: "o",
                    proposal: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/proposals/p/retry",
                Route::RetryProposal {
                    org: "o",
                    proposal: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/proposals/cancel",
                Route::CancelProposals("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/proposals/p/choices",
                Route::ReviseProposal {
                    org: "o",
                    proposal: "p",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/proposals/p/suggestion",
                Route::SuggestProposal {
                    org: "o",
                    proposal: "p",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/proposals/p/transcript",
                Route::Transcript {
                    org: "o",
                    proposal: "p",
                },
            ),
            (Method::Get, "/v1/orgs/o/proposals", Route::Proposals("o")),
            (
                Method::Get,
                "/v1/orgs/o/proposals/count",
                Route::ProposalCount("o"),
            ),
            (Method::Get, "/v1/orgs/o/review", Route::Review("o")),
            (
                Method::Get,
                "/v1/orgs/o/review/counts",
                Route::ReviewCounts("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/review/cards",
                Route::ReviewCards("o"),
            ),
            (Method::Get, "/v1/orgs/o/feed", Route::Feed("o")),
            (
                Method::Get,
                "/v1/orgs/o/feed/counts",
                Route::FeedCounts("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/activities/a",
                Route::Activity {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/cards",
                Route::Cards("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/activities/a/importance",
                Route::SetImportance {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/activities/a/tags",
                Route::SetTags {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/activities/a/raw",
                Route::Raw {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/settle",
                Route::Settle {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/settle",
                Route::SettleMany("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/snooze",
                Route::SnoozeMany("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/snooze",
                Route::Snooze {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/wake",
                Route::Wake {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/archive",
                Route::ArchiveActivity {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/unarchive",
                Route::UnarchiveActivity {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/remove",
                Route::RemoveActivity {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/activities/a/engagements",
                Route::Engagements {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/engagements",
                Route::RecordEngagement {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/activities/a/responses",
                Route::Responses {
                    org: "o",
                    activity: "a",
                },
            ),
            (Method::Post, "/v1/orgs/o/engaged", Route::Engaged("o")),
            (
                Method::Post,
                "/v1/orgs/o/engaged/comments",
                Route::EngagedComments("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/engagements/e",
                Route::DeleteEngagement {
                    org: "o",
                    engagement: "e",
                },
            ),
            (Method::Post, "/v1/orgs/o/responses", Route::Respond("o")),
            (
                Method::Post,
                "/v1/orgs/o/responses/shown",
                Route::ShownReplies("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/leads/l/past",
                Route::Past {
                    org: "o",
                    lead: "l",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/profile-views",
                Route::RecordViews("o"),
            ),
            (Method::Get, "/v1/orgs/o/profile-views", Route::Views("o")),
            (
                Method::Post,
                "/v1/orgs/o/profile-views/viewers",
                Route::Viewers("o"),
            ),
            (Method::Post, "/v1/orgs/o/visits", Route::RecordVisits("o")),
            (Method::Get, "/v1/orgs/o/me/visits", Route::MyVisits("o")),
            (
                Method::Get,
                "/v1/orgs/o/members/u/visits",
                Route::MemberVisits {
                    org: "o",
                    user: "u",
                },
            ),
            (Method::Get, "/v1/orgs/o/refs", Route::Refs("o")),
            (Method::Post, "/v1/orgs/o/refs", Route::SaveRef("o")),
            (Method::Post, "/v1/orgs/o/refs/add", Route::AddRefs("o")),
            (Method::Get, "/v1/orgs/o/assets", Route::Assets("o")),
            (Method::Post, "/v1/orgs/o/assets", Route::AddAsset("o")),
            (
                Method::Get,
                "/v1/orgs/o/assets/a",
                Route::Asset {
                    org: "o",
                    asset: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/assets/a/file",
                Route::AssetFile {
                    org: "o",
                    asset: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/assets/a/link",
                Route::AssetLink {
                    org: "o",
                    asset: "a",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/assets/a",
                Route::UpdateAsset {
                    org: "o",
                    asset: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/publications",
                Route::Publications("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/publications",
                Route::DraftPublication("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/publications/p",
                Route::ChangePublication {
                    org: "o",
                    publication: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/publications/p/media",
                Route::AddMedium {
                    org: "o",
                    publication: "p",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/publications/p/media/m",
                Route::RemoveMedium {
                    org: "o",
                    publication: "p",
                    medium: "m",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/publications/p/schedule",
                Route::SchedulePublication {
                    org: "o",
                    publication: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/publications/p/publish",
                Route::PublishPublication {
                    org: "o",
                    publication: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/publications/p/unschedule",
                Route::UnschedulePublication {
                    org: "o",
                    publication: "p",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/assets/a",
                Route::RemoveAsset {
                    org: "o",
                    asset: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/assets/uploads",
                Route::StartUpload("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/assets/uploads/a/2",
                Route::UploadPart {
                    org: "o",
                    asset: "a",
                    part: "2",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/assets/uploads/a",
                Route::EndUpload {
                    org: "o",
                    asset: "a",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/assets/uploads/a",
                Route::AbortUpload {
                    org: "o",
                    asset: "a",
                },
            ),
            (Method::Get, "/v1/orgs/o/skills", Route::Skills("o")),
            (Method::Post, "/v1/orgs/o/skills", Route::AddSkill("o")),
            (
                Method::Get,
                "/v1/orgs/o/skills/s",
                Route::Skill {
                    org: "o",
                    skill: "s",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/skills/s",
                Route::UpdateSkill {
                    org: "o",
                    skill: "s",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/skills/s/versions",
                Route::SaveSkill {
                    org: "o",
                    skill: "s",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/skills/s/versions/v",
                Route::SkillArchive {
                    org: "o",
                    skill: "s",
                    version: "v",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/skills/s",
                Route::RemoveSkill {
                    org: "o",
                    skill: "s",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/refs/r",
                Route::Ref {
                    org: "o",
                    saved: "r",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/refs/r/page",
                Route::RefPage {
                    org: "o",
                    saved: "r",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/refs/r",
                Route::ChangeRef {
                    org: "o",
                    saved: "r",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/refs/r/tags",
                Route::TagRef {
                    org: "o",
                    saved: "r",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/refs/r/note",
                Route::NoteRef {
                    org: "o",
                    saved: "r",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/refs/r",
                Route::RemoveRef {
                    org: "o",
                    saved: "r",
                },
            ),
            (Method::Get, "/v1/orgs/o/settings", Route::OrgSettings("o")),
            (
                Method::Put,
                "/v1/orgs/o/settings",
                Route::SetOrgSettings("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/secrets/s",
                Route::SetSecret {
                    org: "o",
                    secret: "s",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/secrets/s",
                Route::ClearSecret {
                    org: "o",
                    secret: "s",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/secrets/s",
                Route::RevealSecret {
                    org: "o",
                    secret: "s",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/me/settings",
                Route::MemberSettings("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/me/settings",
                Route::SetMemberSettings("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/repositories",
                Route::Repositories("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/repositories",
                Route::AddRepository("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/repositories/r",
                Route::UpdateRepository {
                    org: "o",
                    repository: "r",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/repositories/r",
                Route::RemoveRepository {
                    org: "o",
                    repository: "r",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/repositories/r/layers",
                Route::RepositoryLayers {
                    org: "o",
                    repository: "r",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/repositories/r/layers",
                Route::SetRepositoryLayers {
                    org: "o",
                    repository: "r",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/repositories/r/pulls/118/diffs",
                Route::PullDiffs {
                    org: "o",
                    repository: "r",
                    number: "118",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/repositories/r/pulls/118/diffs",
                Route::StartDiff {
                    org: "o",
                    repository: "r",
                    number: "118",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/diffs/d",
                Route::Diff {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/diffs/d/files",
                Route::DiffFiles {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/diffs/lease",
                Route::LeaseDiff("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/diffs/d/lease",
                Route::RenewDiff {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/diffs/d/answer",
                Route::AnswerDiff {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/diffs/d/fail",
                Route::FailDiff {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/diffs/d/views",
                Route::DiffViews {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/diffs/d/views",
                Route::MarkDiffViews {
                    org: "o",
                    diff: "d",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/repositories/r/contents",
                Route::RepositoryContent {
                    org: "o",
                    repository: "r",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/repositories/r/pulls/118/files",
                Route::PullFiles {
                    org: "o",
                    repository: "r",
                    number: "118",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/repositories/r/pulls/118/annotations",
                Route::PullAnnotations {
                    org: "o",
                    repository: "r",
                    number: "118",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/repositories/r/pulls/118/annotations",
                Route::AddAnnotation {
                    org: "o",
                    repository: "r",
                    number: "118",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/annotations/a",
                Route::EditAnnotation {
                    org: "o",
                    annotation: "a",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/annotations/a",
                Route::RemoveAnnotation {
                    org: "o",
                    annotation: "a",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/annotations/a/resolved",
                Route::ResolveAnnotation {
                    org: "o",
                    annotation: "a",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/annotations/a/replies",
                Route::ReplyToAnnotation {
                    org: "o",
                    annotation: "a",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/annotation-replies/p",
                Route::EditAnnotationReply {
                    org: "o",
                    reply: "p",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/annotation-replies/p",
                Route::RemoveAnnotationReply {
                    org: "o",
                    reply: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/github/graphql",
                Route::QueryGithub("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/analytics/engagement",
                Route::Analytics {
                    org: "o",
                    view: View::Engagement,
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/analytics/costs",
                Route::Analytics {
                    org: "o",
                    view: View::Costs,
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/analytics/coverage",
                Route::Analytics {
                    org: "o",
                    view: View::Coverage,
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/analytics/usage",
                Route::Analytics {
                    org: "o",
                    view: View::Usage,
                },
            ),
            (Method::Post, "/v1/orgs/o/researches", Route::Research("o")),
            (
                Method::Post,
                "/v1/orgs/o/activities/a/schedules",
                Route::ScheduleEngagement {
                    org: "o",
                    activity: "a",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/activities/a/schedules",
                Route::ActivitySchedules {
                    org: "o",
                    activity: "a",
                },
            ),
            (Method::Get, "/v1/orgs/o/schedules", Route::Schedules("o")),
            (
                Method::Get,
                "/v1/orgs/o/schedules/count",
                Route::ScheduleCount("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/schedules/s/retry",
                Route::RetrySchedule {
                    org: "o",
                    schedule: "s",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/schedules/cancel",
                Route::CancelSchedules("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/schedules/s/cancel",
                Route::CancelSchedule {
                    org: "o",
                    schedule: "s",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/publora/connections",
                Route::PubloraConnections("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/publora/keys",
                Route::PubloraKeys("o"),
            ),
            (
                Method::Post,
                "/v1/orgs/o/publora/keys",
                Route::AddPubloraKey("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/publora/keys/k",
                Route::UpdatePubloraKey { org: "o", key: "k" },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/publora/keys/k",
                Route::DeletePubloraKey { org: "o", key: "k" },
            ),
            (
                Method::Post,
                "/v1/orgs/o/publora/keys/k/sync",
                Route::SyncPubloraKey { org: "o", key: "k" },
            ),
            (
                Method::Get,
                "/v1/orgs/o/publora/accounts",
                Route::PubloraAccounts("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/publora/accounts/a/owner",
                Route::SetPubloraAccountOwner {
                    org: "o",
                    account: "a",
                },
            ),
            (Method::Get, "/v1/orgs/o/channels", Route::Channels("o")),
            (
                Method::Get,
                "/v1/orgs/o/channels/linkedin-Tz9/stats",
                Route::ChannelStats {
                    org: "o",
                    channel: "linkedin-Tz9",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/channels/linkedin-Tz9/owner",
                Route::SetChannelOwner {
                    org: "o",
                    channel: "linkedin-Tz9",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/publications/g1/metrics",
                Route::PublicationMetrics {
                    org: "o",
                    publication: "g1",
                },
            ),
            (Method::Get, "/v1/orgs/o/insights", Route::Insights("o")),
            (
                Method::Get,
                "/v1/orgs/o/content-tags",
                Route::ContentTags("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/content-tags/t",
                Route::RemoveContentTag { org: "o", tag: "t" },
            ),
            (
                Method::Post,
                "/v1/orgs/o/idea-groups",
                Route::AddIdeaGroup("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/idea-groups/order",
                Route::OrderIdeaGroups("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/idea-groups/g",
                Route::RenameIdeaGroup {
                    org: "o",
                    group: "g",
                },
            ),
            (Method::Get, "/v1/orgs/o/ideas", Route::Ideas("o")),
            (
                Method::Put,
                "/v1/orgs/o/ideas/i",
                Route::UpdateIdea {
                    org: "o",
                    idea: "i",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/ideas/i/place",
                Route::PlaceIdea {
                    org: "o",
                    idea: "i",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/ideas/i/comments",
                Route::AddIdeaComment {
                    org: "o",
                    idea: "i",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/idea-comments/c",
                Route::EditIdeaComment {
                    org: "o",
                    comment: "c",
                },
            ),
            (Method::Get, "/v1/orgs/o/issues", Route::Issues("o")),
            (Method::Post, "/v1/orgs/o/issues", Route::AddIssue("o")),
            (
                Method::Get,
                "/v1/orgs/o/issues/42",
                Route::Issue {
                    org: "o",
                    issue: "42",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/issues/i",
                Route::UpdateIssue {
                    org: "o",
                    issue: "i",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/issues/i",
                Route::RemoveIssue {
                    org: "o",
                    issue: "i",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/issues/42/comments",
                Route::AddIssueComment {
                    org: "o",
                    issue: "42",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/issue-comments/c",
                Route::RemoveIssueComment {
                    org: "o",
                    comment: "c",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/issues/42/pulls",
                Route::IssuePulls {
                    org: "o",
                    issue: "42",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/issues/42/pulls",
                Route::LinkPull {
                    org: "o",
                    issue: "42",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/issues/42/pulls/r/118",
                Route::UnlinkPull {
                    org: "o",
                    issue: "42",
                    repository: "r",
                    number: "118",
                },
            ),
            (Method::Get, "/v1/orgs/o/pulls", Route::Pulls("o")),
            (Method::Get, "/v1/orgs/o/projects", Route::Projects("o")),
            (
                Method::Put,
                "/v1/orgs/o/projects/p",
                Route::UpdateProject {
                    org: "o",
                    project: "p",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/issue-labels",
                Route::AddIssueLabel("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/issue-labels/l",
                Route::RenameIssueLabel {
                    org: "o",
                    label: "l",
                },
            ),
            (Method::Post, "/v1/orgs/o/imports", Route::StartImport("o")),
            (
                Method::Get,
                "/v1/orgs/o/imports/i",
                Route::Import {
                    org: "o",
                    import: "i",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/imports/i/rows",
                Route::ImportRows {
                    org: "o",
                    import: "i",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/imports/i/check",
                Route::CheckImport {
                    org: "o",
                    import: "i",
                },
            ),
            (
                Method::Put,
                "/v1/orgs/o/imports/i/settings",
                Route::ImportSettings {
                    org: "o",
                    import: "i",
                },
            ),
            (
                Method::Post,
                "/v1/orgs/o/imports/i/finish",
                Route::FinishImport {
                    org: "o",
                    import: "i",
                },
            ),
            (Method::Get, "/v1/orgs/o/strategy", Route::OrgStrategy("o")),
            (
                Method::Put,
                "/v1/orgs/o/strategy",
                Route::SetOrgStrategy("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/strategy/versions",
                Route::OrgStrategyVersions("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/me/strategy",
                Route::OwnStrategy("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/me/strategy",
                Route::SetOwnStrategy("o"),
            ),
            (
                Method::Get,
                "/v1/orgs/o/me/strategy/versions",
                Route::OwnStrategyVersions("o"),
            ),
            (
                Method::Put,
                "/v1/orgs/o/strategy/draft",
                Route::SetOrgStrategyDraft("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/me/strategy/draft",
                Route::DiscardOwnStrategyDraft("o"),
            ),
            (
                Method::Delete,
                "/v1/orgs/o/strategy/versions/v",
                Route::DeleteOrgStrategyVersion {
                    org: "o",
                    version: "v",
                },
            ),
            (
                Method::Delete,
                "/v1/orgs/o/me/strategy/versions/v",
                Route::DeleteOwnStrategyVersion {
                    org: "o",
                    version: "v",
                },
            ),
            (
                Method::Get,
                "/v1/orgs/o/members/u/strategy",
                Route::MemberStrategy {
                    org: "o",
                    member: "u",
                },
            ),
        ];

        for (method, path, expected) in cases {
            assert_eq!(
                route(&method, path),
                Routed::To(expected),
                "{method:?} {path}"
            );
        }
    }

    #[test]
    fn refuses_a_method_its_path_does_not_take() {
        for (method, path) in [
            (Method::Post, "/health"),
            (Method::Get, "/v1/accounts"),
            (Method::Put, "/v1/sessions"),
            (Method::Get, "/v1/sessions/abc"),
            (Method::Delete, "/v1/orgs"),
            (Method::Get, "/v1/invitations/accept"),
            (Method::Delete, "/v1/orgs/o"),
            (Method::Get, "/v1/orgs/o/members/u"),
            (Method::Get, "/v1/orgs/o/invitations/i"),
            (Method::Delete, "/v1/orgs/o/leads/l"),
            (Method::Get, "/v1/orgs/o/leads/remove"),
            (Method::Get, "/v1/orgs/o/tags/priority"),
            (Method::Get, "/v1/orgs/o/notes/n"),
            (Method::Get, "/v1/orgs/o/proposals/lease"),
            (Method::Delete, "/v1/orgs/o/proposals/p"),
            (Method::Post, "/v1/orgs/o/schedules"),
            (Method::Get, "/v1/orgs/o/schedules/s/cancel"),
            (Method::Get, "/v1/orgs/o/strategy/versions/v"),
        ] {
            assert_eq!(
                route(&method, path),
                Routed::MethodNotAllowed,
                "{method:?} {path}"
            );
        }
    }

    #[test]
    fn tells_what_of_an_org_a_request_changed() {
        let topics = |method: Method, path| super::changes(&method, path).map(|(_, named)| named);
        assert_eq!(
            topics(Method::Post, "/v1/orgs/acme/leads"),
            Some(vec![Topic::Leads])
        );
        assert_eq!(
            topics(Method::Put, "/v1/orgs/acme/me/strategy/draft"),
            Some(vec![Topic::Strategy])
        );
        assert_eq!(
            topics(Method::Post, "/v1/orgs/acme/chats/c1/messages"),
            Some(vec![Topic::Chats])
        );
        assert_eq!(
            topics(Method::Post, "/v1/publora/acme/events"),
            Some(vec![Topic::Schedules, Topic::Publications])
        );
        assert_eq!(
            topics(Method::Post, "/v1/orgs/acme/visits"),
            Some(vec![Topic::Visits])
        );
    }

    #[test]
    fn tells_which_org_a_request_may_change() {
        let changes = |method: Method, path| super::changes(&method, path).map(|(org, _)| org);

        assert_eq!(changes(Method::Post, "/v1/orgs/acme/leads"), Some("acme"));
        assert_eq!(changes(Method::Put, "/v1/orgs/acme/strategy"), Some("acme"));
        assert_eq!(
            changes(Method::Get, "/v1/orgs/acme/strategy/versions"),
            None
        );
        assert_eq!(
            changes(Method::Delete, "/v1/orgs/acme/members/u"),
            Some("acme")
        );
        assert_eq!(
            changes(Method::Put, "/v1/orgs/acme/me/settings"),
            Some("acme")
        );
        assert_eq!(changes(Method::Get, "/v1/orgs/acme/leads"), None);
        assert_eq!(
            changes(Method::Post, "/v1/orgs/acme/activities/cards"),
            None
        );
        assert_eq!(changes(Method::Post, "/v1/orgs/acme/runs/r/lease"), None);
        assert_eq!(changes(Method::Post, "/v1/orgs/acme/imports/i/check"), None);
        assert_eq!(changes(Method::Post, "/v1/orgs/acme/github/graphql"), None);
        assert_eq!(
            changes(Method::Post, "/v1/orgs/acme/conversations/channels"),
            None
        );
        assert_eq!(
            changes(Method::Post, "/v1/orgs/acme/conversations/c/leave"),
            None
        );
        assert_eq!(
            changes(Method::Post, "/v1/orgs/acme/imports/i/rows"),
            Some("acme")
        );
        assert_eq!(changes(Method::Post, "/v1/orgs"), None);
        assert_eq!(changes(Method::Post, "/v1/orgs/acme"), None);
        assert_eq!(changes(Method::Post, "/v1/orgs//leads"), None);
        assert_eq!(changes(Method::Post, "/v1/sessions"), None);
        assert_eq!(
            changes(Method::Post, "/v1/publora/acme/events"),
            Some("acme")
        );
        assert_eq!(changes(Method::Post, "/v1/publora//events"), None);
    }

    #[test]
    fn finds_nothing_at_other_paths() {
        for path in [
            "/",
            "/v1",
            "/v1/me/",
            "/v1//me",
            "/v1/sessions/",
            "/v1/orgs//members",
            "/v1/orgs/o/notes",
            "/v1/orgs/o/leads/l/notes/n",
            "/v1/invitations",
            "/v1/orgs/o/analytics/profit",
            "/v1/orgs/o/schedules/s",
            "/v2/me",
            "/health/",
            "/v1/health",
        ] {
            assert_eq!(route(&Method::Get, path), Routed::NotFound, "{path}");
        }
    }
}
