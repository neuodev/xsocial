//! Ledgerly, the plan's example (docs/strategy.md): a payroll app for teams in Egypt and the
//! Gulf, and its Head of Payroll Compliance, read from JSON as the API receives them. The tests
//! of [`super::check`], [`super::brief`] and [`super::lint`] start from them.

use serde_json::json;

use super::member::MemberStrategy;
use super::org::Strategy;

pub fn org() -> Strategy {
    serde_json::from_value(json!({
        "positioning": {
            "oneLiner": "Payroll for teams of 5–200 in Egypt and the Gulf, run in an afternoon.",
            "category": "payroll software",
            "alternatives": [{ "name": "spreadsheets", "why": "free, until the first fine" }],
            "differentiators": [{
                "attribute": "files social insurance itself",
                "value": "no month-end trip to the office"
            }]
        },
        "audiences": [{
            "id": "founders",
            "name": "Founder-CEO of a 20-person startup",
            "pains": ["fines"],
            "primary": true
        }],
        "messaging": {
            "valueProposition": "Payroll done right, without a payroll team.",
            "messages": [{
                "text": "Compliance is built in.",
                "proof": [{ "claim": "1,200 companies run payroll on Ledgerly", "asOf": "2026-10" }]
            }]
        },
        "pillars": [
            { "id": "fear", "name": "Payroll without fear", "audienceIds": ["founders"],
              "goal": "trust", "share": 40 },
            { "id": "teams", "name": "Small teams, run well", "goal": "awareness", "share": 35 },
            { "id": "inside", "name": "Inside Ledgerly", "goal": "hiring", "share": 25 }
        ],
        "voice": {
            "traits": [{
                "is": "plain-spoken",
                "isNot": "blunt",
                "example": "The fine is EGP 10,000. Here's how to avoid it."
            }],
            "tone": { "serious": 1, "formal": 0, "respectful": 1, "matterOfFact": 1 },
            "situations": [{ "when": "an outage", "how": "Own it first; no jokes." }]
        },
        "style": {
            "languages": [{ "code": "ar", "notes": "Modern Standard." }],
            "prefer": [{ "term": "customers", "insteadOf": ["users"] }],
            "avoid": ["game-changer", "revolutionize", "تحوّل جذري"],
            "emoji": "sparing",
            "hashtags": 3,
            "links": "first-comment"
        },
        "examples": [
            { "text": "The fine is EGP 10,000…", "verdict": "good", "pillarId": "fear",
              "why": "One fine, one fix." }
        ],
        "goals": [{ "what": "demo requests from LinkedIn", "measure": "40 a quarter" }]
    }))
    .expect("Ledgerly's strategy reads")
}

pub fn member() -> MemberStrategy {
    serde_json::from_value(json!({
        "role": "Head of Payroll Compliance",
        "expertise": ["Egyptian labour law"],
        "facts": [{ "text": "12 years at PwC Cairo", "source": "files/cv.pdf" }],
        "goals": ["thought-leadership"],
        "orgPillars": [{ "id": "fear", "share": 70 }],
        "pillars": [{ "id": "twins", "name": "Running payroll with twins at home", "share": 30 }],
        "voice": {
            "traits": [{ "is": "warm", "isNot": "cute" }],
            "tone": { "serious": -1 }
        },
        "style": {
            "avoid": ["ninja"],
            "emoji": "free",
            "mentions": true
        },
        "examples": [
            { "refId": "ref-1", "verdict": "good", "why": "Their own story, one lesson." }
        ],
        "instructions": "Write as me, in first person."
    }))
    .expect("the member's strategy reads")
}
