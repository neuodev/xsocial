//! The asset routes (src/assets.rs), called over HTTP on the real build (packages/testing): the
//! org's library of images, videos and files, uploaded as bytes, read back whole or in part,
//! listed, renamed, described, tagged and removed.
//!
//! Each test makes its own people and orgs (packages/testing/src/people.rs), so the tests run at
//! once without meeting.

use xsocial_testing::{self as support, tests};

use hmac::{Hmac, Mac};
use reqwest::{Method, StatusCode};
use reqwest::blocking::{Client, Response};
use serde_json::{Value, json};
use sha2::Sha256;

use support::people::{Test, text};

/// A file of `size` bytes, each its place's last eight bits: 0, 1, …, 255, 0, 1, …
fn file(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at % 256) as u8).collect()
}

/// Gets `url` with no session, as a video player streams it, those bytes of `range` if given.
fn stream(url: &str, range: Option<&str>) -> Response {
    let request = Client::new().get(url);
    let request = match range {
        Some(range) => request.header("Range", range),
        None => request,
    };
    request.send().expect("the API answers")
}

/// The signature the API gives a link to `org`'s `asset` expiring at `expires`, under the tests'
/// `SECRETS_KEY`: the hex HMAC-SHA256 of "asset-file:<org>:<asset>:<expires>".
fn link_signature(org: &str, asset: &str, expires: i64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(support::SECRETS_KEY.as_bytes()).expect("any key");
    mac.update(format!("asset-file:{org}:{asset}:{expires}").as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A member asks a link to a video's file; with no session, a player streams it through the
/// link, from anywhere in it. A link changed to another asset, tampered with, or expired opens
/// nothing; someone outside the org gets no link.
fn streams_a_file_through_a_signed_link(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    test.by(&omar).org("Elsewhere");
    let assets = format!("/v1/orgs/{org}/assets");
    let video = test.by(&jane).upload(
        &format!("{assets}?name=demo.mp4&purpose=content"),
        "video/mp4",
        file(4096),
    );
    let video = text(&video.body["id"]);
    let image = test.by(&jane).upload(
        &format!("{assets}?name=team.png&purpose=content"),
        "image/png",
        file(10),
    );
    let image = text(&image.body["id"]);

    let link = test.by(&jane).get(&format!("{assets}/{video}/link"));
    assert_eq!(link.status, StatusCode::OK, "{link:?}");
    let base = test.api.base();
    let url = format!("{base}{}", text(&link.body["path"]));
    let expires = link.body["expires"].as_i64().expect("a time");

    let whole = stream(&url, None);
    assert_eq!(whole.status(), StatusCode::OK);
    assert_eq!(whole.bytes().unwrap().to_vec(), file(4096));
    let part = stream(&url, Some("bytes=256-511"));
    assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.bytes().unwrap().to_vec(), file(4096)[256..512]);

    let other = format!(
        "{base}{assets}/{image}/file?expires={expires}&signature={}",
        link_signature(&org, &video, expires)
    );
    assert_eq!(stream(&other, None).status(), StatusCode::NOT_FOUND);
    let tampered = url.replace("signature=", "signature=00");
    assert_eq!(stream(&tampered, None).status(), StatusCode::NOT_FOUND);
    let unsigned = format!("{base}{assets}/{video}/file");
    assert_eq!(stream(&unsigned, None).status(), StatusCode::UNAUTHORIZED);
    let expired = format!(
        "{base}{assets}/{video}/file?expires=1&signature={}",
        link_signature(&org, &video, 1)
    );
    assert_eq!(stream(&expired, None).status(), StatusCode::GONE);

    assert_eq!(
        test.by(&omar).get(&format!("{assets}/{video}/link")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&jane).get(&format!("{assets}/missing/link")).status,
        StatusCode::NOT_FOUND
    );
}

/// A member uploads an image and a video; another member of the org lists them, reads the
/// image whole and the video in parts (as a player seeks), renames the image, writes its alt
/// text and tags it, takes the alt text off, and removes it, its bytes with it.
fn adds_reads_and_removes_assets(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    let code = test.by(&jane).invite(&org, &test.email("omar"), "member");
    assert_eq!(test.by(&omar).join(&code).status, StatusCode::OK);
    let assets = format!("/v1/orgs/{org}/assets");

    let image = test.by(&jane).upload(
        &format!("{assets}?name=%20team.png%20&purpose=content"),
        "image/PNG",
        file(1000),
    );
    assert_eq!(image.status, StatusCode::CREATED, "{image:?}");
    assert_eq!(image.body["kind"], "image");
    assert_eq!(image.body["name"], "team.png");
    assert_eq!(image.body["mime"], "image/png");
    assert_eq!(image.body["bytes"], 1000);
    assert_eq!(image.body["purpose"], "content");
    assert_eq!(image.body["shippedAt"], Value::Null);
    assert_eq!(image.body["source"], "upload");
    assert_eq!(image.body["createdBy"], json!(jane.id));
    let image = text(&image.body["id"]);
    let video = test.by(&jane).upload(
        &format!("{assets}?name=demo.mp4&purpose=content"),
        "video/mp4",
        file(4096),
    );
    assert_eq!(video.body["kind"], "video");
    let video = text(&video.body["id"]);
    let pdf = test.by(&jane).upload(
        &format!(
            "{assets}?name=deck.pdf&purpose=reference&source=url\
             &sourceUrl=https%3A%2F%2Facme.com%2Fdeck.pdf"
        ),
        "application/pdf",
        file(10),
    );
    assert_eq!(pdf.body["kind"], "file");
    assert_eq!(pdf.body["sourceUrl"], "https://acme.com/deck.pdf");

    let whole = test
        .by(&omar)
        .download(&format!("{assets}/{image}/file"), None);
    assert_eq!(whole.status, StatusCode::OK);
    assert_eq!(whole.body, file(1000));
    assert_eq!(whole.header("Content-Type"), Some("image/png"));
    assert_eq!(whole.header("Accept-Ranges"), Some("bytes"));
    let part = test
        .by(&omar)
        .download(&format!("{assets}/{video}/file"), Some("bytes=256-511"));
    assert_eq!(part.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.body, file(4096)[256..512]);
    assert_eq!(part.header("Content-Range"), Some("bytes 256-511/4096"));
    let tail = test
        .by(&omar)
        .download(&format!("{assets}/{video}/file"), Some("bytes=-10"));
    assert_eq!(tail.body, file(4096)[4086..]);
    assert_eq!(
        test.by(&omar)
            .download(&format!("{assets}/{video}/file"), Some("bytes=5000-"))
            .status,
        StatusCode::RANGE_NOT_SATISFIABLE
    );

    let listed = |query: &str| -> Vec<String> {
        let answer = test.by(&omar).get(&format!("{assets}{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{query}: {answer:?}");
        answer.body["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|asset| text(&asset["name"]))
            .collect()
    };
    assert_eq!(listed(""), ["deck.pdf", "demo.mp4", "team.png"]);
    assert_eq!(listed("?kind=video"), ["demo.mp4"]);
    let first = test.by(&omar).get(&format!("{assets}?limit=2"));
    assert_eq!(first.body["assets"].as_array().unwrap().len(), 2);
    let next = text(&first.body["next"]);
    assert_eq!(listed(&format!("?limit=2&from={next}")), ["team.png"]);

    let hiring = test.by(&omar).post(
        &format!("/v1/orgs/{org}/content-tags"),
        json!({ "name": "Hiring" }),
    );
    let hiring = text(&hiring.body["id"]);
    let changed = test.by(&omar).put(
        &format!("{assets}/{image}"),
        json!({ "name": "offsite.png", "alt": " The team at the offsite ", "tagIds": [hiring] }),
    );
    assert_eq!(changed.status, StatusCode::OK, "{changed:?}");
    assert_eq!(changed.body["name"], "offsite.png");
    assert_eq!(changed.body["alt"], "The team at the offsite");
    assert_eq!(changed.body["tags"][0]["name"], "Hiring");
    assert_eq!(listed("?search=OFFSITE"), ["offsite.png"]);
    assert_eq!(listed(&format!("?tag={hiring}")), ["offsite.png"]);
    let renamed = test
        .by(&omar)
        .put(&format!("{assets}/{image}"), json!({ "alt": null }));
    assert_eq!(renamed.body["alt"], Value::Null);
    assert_eq!(
        renamed.body["name"], "offsite.png",
        "what is left out stays"
    );
    assert_eq!(renamed.body["tags"][0]["name"], "Hiring");

    assert_eq!(
        test.by(&omar).delete(&format!("{assets}/{image}")).status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        test.by(&omar).get(&format!("{assets}/{image}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&omar)
            .download(&format!("{assets}/{image}/file"), None)
            .status,
        StatusCode::NOT_FOUND
    );
}

/// Every asset says what it is for: the org's content, its design system, or someone else's
/// reference. What went out in the org's posts is marked shipped (by hand, for one posted before
/// Xsocial), and found apart from the rest; a reference never ships, and a shipped asset is the
/// org's own.
fn says_what_each_asset_is_for_and_what_shipped(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let assets = format!("/v1/orgs/{org}/assets");
    let add = |name: &str, purpose: &str| {
        let added = test.by(&jane).upload(
            &format!("{assets}?name={name}&purpose={purpose}"),
            "image/png",
            file(10),
        );
        assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
        text(&added.body["id"])
    };
    let photo = add("offsite.png", "content");
    let logo = add("logo.png", "design-system");
    let theirs = add("competitor.png", "reference");
    let listed = |query: &str| -> Vec<String> {
        let answer = test.by(&jane).get(&format!("{assets}{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{query}: {answer:?}");
        answer.body["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|asset| text(&asset["name"]))
            .collect()
    };
    assert_eq!(listed("?purpose=design-system"), ["logo.png"]);
    assert_eq!(listed("?purpose=reference"), ["competitor.png"]);

    let shipped = test.by(&jane).put(
        &format!("{assets}/{photo}"),
        json!({ "shipped": true, "note": " The 2026 offsite, for hiring posts " }),
    );
    assert_eq!(shipped.status, StatusCode::OK, "{shipped:?}");
    assert!(shipped.body["shippedAt"].as_i64().is_some());
    assert_eq!(shipped.body["note"], "The 2026 offsite, for hiring posts");
    let first = shipped.body["shippedAt"].clone();
    let again = test
        .by(&jane)
        .put(&format!("{assets}/{photo}"), json!({ "shipped": true }));
    assert_eq!(
        again.body["shippedAt"], first,
        "when it first shipped stays"
    );
    assert_eq!(listed("?shipped=true"), ["offsite.png"]);
    assert_eq!(listed("?shipped=false"), ["competitor.png", "logo.png"]);
    assert_eq!(listed("?search=hiring"), ["offsite.png"], "by its note");

    for (id, refused) in [
        (&theirs, json!({ "shipped": true })),
        (&photo, json!({ "purpose": "reference" })),
        (&logo, json!({ "purpose": "reference", "shipped": true })),
    ] {
        let answer = test
            .by(&jane)
            .put(&format!("{assets}/{id}"), refused.clone());
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {answer:?}"
        );
    }
    let unshipped = test.by(&jane).put(
        &format!("{assets}/{photo}"),
        json!({ "shipped": false, "purpose": "reference", "note": null }),
    );
    assert_eq!(unshipped.status, StatusCode::OK, "{unshipped:?}");
    assert_eq!(unshipped.body["purpose"], "reference");
    assert_eq!(unshipped.body["shippedAt"], Value::Null);
    assert_eq!(unshipped.body["note"], Value::Null);
    assert_eq!(
        test.by(&jane)
            .get(&format!("{assets}?shipped=maybe"))
            .status,
        StatusCode::BAD_REQUEST
    );
}

/// The smallest part R2 takes but a file's last: 5 MB.
const MIN_PART_BYTES: usize = 5 * 1024 * 1024;

/// A member sends a video in two parts, 5 MB and 100 bytes, and ends the upload: the library
/// holds it whole, as described when it began, read back byte for byte. Another, begun, is
/// dropped. A file over 1 GB or empty, a part numbered 0 or naming no upload, and anyone
/// outside the org are refused.
fn uploads_a_file_in_parts(test: &Test) {
    let jane = test.person("jane");
    let omar = test.person("omar");
    let org = test.by(&jane).org("Acme");
    test.by(&omar).org("Elsewhere");
    let assets = format!("/v1/orgs/{org}/assets");
    let uploads = format!("{assets}/uploads");
    let video = file(MIN_PART_BYTES + 100);
    let described = |bytes: usize| {
        json!({ "name": " demo.mp4 ", "mime": "video/mp4", "bytes": bytes, "purpose": "content" })
    };

    // Begun, sent in two parts, then ended.
    let started = test.by(&jane).post(&uploads, described(video.len()));
    assert_eq!(started.status, StatusCode::CREATED, "{started:?}");
    let asset = text(&started.body["asset"]);
    let upload = text(&started.body["upload"]);
    let send_part = |number: usize, bytes: &[u8]| {
        test.by(&jane).send_bytes(
            Method::PUT,
            &format!("{uploads}/{asset}/{number}?upload={upload}"),
            "application/octet-stream",
            bytes.to_vec(),
        )
    };
    let first = send_part(1, &video[..MIN_PART_BYTES]);
    assert_eq!(first.status, StatusCode::OK, "{first:?}");
    assert_eq!(first.body["part"], 1);
    let second = send_part(2, &video[MIN_PART_BYTES..]);
    assert_eq!(second.status, StatusCode::OK, "{second:?}");
    let ended = test.by(&jane).post(
        &format!("{uploads}/{asset}"),
        json!({ "upload": upload, "parts": [first.body, second.body] }),
    );
    assert_eq!(ended.status, StatusCode::CREATED, "{ended:?}");
    assert_eq!(ended.body["id"], json!(asset));
    assert_eq!(ended.body["kind"], "video");
    assert_eq!(ended.body["name"], "demo.mp4");
    assert_eq!(ended.body["bytes"], video.len());
    assert_eq!(ended.body["createdBy"], json!(jane.id));

    // Read back whole, through a link.
    let link = test.by(&jane).get(&format!("{assets}/{asset}/link"));
    let url = format!("{}{}", test.api.base(), text(&link.body["path"]));
    assert_eq!(stream(&url, None).bytes().unwrap().to_vec(), video);

    // Another begun, then dropped.
    let dropped = test.by(&jane).post(&uploads, described(video.len()));
    let dropped_path = format!(
        "{uploads}/{}?upload={}",
        text(&dropped.body["asset"]),
        text(&dropped.body["upload"])
    );
    assert_eq!(
        test.by(&jane).delete(&dropped_path).status,
        StatusCode::NO_CONTENT
    );

    // Refused.
    let over_a_gigabyte = 1024 * 1024 * 1024 + 1;
    for bytes in [over_a_gigabyte, 0] {
        let refused = test.by(&jane).post(&uploads, described(bytes));
        assert_eq!(refused.status, StatusCode::PAYLOAD_TOO_LARGE, "{bytes}");
    }
    assert_eq!(send_part(0, &video[..10]).status, StatusCode::BAD_REQUEST);
    let unnamed = test.by(&jane).send_bytes(
        Method::PUT,
        &format!("{uploads}/{asset}/1"),
        "application/octet-stream",
        file(10),
    );
    assert_eq!(unnamed.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        test.by(&omar).post(&uploads, described(10)).status,
        StatusCode::NOT_FOUND
    );
}

/// A file with no name, no purpose, no type, nothing in it, or fetched from no address is
/// refused, as is a change to a blank name or an unknown tag. Outside the org, its assets don't
/// exist.
fn refuses_what_is_no_file(test: &Test) {
    let jane = test.person("jane");
    let lina = test.person("lina");
    let org = test.by(&jane).org("Acme");
    let assets = format!("/v1/orgs/{org}/assets");

    for (path, mime) in [
        (format!("{assets}?purpose=content"), "image/png"),
        (format!("{assets}?name=a.png"), "image/png"),
        (
            format!("{assets}?name=a.png&purpose=inspiration"),
            "image/png",
        ),
        (format!("{assets}?name=a.png&purpose=content"), "png"),
        (
            format!("{assets}?name=a.png&purpose=content&source=url"),
            "image/png",
        ),
        (
            format!("{assets}?name=a.png&purpose=content&source=scanner"),
            "image/png",
        ),
    ] {
        let answer = test.by(&jane).upload(&path, mime, file(10));
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{path} {mime}: {answer:?}"
        );
    }
    let empty = test.by(&jane).upload(
        &format!("{assets}?name=a.png&purpose=content"),
        "image/png",
        Vec::new(),
    );
    assert!(empty.status.is_client_error(), "{empty:?}");
    assert!(
        test.by(&jane).get(&assets).body["assets"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let added = test.by(&jane).upload(
        &format!("{assets}?name=a.png&purpose=content"),
        "image/png",
        file(10),
    );
    let id = text(&added.body["id"]);
    for refused in [json!({ "name": "  " }), json!({ "tagIds": ["missing"] })] {
        let answer = test
            .by(&jane)
            .put(&format!("{assets}/{id}"), refused.clone());
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{refused}");
    }
    assert_eq!(
        test.by(&lina).get(&format!("{assets}/{id}")).status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        test.by(&lina)
            .download(&format!("{assets}/{id}/file"), None)
            .status,
        StatusCode::NOT_FOUND
    );
}

/// An asset something holds (shipped in a published post, a ref's file) says so, and isn't
/// deleted, the refusal saying why; one nothing holds is.
fn keeps_an_asset_in_use(test: &Test) {
    let jane = test.person("jane");
    let org = test.by(&jane).org("Acme");
    let assets = format!("/v1/orgs/{org}/assets");
    let add = |name: &str| {
        let added = test.by(&jane).upload(
            &format!("{assets}?name={name}&purpose=content"),
            "image/png",
            file(10),
        );
        assert_eq!(added.status, StatusCode::CREATED, "{added:?}");
        assert_eq!(added.body["inUse"], Value::Null, "nothing holds it yet");
        text(&added.body["id"])
    };
    let shipped = add("offsite.png");
    let kept = add("pricing.png");
    let free = add("draft.png");
    test.by(&jane)
        .put(&format!("{assets}/{shipped}"), json!({ "shipped": true }));
    let saved = test.by(&jane).post(
        &format!("/v1/orgs/{org}/refs/add"),
        json!({ "files": [{ "assetId": kept }] }),
    );
    assert!(saved.status.is_success(), "{saved:?}");

    let held = |id: &str| test.by(&jane).get(&format!("{assets}/{id}")).body["inUse"].clone();
    assert_eq!(held(&shipped), "shipped");
    assert_eq!(held(&kept), "ref");
    for (id, why) in [(&shipped, "published post"), (&kept, "delete the ref")] {
        let refused = test.by(&jane).delete(&format!("{assets}/{id}"));
        assert_eq!(refused.status, StatusCode::CONFLICT, "{refused:?}");
        assert!(
            text(&refused.body["error"]).contains(why),
            "{why}: {refused:?}"
        );
        assert_eq!(
            test.by(&jane).get(&format!("{assets}/{id}")).status,
            StatusCode::OK,
            "still there"
        );
    }
    let deleted = test.by(&jane).delete(&format!("{assets}/{free}"));
    assert!(deleted.status.is_success(), "{deleted:?}");
    assert_eq!(
        test.by(&jane).delete(&format!("{assets}/{free}")).status,
        StatusCode::NOT_FOUND
    );
}

fn main() {
    support::people::run(
        18,
        &tests![
            adds_reads_and_removes_assets,
            streams_a_file_through_a_signed_link,
            uploads_a_file_in_parts,
            says_what_each_asset_is_for_and_what_shipped,
            refuses_what_is_no_file,
            keeps_an_asset_in_use
        ],
    );
}
