//! Looking a company up on LinkedIn through Apify, as soon as it is followed (state/companies.rs):
//! HarvestAPI's company actor, billed to the org's Apify account (about $0.004 a company), whose
//! item the API keeps whole (api/src/companies.rs, `raw_key`) beside the details read from it
//! here ([`read`]), the API's one shape for them (packages/core, companies::Details).
//!
//! What to ask the actor ([`input`]) and what to make of its item ([`read`]) are pure, and tested
//! without a network; [`look_up`] runs it. HarvestAPI's item names its parts (`foundedOn`,
//! `employeeCountRange`, `industries`, `locations`…) without promising their shapes, so each is
//! read in every shape it has been seen in, a text or a number, an object or a list, and one in
//! no shape known is left out rather than failing the rest.

use std::time::Duration;

use serde_json::{Map, Value, json};
use xsocial_core::companies::Details;

use crate::apify::Apify;
use crate::sources::Price;

/// The actor that reads a company's page.
pub const ACTOR: &str = "harvestapi/linkedin-company";

/// What the actor charges: $0.004 a company found, nothing to start, nothing for none.
const PRICE: Price = Price {
    start_usd: 0.0,
    item_usd: 0.004,
    empty_usd: 0.0,
};

/// The most one look-up may charge, in US dollars: one company is $0.004, so this is room for
/// the actor's start and nothing like a runaway.
const MAX_CHARGE_USD: f64 = 0.02;

/// How long a look-up may take before Apify stops it: one company is done in well under a minute.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(3 * 60);

/// What a look-up found: the details read, the item as the actor returned it, and what Apify
/// charged for it, in US dollars, priced from what it returned (sources::Price::charged).
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub details: Details,
    pub raw: Value,
    pub cost_usd: f64,
}

/// What to ask the actor for the company at the canonical page `url`: that page alone.
///
///   input("https://www.linkedin.com/company/neuodev") → {"companies": ["https://www.linkedin.com/company/neuodev"]}
pub fn input(url: &str) -> Value {
    json!({ "companies": [url] })
}

/// Looks up the company at the canonical page `url` on `apify`: its item, read. An error says
/// why in a sentence: the run failed, or it found nothing at that page.
pub async fn look_up(apify: &Apify, url: &str) -> Result<Found, String> {
    let finished = apify
        .run(ACTOR, &input(url), 1, Some(MAX_CHARGE_USD), |_| {})
        .await
        .map_err(|error| format!("HarvestAPI failed: {error}"))?;
    let cost_usd = PRICE.charged(finished.items.len(), finished.cost_usd);
    let raw = finished
        .items
        .into_iter()
        .next()
        .ok_or_else(|| format!("HarvestAPI found no company at {url}"))?;
    Ok(Found {
        details: read(&raw),
        raw,
        cost_usd,
    })
}

/// The details of the actor's `item`, cleaned (packages/core, `Details::cleaned`).
///
/// | item                                                       | details                         |
/// | ---------------------------------------------------------- | ------------------------------- |
/// | `"id": 1035` or `"id": "1035"`                             | `linkedinId: "1035"`            |
/// | `"foundedOn": {"year": 1975}`, `1975` or `"1975"`          | `foundedYear: 1975`             |
/// | `"employeeCountRange": {"start": 51, "end": 200}`          | `employeeRange: "51-200"`       |
/// | `"employeeCountRange": {"start": 10001}`                   | `employeeRange: "10001+"`       |
/// | `"industries": ["Software"]` or `[{"name": "Software"}]`   | `industries: ["Software"]`      |
/// | `"logo": "https://…"` or `{"url": "https://…"}`            | `logoUrl: "https://…"`          |
/// | `"locations": [{"headquarter": true, "city": "Redmond", "country": "US"}]` | `headquarters: "Redmond, US"` |
pub fn read(item: &Value) -> Details {
    let field = |name: &str| item.get(name).unwrap_or(&Value::Null);
    Details {
        linkedin_id: text(field("id")),
        name: text(field("name")),
        tagline: text(field("tagline")),
        description: text(field("description")),
        website: text(field("website")),
        logo_url: url(field("logo")),
        industries: names(field("industries")),
        specialities: names(field("specialities")),
        employee_count: count(field("employeeCount")),
        employee_range: range(field("employeeCountRange")),
        follower_count: count(field("followerCount")),
        founded_year: year(field("foundedOn")),
        headquarters: headquarters(field("locations")),
        company_type: named(field("companyType")),
        phone: phone(field("phone")),
    }
    .cleaned()
}

/// A text, or a number written as one: `"Acme"` → "Acme", `1035` → "1035"; else none.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// A whole number, or a text of one: `228000` → 228000, `"12"` → 12; else none.
fn count(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// A text, or the name of an object naming one: `"Privately Held"` and
/// `{"name": "Privately Held"}` (or `"title"`, `"text"`) → "Privately Held"; else none.
fn named(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => ["name", "title", "text"]
            .iter()
            .find_map(|key| object.get(*key).and_then(text)),
        other => text(other),
    }
}

/// A list of [`named`] texts: `["a", {"name": "b"}, 3]` → `["a", "b", "3"]`; anything but a list
/// is none of them.
fn names(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(named).collect())
        .unwrap_or_default()
}

/// A link, or the link of an object holding one: `"https://…"`, `{"url": "https://…"}`.
fn url(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => object.get("url").and_then(text),
        other => text(other),
    }
}

/// The year a company was founded: `1975`, `"1975"` or `{"year": 1975}` → 1975.
fn year(value: &Value) -> Option<i64> {
    match value {
        Value::Object(object) => object.get("year").and_then(count),
        other => count(other),
    }
}

/// The size it declares: a text as it is (`"51-200"`), or a range from `start` to `end`.
///
///   {"start": 51, "end": 200} → "51-200"; {"start": 10001} → "10001+"; {} → none
fn range(value: &Value) -> Option<String> {
    let Value::Object(object) = value else {
        return text(value);
    };
    let start = object.get("start").and_then(count)?;
    match object.get("end").and_then(count) {
        Some(end) => Some(format!("{start}-{end}")),
        None => Some(format!("{start}+")),
    }
}

/// A phone number: `"+1 425…"` or `{"number": "+1 425…"}`.
fn phone(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => object.get("number").and_then(text),
        other => text(other),
    }
}

/// Where its headquarters are, as one line, from its `locations`: the one marked
/// `headquarter` (or else the first), as its `parsed.text` gives it, or its city, area and
/// country joined.
///
///   [{"headquarter": true, "city": "Redmond", "geographicArea": "Washington", "country": "US"}]
///     → "Redmond, Washington, US"
///   [{"parsed": {"text": "Cairo, Egypt"}}] → "Cairo, Egypt"
fn headquarters(value: &Value) -> Option<String> {
    let locations = value.as_array()?;
    let marked = locations
        .iter()
        .find(|location| location.get("headquarter") == Some(&Value::Bool(true)));
    let location = marked.or_else(|| locations.first())?.as_object()?;

    // Its own line first, as LinkedIn wrote it.
    let parsed = location.get("parsed").and_then(|parsed| parsed.get("text"));
    if let Some(line) = parsed.and_then(text) {
        return Some(line);
    }
    joined(location)
}

/// A location's city, area and country, those it has, joined with ", ": "Redmond, US".
fn joined(location: &Map<String, Value>) -> Option<String> {
    let parts: Vec<String> = ["city", "geographicArea", "country"]
        .iter()
        .filter_map(|key| location.get(*key).and_then(text))
        .filter(|part| !part.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_a_look_up_by_what_it_found_or_what_apify_said_if_more() {
        assert!((PRICE.charged(1, None) - 0.004).abs() < 1e-9);
        assert!(
            (PRICE.charged(1, Some(0.001)) - 0.004).abs() < 1e-9,
            "Apify lags"
        );
        assert!((PRICE.charged(1, Some(0.005)) - 0.005).abs() < 1e-9);
        assert!(
            PRICE.charged(0, None).abs() < 1e-9,
            "nothing found, nothing charged"
        );
    }

    #[test]
    fn asks_for_the_one_page() {
        assert_eq!(
            input("https://www.linkedin.com/company/neuodev"),
            json!({ "companies": ["https://www.linkedin.com/company/neuodev"] })
        );
    }

    #[test]
    fn reads_an_item_in_the_shapes_harvestapi_gives() {
        let item = json!({
            "id": 1035, "universalName": "microsoft", "name": " Microsoft ",
            "tagline": "", "website": "https://news.microsoft.com/",
            "logo": { "url": "https://media.licdn.com/logo.png" },
            "industries": [{ "name": "Software Development" }, "Cloud"],
            "specialities": ["Business Software", " "],
            "employeeCount": "228000", "employeeCountRange": { "start": 10001 },
            "followerCount": 25000000, "foundedOn": { "year": 1975 },
            "companyType": { "name": "Public Company" }, "phone": { "number": "+1 425 882 8080" },
            "locations": [
                { "city": "Dublin", "country": "IE" },
                { "headquarter": true, "city": "Redmond", "geographicArea": "Washington",
                  "country": "US" },
            ],
        });

        let details = read(&item);

        assert_eq!(details.linkedin_id.as_deref(), Some("1035"));
        assert_eq!(details.name.as_deref(), Some("Microsoft"));
        assert_eq!(details.tagline, None, "a blank one is none");
        assert_eq!(
            details.logo_url.as_deref(),
            Some("https://media.licdn.com/logo.png")
        );
        assert_eq!(details.industries, ["Software Development", "Cloud"]);
        assert_eq!(details.specialities, ["Business Software"]);
        assert_eq!(details.employee_count, Some(228_000));
        assert_eq!(details.employee_range.as_deref(), Some("10001+"));
        assert_eq!(details.founded_year, Some(1975));
        assert_eq!(details.company_type.as_deref(), Some("Public Company"));
        assert_eq!(details.phone.as_deref(), Some("+1 425 882 8080"));
        assert_eq!(
            details.headquarters.as_deref(),
            Some("Redmond, Washington, US")
        );
    }

    #[test]
    fn reads_the_other_shapes_and_leaves_out_the_unknown() {
        let item = json!({
            "id": "76543210", "logo": "https://media.licdn.com/n.png",
            "employeeCountRange": { "start": 11, "end": 50 }, "foundedOn": 2019,
            "companyType": "Privately Held", "industries": "Software",
            "locations": [{ "parsed": { "text": "Cairo, Egypt" } }],
            "followerCount": { "odd": true },
        });

        let details = read(&item);

        assert_eq!(details.linkedin_id.as_deref(), Some("76543210"));
        assert_eq!(
            details.logo_url.as_deref(),
            Some("https://media.licdn.com/n.png")
        );
        assert_eq!(details.employee_range.as_deref(), Some("11-50"));
        assert_eq!(details.founded_year, Some(2019));
        assert_eq!(details.company_type.as_deref(), Some("Privately Held"));
        assert!(details.industries.is_empty(), "not a list");
        assert_eq!(details.headquarters.as_deref(), Some("Cairo, Egypt"));
        assert_eq!(details.follower_count, None, "no shape known");
    }

    #[test]
    fn reads_an_empty_item_as_nothing_known() {
        assert_eq!(read(&json!({})), Details::default());
    }
}
